/**
 * Rich text written in the page. The CMS stores a small tree, never HTML: an element is
 * editable only when reading it back gives exactly the stored tree, which proves that the
 * site shows it with ordinary tags and that nothing would be lost.
 */
export interface RichNode {
  type: string;
  text?: string;
  marks?: string[];
  level?: number;
  href?: string;
  contentId?: string;
  content?: RichNode[];
}

const SAFE = /^(https?:|mailto:|tel:|\/(?!\/)|#)/i;
export const safeHref = (href: string) => SAFE.test(href.trim());

const BLOCKS: Record<string, (el: Element) => RichNode | null> = {
  P: (el) => block('paragraph', el),
  DIV: (el) => block('paragraph', el),
  H2: (el) => ({ ...block('heading', el), level: 2 }),
  H3: (el) => ({ ...block('heading', el), level: 3 }),
  H4: (el) => ({ ...block('heading', el), level: 4 }),
  BLOCKQUOTE: (el) => block('quote', el),
  UL: (el) => list('bullet_list', el),
  OL: (el) => list('ordered_list', el),
};

function block(type: string, el: Node): RichNode {
  return { type, content: tidy(inlines(el, [])) };
}

function list(type: string, el: Element): RichNode {
  const items = Array.from(el.children).filter((c) => c.tagName === 'LI');
  return { type, content: items.map((li) => block('list_item', li)) };
}

const MARKS: Record<string, string> = { STRONG: 'bold', B: 'bold', EM: 'italic', I: 'italic', CODE: 'code' };

function inlines(parent: Node, marks: string[], inLink = false): RichNode[] {
  return Array.from(parent.childNodes).flatMap((n): RichNode[] => {
    if (n.nodeType === 3) return [{ type: 'text', text: (n.nodeValue ?? '').replace(/\u00a0/g, ' '), marks }];
    if (n.nodeType !== 1) return [];
    const el = n as HTMLElement;
    if (el.tagName === 'BR') return [{ type: 'hard_break' }];
    if (el.tagName === 'A' && !inLink) {
      const href = el.getAttribute('href') ?? '';
      const content = tidy(inlines(el, marks, true));
      return safeHref(href) ? [{ type: 'link', href, content }] : content;
    }
    const mark = MARKS[el.tagName];
    return inlines(el, mark && !marks.includes(mark) ? [...marks, mark] : marks, inLink);
  });
}

const ORDER = ['bold', 'italic', 'code'];

/** Joins neighbours with the same marks and drops empty texts and the final line break. */
function tidy(nodes: RichNode[]): RichNode[] {
  const out: RichNode[] = [];
  for (const n of nodes) {
    if (n.type !== 'text') {
      if (n.type !== 'link' || n.content?.length) out.push(n);
      continue;
    }
    if (!n.text) continue;
    const marks = ORDER.filter((m) => n.marks?.includes(m));
    const last = out[out.length - 1];
    if (last?.type === 'text' && (last.marks ?? []).join() === marks.join()) last.text += n.text;
    else out.push(marks.length ? { type: 'text', text: n.text, marks } : { type: 'text', text: n.text });
  }
  if (out.length && out[out.length - 1].type === 'hard_break') out.pop();
  return out;
}

/** Element holding the paragraphs: sites often wrap them once more. */
export function rootOf(el: HTMLElement): HTMLElement {
  let root = el;
  while (root.childNodes.length === 1 && root.firstElementChild?.tagName === 'DIV') root = root.firstElementChild as HTMLElement;
  return root;
}

export function read(el: HTMLElement): RichNode {
  const content: RichNode[] = [];
  let loose: Node[] = [];
  const flush = () => {
    if (!loose.length) return;
    const box = document.createElement('p');
    loose.forEach((n) => box.append(n.cloneNode(true)));
    loose = [];
    const p = block('paragraph', box);
    if (p.content?.some((n) => n.type !== 'text' || n.text?.trim())) content.push(p);
  };
  const walk = (parent: Node) => {
    for (const n of Array.from(parent.childNodes)) {
      const e = n.nodeType === 1 ? (n as Element) : null;
      const make = e ? BLOCKS[e.tagName] : undefined;
      if (!e || !make) { loose.push(n); continue; }
      flush();
      // browsers put a new list inside the paragraph it replaces
      if ((e.tagName === 'P' || e.tagName === 'DIV') && Array.from(e.children).some((c) => BLOCKS[c.tagName])) {
        walk(e);
        flush();
        continue;
      }
      const b = make(e);
      if (b) content.push(b);
    }
  };
  walk(rootOf(el));
  flush();
  // empty paragraphs at the end are only a place for the caret
  while (content.length && content[content.length - 1].type === 'paragraph' && !content[content.length - 1].content?.length) content.pop();
  return { type: 'doc', content };
}

/** Same tree whatever the way it was written: mark order, split texts, absent lists. */
export function canonical(n: RichNode): unknown {
  const inline = n.type === 'text' || n.type === 'hard_break';
  if (inline) return n;
  const kids = n.content ?? [];
  const nested = n.type === 'doc' || n.type === 'bullet_list' || n.type === 'ordered_list';
  return {
    type: n.type,
    ...(n.level ? { level: n.level } : {}),
    ...(n.href ? { href: n.href } : {}),
    ...(n.contentId ? { contentId: n.contentId } : {}),
    content: nested ? kids.map(canonical) : tidy(kids.map((k) => (k.type === 'text' ? { ...k } : k))).map(canonical),
  };
}

export const same = (a: RichNode, b: RichNode) => JSON.stringify(canonical(a)) === JSON.stringify(canonical(b));
