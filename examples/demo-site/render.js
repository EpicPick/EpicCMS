// Renders EpicCMS content with plain DOM APIs (never innerHTML on content).
// Each block element carries data-epic-block-id so the visual editor can select it.

const LABELS = { hero: 'Hero', text: 'Texte', cards: 'Grille de cartes', card: 'Carte', faq: 'FAQ', faq_item: 'Question', media: 'Média' };

export function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === null || v === undefined || v === false) continue;
    if (k === 'class') node.className = v;
    else node.setAttribute(k, v === true ? '' : String(v));
  }
  for (const c of children.flat()) {
    if (c === null || c === undefined || c === false) continue;
    node.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
  return node;
}

function safeHref(href) {
  return /^(https?:|mailto:|tel:|\/(?!\/)|#)/i.test(href || '') ? href : '#';
}

function inline(nodes = []) {
  return nodes.map((n) => {
    if (n.type === 'text') {
      let node = document.createTextNode(n.text || '');
      for (const m of n.marks || []) {
        const wrap = el(m === 'bold' ? 'strong' : m === 'italic' ? 'em' : 'code');
        wrap.append(node);
        node = wrap;
      }
      return node;
    }
    if (n.type === 'link') return el('a', { href: safeHref(n.href) }, inline(n.content));
    if (n.type === 'hard_break') return el('br');
    return null;
  });
}

export function richtext(doc) {
  if (!doc || doc.type !== 'doc') return null;
  return el('div', { class: 'rt' }, (doc.content || []).map((b) => {
    switch (b.type) {
      case 'heading': return el(`h${Math.min(4, Math.max(2, b.level || 2))}`, {}, inline(b.content));
      case 'bullet_list': return el('ul', {}, (b.content || []).map((i) => el('li', {}, inline(i.content))));
      case 'ordered_list': return el('ol', {}, (b.content || []).map((i) => el('li', {}, inline(i.content))));
      case 'quote': return el('blockquote', {}, inline(b.content));
      default: return el('p', {}, inline(b.content));
    }
  }));
}

function link(value, refs, cls) {
  if (!value) return null;
  let href = '#';
  if (value.kind === 'url') href = safeHref(value.url);
  if (value.kind === 'content') href = refs.contents?.[value.contentId]?.path || '#';
  return el('a', { class: cls, href }, value.label || 'En savoir plus');
}

function image(value, refs, cls) {
  const id = value?.assetId;
  if (!id) return null;
  const a = refs.assets?.[id];
  if (!a) return el('div', { class: `${cls} img-pending`, 'data-asset-pending': id }, 'Image en cours de traitement…');
  const img = el('img', { class: cls, src: a.url, alt: value.alt || a.alt || '', width: a.width, height: a.height, loading: 'lazy' });
  const sources = (a.variants || []).filter(v => v.size < a.size)
    .sort((x, y) => x.size - y.size)
    .map(v => el('source', { type: v.mime, srcset: v.url, width: v.width, height: v.height }));
  return sources.length ? el('picture', {}, sources, img) : img;
}

const renderers = {
  hero: (f, refs) => el('section', { class: `hero hero-${f.variant || 'dark'}` },
    el('div', { class: 'hero-text' },
      f.eyebrow ? el('p', { class: 'eyebrow', 'data-epic-field': 'eyebrow' }, f.eyebrow) : null,
      el('h1', { 'data-epic-field': 'title' }, f.title || ''),
      el('div', { 'data-epic-field': 'description' }, richtext(f.description)),
      link(f.cta, refs, 'btn')),
    image(f.image, refs, 'hero-img')),
  text: (f) => el('section', { class: 'text-block' }, f.heading ? el('h2', { 'data-epic-field': 'heading' }, f.heading) : null, el('div', { 'data-epic-field': 'body' }, richtext(f.body))),
  card: (f, refs) => el('article', { class: 'card' }, image(f.image, refs, 'card-img'), el('h3', { 'data-epic-field': 'title' }, f.title || ''), f.body ? el('p', { 'data-epic-field': 'body' }, f.body) : null, link(f.link, refs, 'card-link')),
  cards: (f, refs) => el('section', { class: 'cards-block' }, f.heading ? el('h2', {}, f.heading) : null, el('div', { class: `cards cols-${f.columns || '3'}` }, blocks(f.items, refs))),
  faq_item: (f) => el('details', { class: 'faq-item' }, el('summary', { 'data-epic-field': 'question' }, f.question || ''), richtext(f.answer)),
  faq: (f, refs) => el('section', { class: 'faq' }, f.heading ? el('h2', {}, f.heading) : null, blocks(f.items, refs)),
  media: (f, refs) => el('figure', { class: `media media-${f.layout || 'contained'}` }, image(f.image, refs, 'media-img'), f.caption ? el('figcaption', {}, f.caption) : null),
};

export function blocks(list = [], refs = {}) {
  return (list || []).map((b) => {
    const render = renderers[b.component];
    const node = render ? render(b.fields || {}, refs) : el('div', { class: 'unknown' }, `Composant inconnu : ${b.component}`);
    node.setAttribute('data-epic-block-id', b.id);
    node.setAttribute('data-epic-component', LABELS[b.component] || b.component);
    return node;
  });
}

/** Renders a page (fields + references) into `root`. Returns asset ids not yet resolved. */
export function renderPage(root, data) {
  const fields = data.content || {};
  const refs = data.references || { contents: {}, assets: {} };
  root.replaceChildren(...blocks(fields.body, refs));
  if (!fields.body || fields.body.length === 0) root.append(el('section', { class: 'text-block' }, el('h1', {}, fields.title || data.name || ''), el('p', { class: 'muted' }, 'Cette page ne contient encore aucune section.')));
  document.title = data.seo?.title || fields.title || 'Atelier Lumen';
  return [...root.querySelectorAll('[data-asset-pending]')].map((n) => n.getAttribute('data-asset-pending'));
}

export function renderFooter(root, data) {
  if (!data) return;
  const f = data.content || {};
  root.replaceChildren(el('p', {}, f.tagline || ''), f.contact_email ? el('a', { href: `mailto:${f.contact_email}` }, f.contact_email) : null, el('p', { class: 'muted small' }, 'Site de démonstration — contenus servis par EpicCMS'));
}
