import type { ReactNode } from 'react';
import type {
  EpicAsset, EpicLink, EpicNestedBlock, EpicRenderers, EpicRichtext, EpicRichtextInline,
} from '../epiccms';

/** Delivery/Preview payload: root fields plus resolved references. */
export interface PageData<F> {
  content: F;
  references?: {
    assets?: Record<string, { url: string; alt?: string | null }>;
    contents?: Record<string, { path: string }>;
  };
}
type Refs = NonNullable<PageData<unknown>['references']>;

// Only these blocks are rendered: they are declared to EpicCMS through createEpicCMS.
type Supported = 'hero' | 'text' | 'cards' | 'card' | 'faq' | 'faq_item';
type Renderers = Pick<EpicRenderers<(refs: Refs) => ReactNode>, Supported>;

function href(link: EpicLink | undefined, refs: Refs): string | undefined {
  if (!link) return undefined;
  const target = link.kind === 'url' ? link.url : refs.contents?.[link.contentId]?.path;
  return target && link.anchor ? `${target}#${link.anchor}` : target;
}

function Img({ asset, refs }: { asset?: EpicAsset; refs: Refs }) {
  const file = asset && refs.assets?.[asset.assetId];
  return file ? <img src={file.url} alt={asset.alt ?? file.alt ?? ''} loading="lazy" /> : null;
}

function Inline({ nodes, refs }: { nodes?: EpicRichtextInline[]; refs: Refs }) {
  return <>{(nodes ?? []).map((n, i) => {
    if (n.type === 'hard_break') return <br key={i} />;
    if (n.type === 'link') {
      const to = n.href ?? (n.contentId ? refs.contents?.[n.contentId]?.path : undefined);
      return <a key={i} href={to}><Inline nodes={n.content} refs={refs} /></a>;
    }
    let out: ReactNode = n.text;
    for (const m of n.marks ?? []) out = m === 'bold' ? <strong>{out}</strong> : m === 'italic' ? <em>{out}</em> : <code>{out}</code>;
    return <span key={i}>{out}</span>;
  })}</>;
}

/** Richtext AST → React elements. No HTML string is ever injected. */
export function Richtext({ doc, refs }: { doc?: EpicRichtext; refs: Refs }) {
  return <>{(doc?.content ?? []).map((b, i) => {
    switch (b.type) {
      case 'heading': { const H = `h${b.level}` as 'h2'; return <H key={i}><Inline nodes={b.content} refs={refs} /></H>; }
      case 'quote': return <blockquote key={i}><Inline nodes={b.content} refs={refs} /></blockquote>;
      case 'bullet_list': case 'ordered_list': {
        const L = b.type === 'bullet_list' ? 'ul' : 'ol';
        return <L key={i}>{b.content.map((li, j) => <li key={j}><Inline nodes={li.content} refs={refs} /></li>)}</L>;
      }
      default: return <p key={i}><Inline nodes={b.content} refs={refs} /></p>;
    }
  })}</>;
}

export const renderers: Renderers = {
  hero: (f) => (refs) => (
    <section className={`hero hero-${f.variant ?? 'dark'}`}>
      {f.eyebrow && <p className="eyebrow" data-epic-field="eyebrow">{f.eyebrow}</p>}
      <h1 data-epic-field="title">{f.title}</h1>
      <div data-epic-field="description"><Richtext doc={f.description} refs={refs} /></div>
      {f.cta && <a className="button" href={href(f.cta, refs)} data-epic-field="cta">{f.cta.label ?? 'En savoir plus'}</a>}
      <Img asset={f.image} refs={refs} />
    </section>
  ),
  text: (f) => (refs) => (
    <section className="text">
      {f.heading && <h2 data-epic-field="heading">{f.heading}</h2>}
      <div data-epic-field="body"><Richtext doc={f.body} refs={refs} /></div>
    </section>
  ),
  cards: (f) => (refs) => (
    <section className="cards">
      {f.heading && <h2 data-epic-field="heading">{f.heading}</h2>}
      <div className={`grid grid-${f.columns ?? '3'}`}><Blocks blocks={f.items} refs={refs} /></div>
    </section>
  ),
  card: (f) => (refs) => (
    <article className="card">
      <Img asset={f.image} refs={refs} />
      <h3 data-epic-field="title">{f.title}</h3>
      {f.body && <p data-epic-field="body">{f.body}</p>}
      {f.link && <a href={href(f.link, refs)}>{f.link.label ?? 'Voir'}</a>}
    </article>
  ),
  faq: (f) => (refs) => (
    <section className="faq">
      {f.heading && <h2 data-epic-field="heading">{f.heading}</h2>}
      <Blocks blocks={f.items} refs={refs} />
    </section>
  ),
  faq_item: (f) => (refs) => (
    <details>
      <summary data-epic-field="question">{f.question}</summary>
      <Richtext doc={f.answer} refs={refs} />
    </details>
  ),
};

function supported(b: EpicNestedBlock): b is Extract<EpicNestedBlock, { component: Supported }> {
  return Object.hasOwn(renderers, b.component);
}

/** Renders blocks; an unsupported block is skipped (EpicCMS blocks its publication). */
export function Blocks({ blocks, refs }: { blocks?: EpicNestedBlock[]; refs: Refs }) {
  return <>{(blocks ?? []).map((b) => {
    if (!supported(b)) return null;
    const render = renderers[b.component] as (f: typeof b.fields, b: EpicNestedBlock) => (r: Refs) => ReactNode;
    return <div key={b.id} data-epic-block-id={b.id} data-epic-component={b.component}>{render(b.fields, b)(refs)}</div>;
  })}</>;
}
