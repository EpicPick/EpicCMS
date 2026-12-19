import { Schema } from 'prosemirror-model';
import { EditorState } from 'prosemirror-state';
import { EditorView } from 'prosemirror-view';
import { baseKeymap, setBlockType, toggleMark } from 'prosemirror-commands';
import { history, undo, redo } from 'prosemirror-history';
import { keymap } from 'prosemirror-keymap';
import { wrapInList, liftListItem, splitListItem } from 'prosemirror-schema-list';

// Keep the DOM vocabulary as narrow as the CMS document schema, including on paste.
function safeUrl(url) {
  return /^(https?:\/\/|mailto:|tel:|\/(?![\\/])|#)/i.test(url)
    && !/[\u0000-\u001f\u007f]/.test(url) && new TextEncoder().encode(url).length <= 2048;
}

const tag = (name, content = 'inline*') => ({
  content, group: 'block', parseDOM: [{ tag: name }], toDOM: () => [name, 0],
});
const mark = (name, alias) => ({
  parseDOM: [name, alias].filter(Boolean).map(tag => ({ tag })),
  toDOM: () => [name, 0],
});
const schema = new Schema({
  nodes: {
    doc: { content: 'block+' },
    paragraph: tag('p'),
    quote: tag('blockquote'),
    heading: {
      group: 'block', content: 'inline*', attrs: { level: { default: 2 } },
      parseDOM: [2, 3, 4].map(level => ({ tag: `h${level}`, attrs: { level } })),
      toDOM: node => [`h${node.attrs.level}`, 0],
    },
    bullet_list: tag('ul', 'list_item+'),
    ordered_list: tag('ol', 'list_item+'),
    list_item: { ...tag('li', 'paragraph'), group: undefined },
    text: { group: 'inline' },
    hard_break: { inline: true, group: 'inline', selectable: false, parseDOM: [{ tag: 'br' }], toDOM: () => ['br'] },
  },
  marks: {
    link: {
      attrs: { href: { default: null }, contentId: { default: null } }, inclusive: false,
      parseDOM: [{ tag: 'a[href]', getAttrs: el => {
        const href = el.getAttribute('href').trim();
        return safeUrl(href) ? { href } : false;
      } }],
      // Links are edited in place. Never navigate from the inspector.
      toDOM: () => ['span', { class: 'rt-link' }, 0],
    },
    bold: mark('strong', 'b'), italic: mark('em', 'i'), code: mark('code'),
  },
});

// ProseMirror represents links as marks and list items as wrapped paragraphs.
function fromCMS(doc) {
  function inline(nodes = [], link) {
    return nodes.flatMap(n => {
      if (n.type === 'link') return inline(n.content, schema.marks.link.create(n));
      const marks = (n.marks || []).map(name => schema.marks[name].create());
      if (link) marks.push(link);
      if (n.type === 'hard_break') return schema.nodes.hard_break.create(null, null, marks);
      return n.text ? schema.text(n.text, marks) : [];
    });
  }
  const blocks = doc?.content?.map(n => {
    const type = schema.nodes[n.type];
    if (n.type.endsWith('_list')) {
      return type.createAndFill(null, n.content?.map(item =>
        schema.nodes.list_item.create(null, schema.nodes.paragraph.create(null, inline(item.content)))));
    }
    return type.create(n, inline(n.content));
  });
  return schema.nodes.doc.createAndFill(null, blocks);
}

function toCMS(doc) {
  if (!doc.textContent.trim()) return null;
  function inline(block) {
    const nodes = [];
    block.forEach(node => {
      const link = node.marks.find(m => m.type === schema.marks.link);
      let output = nodes;
      if (link) {
        const target = link.attrs.contentId ? { contentId: link.attrs.contentId } : { href: link.attrs.href };
        const last = nodes.at(-1);
        if (last?.type !== 'link' || last.href !== target.href || last.contentId !== target.contentId) {
          nodes.push({ type: 'link', ...target, content: [] });
        }
        output = nodes.at(-1).content;
      }
      if (!node.isText) return output.push({ type: 'hard_break' });
      const marks = node.marks.filter(m => m !== link).map(m => m.type.name);
      output.push({ type: 'text', text: node.text, ...(marks.length && { marks }) });
    });
    return nodes;
  }
  const content = [];
  doc.forEach(block => {
    const type = block.type.name;
    if (block.isTextblock) {
      content.push({ type, ...block.attrs, content: inline(block) });
    } else {
      const items = [];
      block.forEach(item => items.push({ type: 'list_item', content: inline(item.firstChild) }));
      content.push({ type, content: items });
    }
  });
  return { type: 'doc', content };
}

function active(state, type) {
  const { empty, from, to, $from } = state.selection;
  return empty ? !!type.isInSet(state.storedMarks || $from.marks()) : state.doc.rangeHasMark(from, to, type);
}

function listType(state) {
  const { $from } = state.selection;
  return $from.depth === 3 ? $from.node(1).type : null;
}

function toggleList(type) {
  return (state, dispatch) => {
    const current = listType(state);
    if (current === type) return liftListItem(schema.nodes.list_item)(state, dispatch);
    if (!current) return wrapInList(type)(state, dispatch);
    dispatch(state.tr.setNodeMarkup(state.selection.$from.before(1), type));
    return true;
  };
}

class RichTextField extends HTMLElement {
  connectedCallback() {
    const readonly = this.dataset.readonly === 'true';
    const { nodes, marks } = schema;
    const shortcuts = {
      'Mod-b': toggleMark(marks.bold), 'Mod-i': toggleMark(marks.italic),
      'Mod-z': undo, 'Mod-Shift-z': redo, 'Mod-y': redo,
      'Mod-k': () => { this.openLink(); return true; },
      Enter: splitListItem(nodes.list_item),
      'Shift-Enter': (state, dispatch) => {
        dispatch(state.tr.replaceSelectionWith(nodes.hard_break.create()).scrollIntoView());
        return true;
      },
    };
    const host = this;
    this.view = new EditorView(this, {
      state: EditorState.create({
        schema, doc: fromCMS(JSON.parse(this.dataset.initial)),
        plugins: readonly ? [] : [history(), keymap(shortcuts), keymap(baseKeymap)],
      }),
      editable: () => !readonly,
      attributes: { id: this.dataset.id, role: 'textbox', 'aria-label': this.dataset.label,
        'aria-multiline': 'true', 'aria-readonly': String(readonly) },
      dispatchTransaction(tr) {
        this.updateState(this.state.apply(tr));
        host.refresh?.();
        if (tr.docChanged && !readonly) {
          host.value = JSON.stringify(toCMS(this.state.doc));
          host.dispatchEvent(new Event('change', { bubbles: true }));
        }
      },
    });
    if (!readonly) this.toolbar();
  }

  disconnectedCallback() {
    this.view.destroy();
    this.replaceChildren();
  }

  toolbar() {
    const view = this.view;
    const { nodes, marks } = schema;
    const bar = document.createElement('div');
    bar.className = 'rt-bar';
    bar.setAttribute('role', 'group');
    bar.setAttribute('aria-label', 'Mise en forme');
    this.prepend(bar);
    const controls = [];
    function button(parent, text, label, action, pressed) {
      const b = document.createElement('button');
      b.type = 'button';
      b.title = label;
      b.setAttribute('aria-label', label);
      b.textContent = text;
      b.onmousedown = e => e.preventDefault();
      b.onclick = action;
      if (pressed) controls.push(state => b.setAttribute('aria-pressed', String(pressed(state))));
      parent.append(b);
      return b;
    }
    function run(command) {
      command(view.state, view.dispatch, view);
      view.focus();
    }
    const format = document.createElement('select');
    format.setAttribute('aria-label', 'Style du texte');
    for (const [value, label] of Object.entries({ paragraph: 'Paragraphe', h2: 'Titre 2', h3: 'Titre 3', h4: 'Titre 4', quote: 'Citation' })) {
      format.add(new Option(label, value));
    }
    format.onchange = event => {
      event.stopPropagation();
      const key = format.value;
      run(key.startsWith('h') ? setBlockType(nodes.heading, { level: +key[1] }) : setBlockType(nodes[key]));
    };
    bar.append(format);
    for (const [name, text, label] of [['bold', 'G', 'Gras'], ['italic', 'I', 'Italique'], ['code', '<>', 'Code']]) {
      button(bar, text, label, () => run(toggleMark(marks[name])), s => active(s, marks[name])).className = `rt-${name}`;
    }
    button(bar, '• ≡', 'Liste à puces', () => run(toggleList(nodes.bullet_list)), s => listType(s) === nodes.bullet_list);
    button(bar, '1 ≡', 'Liste numérotée', () => run(toggleList(nodes.ordered_list)), s => listType(s) === nodes.ordered_list);
    button(bar, '↗', 'Lien', () => this.openLink(), s => active(s, marks.link));
    this.refresh = () => {
      const state = view.state;
      const block = state.selection.$from.parent;
      format.value = block.type === nodes.heading ? `h${block.attrs.level}` : block.type.name;
      format.disabled = !!listType(state);
      for (const update of controls) update(state);
    };
    this.refresh();
  }

  openLink() {
    const { state, dispatch } = this.view;
    const { $from, empty } = state.selection;
    let { from, to } = state.selection;
    const type = schema.marks.link;
    const link = type.isInSet($from.nodeAfter?.marks || []) || type.isInSet($from.nodeBefore?.marks || []);
    if (empty && link) {
      const start = $from.start();
      $from.parent.forEach((node, offset) => {
        if (!link.isInSet(node.marks)) return;
        const pos = start + offset;
        if (pos <= to && pos + node.nodeSize >= from) {
          from = Math.min(from, pos);
          to = Math.max(to, pos + node.nodeSize);
        }
      });
      while (from > start && link.isInSet(state.doc.resolve(from).nodeBefore?.marks || [])) {
        from -= state.doc.resolve(from).nodeBefore.nodeSize;
      }
    }
    const href = window.prompt('Adresse du lien (laisser vide pour retirer le lien)', link?.attrs.href || '');
    if (href !== null) {
      const url = href.trim();
      if (url && !safeUrl(url)) {
        window.alert('Adresse invalide. Utilisez https://, http://, mailto:, tel:, / ou #.');
      } else {
        const tr = state.tr.removeMark(from, to, type);
        if (url) {
          if (from === to) {
            tr.insertText(url, from);
            to += url.length;
          }
          tr.addMark(from, to, type.create({ href: url }));
        }
        dispatch(tr);
      }
    }
    this.view.focus();
  }
}

customElements.define('epic-richtext', RichTextField);
