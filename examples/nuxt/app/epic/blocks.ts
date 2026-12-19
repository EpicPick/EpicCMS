import { Fragment, h, type VNode, type VNodeChild } from 'vue';
import type {
  EpicAsset, EpicLink, EpicNestedBlock, EpicRenderers, EpicRichtext, EpicRichtextInline,
} from './epiccms';

/** Delivery/Preview payload: root fields plus resolved references. */
export interface PageData<F> {
  content: F;
  references?: Refs;
}
export interface Refs {
  assets?: Record<string, { url: string; alt?: string | null }>;
  contents?: Record<string, { path: string }>;
}

// Only these blocks are rendered: they are declared to EpicCMS through createEpicCMS.
type Supported = 'hero' | 'text' | 'cards' | 'card' | 'faq' | 'faq_item';
type Renderers = Pick<EpicRenderers<(refs: Refs) => VNodeChild>, Supported>;

function href(link: EpicLink | undefined, refs: Refs): string | undefined {
  if (!link) return undefined;
  const target = link.kind === 'url' ? link.url : refs.contents?.[link.contentId]?.path;
  return target && link.anchor ? `${target}#${link.anchor}` : target;
}

function img(asset: EpicAsset | undefined, refs: Refs) {
  const file = asset && refs.assets?.[asset.assetId];
  return file ? h('img', { src: file.url, alt: asset.alt ?? file.alt ?? '', loading: 'lazy' }) : null;
}

function inline(nodes: EpicRichtextInline[] | undefined, refs: Refs): VNodeChild[] {
  return (nodes ?? []).map((n) => {
    if (n.type === 'hard_break') return h('br');
    if (n.type === 'link') {
      const to = n.href ?? (n.contentId ? refs.contents?.[n.contentId]?.path : undefined);
      return h('a', { href: to }, inline(n.content, refs));
    }
    let out: VNodeChild = n.text;
    for (const m of n.marks ?? []) out = h(m === 'bold' ? 'strong' : m === 'italic' ? 'em' : 'code', null, [out]);
    return out;
  });
}

/** Richtext AST → VNodes. No HTML string is ever injected (no v-html). */
export function richtext(doc: EpicRichtext | undefined, refs: Refs): VNode {
  return h(Fragment, (doc?.content ?? []).map((b) => {
    switch (b.type) {
      case 'heading': return h(`h${b.level}`, inline(b.content, refs));
      case 'quote': return h('blockquote', inline(b.content, refs));
      case 'bullet_list': case 'ordered_list':
        return h(b.type === 'bullet_list' ? 'ul' : 'ol', b.content.map((li) => h('li', inline(li.content, refs))));
      default: return h('p', inline(b.content, refs));
    }
  }));
}

export const renderers: Renderers = {
  hero: (f) => (refs) => h('section', { class: `hero hero-${f.variant ?? 'dark'}` }, [
    f.eyebrow ? h('p', { class: 'eyebrow', 'data-epic-field': 'eyebrow' }, f.eyebrow) : null,
    h('h1', { 'data-epic-field': 'title' }, f.title),
    h('div', { 'data-epic-field': 'description' }, [richtext(f.description, refs)]),
    f.cta ? h('a', { class: 'button', href: href(f.cta, refs), 'data-epic-field': 'cta' }, f.cta.label ?? 'En savoir plus') : null,
    img(f.image, refs),
  ]),
  text: (f) => (refs) => h('section', { class: 'text' }, [
    f.heading ? h('h2', { 'data-epic-field': 'heading' }, f.heading) : null,
    h('div', { 'data-epic-field': 'body' }, [richtext(f.body, refs)]),
  ]),
  cards: (f) => (refs) => h('section', { class: 'cards' }, [
    f.heading ? h('h2', { 'data-epic-field': 'heading' }, f.heading) : null,
    h('div', { class: `grid grid-${f.columns ?? '3'}` }, blocks(f.items, refs)),
  ]),
  card: (f) => (refs) => h('article', { class: 'card' }, [
    img(f.image, refs),
    h('h3', { 'data-epic-field': 'title' }, f.title),
    f.body ? h('p', { 'data-epic-field': 'body' }, f.body) : null,
    f.link ? h('a', { href: href(f.link, refs) }, f.link.label ?? 'Voir') : null,
  ]),
  faq: (f) => (refs) => h('section', { class: 'faq' }, [
    f.heading ? h('h2', { 'data-epic-field': 'heading' }, f.heading) : null,
    ...blocks(f.items, refs),
  ]),
  faq_item: (f) => (refs) => h('details', [
    h('summary', { 'data-epic-field': 'question' }, f.question),
    richtext(f.answer, refs),
  ]),
};

function supported(b: EpicNestedBlock): b is Extract<EpicNestedBlock, { component: Supported }> {
  return Object.hasOwn(renderers, b.component);
}

/** Renders blocks; an unsupported block is skipped (EpicCMS blocks its publication). */
export function blocks(list: EpicNestedBlock[] | undefined, refs: Refs): VNode[] {
  return (list ?? []).filter(supported).map((b) => {
    const render = renderers[b.component] as (f: typeof b.fields, b: EpicNestedBlock) => (r: Refs) => VNodeChild;
    return h('div', { key: b.id, 'data-epic-block-id': b.id, 'data-epic-component': b.component }, [render(b.fields, b)(refs)]);
  });
}
