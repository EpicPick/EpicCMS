// Shared block renderers for the EpicCMS starter kit, with no dependency and no DOM.
// Each renderer returns a small tree: { tag, attrs, children } or a string (text).
// `toDom` (render.js, browser) and `toHtml` (demo-ssr, Node) turn it into real markup,
// so both demo sites render every block the same way. Copy this file into a client
// site to start from the whole library, then restyle it: EpicCMS imposes no design.
//
// Rules: content is always text (never HTML), links go through safeHref, no iframe or
// third-party script is ever produced, and every block carries data-epic-block-id so
// the visual editor can select it.

export const h = (tag, attrs = {}, ...children) => ({ tag, attrs, children: children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false && c !== '') });

export const LABELS = {
  hero: 'Hero', hero_split: 'Hero image à côté', page_header: 'Bandeau de page', hero_video: 'Hero vidéo',
  text: 'Texte', text_image: 'Texte et image', quote: 'Citation', marquee: 'Bandeau défilant', stats: 'Chiffres clés', stat_item: 'Chiffre',
  steps: 'Étapes', step_item: 'Étape', timeline: 'Frise chronologique', timeline_item: 'Date', columns: 'Colonnes de texte',
  column_item: 'Colonne', callout: 'Encadré', cards: 'Grille de cartes', card: 'Carte', features: 'Avantages',
  feature_item: 'Avantage', team: 'Équipe', team_member: 'Membre', testimonials: 'Témoignages', testimonial: 'Témoignage',
  logos: 'Logos clients', logo_item: 'Logo', gallery: 'Galerie', gallery_item: 'Image', cta_banner: "Appel à l'action",
  pricing: 'Tarifs', pricing_plan: 'Offre', comparison: 'Comparatif', comparison_row: 'Ligne', contact: 'Coordonnées',
  experiment: 'Test A/B', form: 'Formulaire', form_field: 'Champ de formulaire', newsletter: "Lettre d'information", media: 'Média', video: 'Vidéo', map: "Plan d'accès", embed: 'Contenu externe',
  faq: 'FAQ', faq_item: 'Question', tabs: 'Onglets', tab_item: 'Onglet', accordion: 'Accordéon', accordion_item: 'Panneau',
  table: 'Tableau', divider: 'Séparateur', breadcrumb: "Fil d'Ariane", toc: 'Sommaire', link_list: 'Liste de liens', link_item: 'Lien',
  products: 'Produits', product_item: 'Produit', category_products: 'Produits d’une catégorie',
  new_products: 'Nouveautés', sale_products: 'Promotions', best_sellers: 'Meilleures ventes',
};

export function safeHref(href) {
  return /^(https?:|mailto:|tel:|\/(?!\/)|#)/i.test(href || '') ? href : '#';
}

function inline(nodes = []) {
  return (nodes || []).map((n) => {
    if (n.type === 'text') {
      let node = n.text || '';
      for (const m of n.marks || []) node = h(m === 'bold' ? 'strong' : m === 'italic' ? 'em' : 'code', {}, node);
      return node;
    }
    if (n.type === 'link') return h('a', { href: safeHref(n.href) }, inline(n.content));
    if (n.type === 'hard_break') return h('br');
    return null;
  });
}

export function richtext(doc) {
  if (!doc || doc.type !== 'doc') return null;
  return h('div', { class: 'rt' }, (doc.content || []).map((b) => {
    switch (b.type) {
      case 'heading': return h(`h${Math.min(4, Math.max(2, b.level || 2))}`, {}, inline(b.content));
      case 'bullet_list': return h('ul', {}, (b.content || []).map((i) => h('li', {}, inline(i.content))));
      case 'ordered_list': return h('ol', {}, (b.content || []).map((i) => h('li', {}, inline(i.content))));
      case 'quote': return h('blockquote', {}, inline(b.content));
      default: return h('p', {}, inline(b.content));
    }
  }));
}

function href(value, refs) {
  if (!value) return null;
  if (value.kind === 'url') return safeHref(value.url);
  if (value.kind === 'content') return refs.contents?.[value.contentId]?.path || '#';
  return '#';
}

export function link(value, refs, cls, fallback = 'En savoir plus') {
  if (!value) return null;
  return h('a', { class: cls, href: href(value, refs) }, value.label || fallback);
}

const RATIOS = ['16:9', '3:2', '4:3', '1:1', '4:5', '3:4'];
const step = (n) => Math.round(Math.min(1, Math.max(0, n)) * 20) * 5;

/** Classes framing an image: chosen format and point to keep visible (see blocks.css). */
function framing(value, asset) {
  const classes = RATIOS.includes(value.ratio) ? [`crop-${value.ratio.replace(':', 'x')}`] : [];
  const f = value.focus || asset.focus;
  if (typeof f?.x === 'number' && typeof f?.y === 'number') classes.push('focus', `fx-${step(f.x)}`, `fy-${step(f.y)}`);
  return classes.map((c) => ` ${c}`).join('');
}

export function image(value, refs, cls) {
  const id = value?.assetId;
  if (!id) return null;
  const a = refs.assets?.[id];
  if (!a) return h('div', { class: `${cls} img-pending`, 'data-asset-pending': id }, 'Image en cours de traitement…');
  const img = h('img', { class: cls + framing(value, a), src: a.url, alt: value.alt || a.alt || '', width: a.width, height: a.height, loading: 'lazy' });
  const sources = (a.variants || []).filter((v) => v.size < a.size)
    .sort((x, y) => x.size - y.size)
    .map((v) => h('source', { type: v.mime, srcset: v.url, width: v.width, height: v.height }));
  return sources.length ? h('picture', {}, sources, img) : img;
}

const field = (name, tag, value, attrs = {}) => (value ? h(tag, { ...attrs, 'data-epic-field': name }, value) : null);
const heading = (f, tag = 'h2') => field(f.heading !== undefined ? 'heading' : 'title', tag, f.heading ?? null);
const lines = (s) => String(s || '').split('\n').map((l) => l.trim()).filter(Boolean);
const anchor = (id) => `b-${String(id).slice(-8)}`;

const ICON_PATHS = {
  star: 'M12 3l2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2L3 9.6l6.2-.9z',
  heart: 'M12 20s-7-4.4-9-8.6C1.6 8 3.6 5 6.6 5c2 0 3.2 1 5.4 3 2.2-2 3.4-3 5.4-3 3 0 5 3 3.6 6.4C19 15.6 12 20 12 20z',
  leaf: 'M5 19c8 0 14-6 14-14-8 0-14 6-14 14zm0 0l7-7',
  shield: 'M12 3l8 3v6c0 4.5-3.4 8-8 9-4.6-1-8-4.5-8-9V6z',
  clock: 'M12 3a9 9 0 100 18 9 9 0 000-18zm0 4v5l3 2',
  map: 'M12 21s-6-5.5-6-11a6 6 0 0112 0c0 5.5-6 11-6 11zm0-9a2 2 0 100-4 2 2 0 000 4z',
  users: 'M9 11a3 3 0 100-6 3 3 0 000 6zm8 1a2.5 2.5 0 100-5M3 20c0-3 3-5 6-5s6 2 6 5m2-5c2.5 0 4 1.6 4 4',
  tool: 'M14 6a4 4 0 005 5l-8 8-3-3 8-8a4 4 0 01-2-2z',
  chat: 'M4 5h16v11H9l-5 4z',
  check: 'M5 12l4 4 10-10',
};
const icon = (name) => h('svg', { class: 'ico', viewBox: '0 0 24 24', 'aria-hidden': 'true' }, h('path', { d: ICON_PATHS[name] || ICON_PATHS.check }));

export const renderers = {
  // ---------------------------------------------------------------- headers
  hero: (f, refs) => h('section', { class: `hero hero-${f.variant || 'dark'}` },
    h('div', { class: 'hero-text' }, field('eyebrow', 'p', f.eyebrow, { class: 'eyebrow' }), h('h1', { 'data-epic-field': 'title' }, f.title || ''),
      h('div', { 'data-epic-field': 'description' }, richtext(f.description)), link(f.cta, refs, 'btn')),
    image(f.image, refs, 'hero-img')),
  hero_split: (f, refs) => h('section', { class: `split split-${f.image_side || 'right'}` },
    h('div', { class: 'split-text' }, field('eyebrow', 'p', f.eyebrow, { class: 'eyebrow' }), h('h1', { 'data-epic-field': 'title' }, f.title || ''),
      h('div', { 'data-epic-field': 'text' }, richtext(f.text)), h('div', { class: 'actions' }, link(f.cta, refs, 'btn'), link(f.secondary, refs, 'btn btn-ghost'))),
    h('div', { class: 'split-media' }, image(f.image, refs, 'split-img'))),
  page_header: (f) => h('header', { class: `page-header tone-${f.tone || 'tinted'}` },
    field('eyebrow', 'p', f.eyebrow, { class: 'eyebrow' }), h('h1', { 'data-epic-field': 'title' }, f.title || ''), field('intro', 'p', f.intro, { class: 'lead' })),
  hero_video: (f, refs) => h('section', { class: 'hero hero-dark hero-video' },
    h('div', { class: 'hero-text' }, h('h1', { 'data-epic-field': 'title' }, f.title || ''), field('subtitle', 'p', f.subtitle, { class: 'lead' }), link(f.cta, refs, 'btn')),
    h('a', { class: 'video-thumb', href: href(f.video, refs) || '#', 'aria-label': 'Lire la vidéo' }, image(f.poster, refs, 'hero-img'), h('span', { class: 'play', 'aria-hidden': 'true' }, '▶'))),
  // ---------------------------------------------------------------- content
  text: (f) => h('section', { class: 'text-block' }, heading(f), h('div', { 'data-epic-field': 'body' }, richtext(f.body))),
  text_image: (f, refs) => h('section', { class: `text-image split-${f.image_side || 'right'}` },
    h('div', {}, heading(f), h('div', { 'data-epic-field': 'body' }, richtext(f.body)), link(f.link, refs, 'text-link')), image(f.image, refs, 'ti-img')),
  quote: (f, refs) => h('figure', { class: 'quote-block' }, h('blockquote', { 'data-epic-field': 'quote' }, f.quote || ''),
    (f.author || f.role) ? h('figcaption', {}, image(f.photo, refs, 'avatar'), h('span', {}, field('author', 'strong', f.author), field('role', 'span', f.role))) : null),
  marquee: (f) => {
    // two identical halves translate by -50% for a seamless loop; short lists repeat
    const words = lines(f.items);
    let row = words;
    while (row.length && row.length < 8) row = row.concat(words);
    const half = (hidden) => row.map((w) => h('span', { class: 'marquee-item', 'aria-hidden': hidden ? 'true' : null }, w));
    return h('section', { class: `marquee marquee-${f.style || 'accent'} marquee-${f.speed || 'normal'}`, 'aria-label': words.join(', ') },
      h('div', { class: 'marquee-track', 'data-epic-field': 'items' }, half(false), half(true)));
  },
  stat_item: (f) => h('div', { class: 'stat' }, h('strong', { 'data-epic-field': 'value' }, f.value || ''), h('span', { 'data-epic-field': 'label' }, f.label || '')),
  stats: (f, refs) => h('section', { class: 'section' }, heading(f), h('div', { class: 'stats' }, blocks(f.items, refs))),
  step_item: (f) => h('li', { class: 'step' }, h('h3', { 'data-epic-field': 'title' }, f.title || ''), field('body', 'p', f.body)),
  steps: (f, refs) => h('section', { class: 'section' }, heading(f), h('ol', { class: 'steps' }, blocks(f.items, refs))),
  timeline_item: (f) => h('li', { class: 'tl-item' }, h('time', { 'data-epic-field': 'date' }, f.date || ''), h('h3', { 'data-epic-field': 'title' }, f.title || ''), field('body', 'p', f.body)),
  timeline: (f, refs) => h('section', { class: 'section' }, heading(f), h('ol', { class: 'timeline' }, blocks(f.items, refs))),
  column_item: (f) => h('div', { class: 'col' }, field('heading', 'h3', f.heading), h('div', { 'data-epic-field': 'body' }, richtext(f.body))),
  columns: (f, refs) => h('section', { class: 'section' }, heading(f), h('div', { class: `grid cols-${f.columns || '2'}` }, blocks(f.items, refs))),
  callout: (f) => h('aside', { class: `callout callout-${f.tone || 'info'}`, role: 'note' }, field('title', 'strong', f.title), h('p', { 'data-epic-field': 'body' }, f.body || '')),
  // ---------------------------------------------------------------- grids
  card: (f, refs) => h('article', { class: 'card' }, image(f.image, refs, 'card-img'), h('h3', { 'data-epic-field': 'title' }, f.title || ''), field('body', 'p', f.body), link(f.link, refs, 'card-link')),
  cards: (f, refs) => h('section', { class: 'cards-block' }, heading(f), h('div', { class: `cards cols-${f.columns || '3'}` }, blocks(f.items, refs))),
  feature_item: (f) => h('div', { class: 'feature' }, icon(f.icon), h('h3', { 'data-epic-field': 'title' }, f.title || ''), field('body', 'p', f.body)),
  features: (f, refs) => h('section', { class: 'section' }, heading(f), field('intro', 'p', f.intro, { class: 'lead' }), h('div', { class: 'grid cols-3' }, blocks(f.items, refs))),
  team_member: (f, refs) => h('article', { class: 'person' }, image(f.photo, refs, 'person-img'), h('h3', { 'data-epic-field': 'name' }, f.name || ''), field('role', 'p', f.role, { class: 'muted' }), field('bio', 'p', f.bio), link(f.link, refs, 'text-link')),
  team: (f, refs) => h('section', { class: 'section' }, heading(f), h('div', { class: 'grid cols-4' }, blocks(f.items, refs))),
  testimonial: (f, refs) => h('figure', { class: 'testimonial' }, h('blockquote', { 'data-epic-field': 'quote' }, f.quote || ''),
    h('figcaption', {}, image(f.photo, refs, 'avatar'), h('span', {}, h('strong', { 'data-epic-field': 'author' }, f.author || ''), field('role', 'span', f.role)))),
  testimonials: (f, refs) => h('section', { class: 'section' }, heading(f), h('div', { class: 'grid cols-3' }, blocks(f.items, refs))),
  logo_item: (f, refs) => {
    const inner = image(f.image, refs, 'logo-img') || h('span', { class: 'logo-name' }, f.name || '');
    return f.link ? h('a', { class: 'logo-item', href: href(f.link, refs), title: f.name }, inner) : h('div', { class: 'logo-item', title: f.name }, inner);
  },
  logos: (f, refs) => h('section', { class: 'section' }, heading(f), h('div', { class: 'logos' }, blocks(f.items, refs))),
  gallery_item: (f, refs) => h('figure', { class: 'gallery-item' }, image(f.image, refs, 'gallery-img'), field('caption', 'figcaption', f.caption)),
  gallery: (f, refs) => h('section', { class: 'section' }, heading(f), h('div', { class: `grid cols-${f.columns || '3'}` }, blocks(f.items, refs))),
  // ---------------------------------------------------------------- conversion
  cta_banner: (f, refs) => h('section', { class: `cta cta-${f.tone || 'accent'}` },
    h('div', {}, h('h2', { 'data-epic-field': 'title' }, f.title || ''), field('text', 'p', f.text)),
    h('div', { class: 'actions' }, link(f.primary, refs, 'btn'), link(f.secondary, refs, 'btn btn-ghost'))),
  pricing_plan: (f, refs) => h('article', { class: `plan${f.highlighted ? ' plan-hl' : ''}` },
    h('h3', { 'data-epic-field': 'name' }, f.name || ''), h('p', { class: 'price' }, h('strong', { 'data-epic-field': 'price' }, f.price || ''), field('period', 'span', f.period)),
    lines(f.features).length ? h('ul', { 'data-epic-field': 'features' }, lines(f.features).map((l) => h('li', {}, l))) : null, link(f.cta, refs, 'btn', 'Choisir')),
  pricing: (f, refs) => h('section', { class: 'section' }, heading(f), field('intro', 'p', f.intro, { class: 'lead' }), h('div', { class: 'plans' }, blocks(f.items, refs))),
  comparison_row: (f) => h('tr', {}, h('th', { scope: 'row', 'data-epic-field': 'feature' }, f.feature || ''), h('td', { 'data-epic-field': 'a' }, f.a || '—'), h('td', { 'data-epic-field': 'b' }, f.b || '—')),
  comparison: (f, refs) => h('section', { class: 'section' }, heading(f), h('div', { class: 'table-wrap' }, h('table', { class: 'table' },
    h('thead', {}, h('tr', {}, h('th', {}, ''), h('th', { scope: 'col' }, f.label_a || 'A'), h('th', { scope: 'col' }, f.label_b || 'B'))), h('tbody', {}, blocks(f.items, refs))))),
  contact: (f) => h('section', { class: 'section contact' }, heading(f), field('text', 'p', f.text, { class: 'lead' }), h('dl', {},
    f.email ? [h('dt', {}, 'E-mail'), h('dd', {}, h('a', { href: `mailto:${f.email}` }, f.email))] : null,
    f.phone ? [h('dt', {}, 'Téléphone'), h('dd', {}, h('a', { href: `tel:${String(f.phone).replace(/[^+\d]/g, '')}` }, f.phone))] : null,
    f.address ? [h('dt', {}, 'Adresse'), h('dd', { class: 'pre' }, f.address)] : null,
    f.hours ? [h('dt', {}, 'Horaires'), h('dd', { class: 'pre' }, f.hours)] : null)),
  // Both variants are in the page; ab.js shows one. In the editor, `test.show` chooses.
  experiment: (f, refs, ctx) => {
    const t = ctx?.test || {};
    const live = Number.isInteger(t.share);
    const shown = t.show === 'b' ? 'b' : 'a';
    const part = (which) => h('div', { 'data-epic-variant': which, hidden: which !== shown }, blocks(f[which], refs));
    return h('div', { class: live ? 'ab ab-live' : 'ab', 'data-epic-experiment': live ? t.id : null, 'data-epic-share': live ? String(t.share) : null,
      'data-epic-goal': live ? t.goal : null, 'data-epic-events': live && refs.experiments ? refs.experiments : null }, part('a'), part('b'));
  },
  form_field: (f, refs, ctx) => {
    const name = `f_${ctx?.id || ''}`;
    const required = f.required === true;
    const label = h('span', { 'data-epic-field': 'label' }, f.label || '');
    const mark = required ? h('span', { class: 'req', 'aria-hidden': 'true' }, ' *') : null;
    if (f.kind === 'checkbox') return h('label', { class: 'form-check' }, h('input', { type: 'checkbox', name, value: 'oui', required }), label, mark);
    const control = f.kind === 'textarea' ? h('textarea', { name, rows: '5', maxlength: '5000', required })
      : f.kind === 'choice' ? h('select', { name, required }, h('option', { value: '' }, 'Choisir…'), lines(f.choices).map((c) => h('option', { value: c }, c)))
        : h('input', { type: f.kind === 'email' ? 'email' : f.kind === 'phone' ? 'tel' : 'text', name, maxlength: '500', autocomplete: f.kind === 'email' ? 'email' : f.kind === 'phone' ? 'tel' : null, required });
    return h('label', { class: 'form-field' }, h('span', {}, label, mark), control);
  },
  // `refs.forms`: address of the submissions of this page, "…/forms/{content}/" + block + "?locale=…"
  form: (f, refs, ctx) => h('section', { class: 'section form-block' }, heading(f), field('text', 'p', f.text, { class: 'lead' }),
    h('form', { 'data-epic-form': ctx?.id || '', method: 'post', action: refs.forms ? `${refs.forms.base}${ctx?.id || ''}${refs.forms.query || ''}` : null },
      blocks(f.items, refs),
      h('div', { class: 'form-trap', 'aria-hidden': 'true' }, h('label', {}, 'Site web', h('input', { type: 'text', name: 'website', tabindex: '-1', autocomplete: 'off' }))),
      f.consent ? h('label', { class: 'form-check' }, h('input', { type: 'checkbox', name: 'consent', value: 'oui', required: true }), h('span', { 'data-epic-field': 'consent' }, f.consent)) : null,
      h('button', { class: 'btn', type: 'submit' }, h('span', { 'data-epic-field': 'button_label' }, f.button_label || 'Envoyer')),
      h('p', { class: 'form-status', role: 'status', 'data-epic-form-status': true }))),
  newsletter: (f, refs) => h('section', { class: 'cta cta-light newsletter' }, h('div', {}, h('h2', { 'data-epic-field': 'title' }, f.title || ''), field('text', 'p', f.text), field('privacy', 'p', f.privacy, { class: 'small muted' })),
    h('div', { class: 'actions' }, link(f.action, refs, 'btn', f.button_label || "S'inscrire"))),
  // ---------------------------------------------------------------- media
  media: (f, refs) => h('figure', { class: `media media-${f.layout || 'contained'}` }, image(f.image, refs, 'media-img'), field('caption', 'figcaption', f.caption)),
  video: (f, refs) => h('figure', { class: 'section video' }, field('title', 'h2', f.title),
    h('a', { class: 'video-thumb', href: href(f.video, refs) || '#', 'aria-label': `Lire la vidéo ${f.title || ''}`.trim() }, image(f.poster, refs, 'video-img') || h('span', { class: 'video-blank' }), h('span', { class: 'play', 'aria-hidden': 'true' }, '▶')),
    field('caption', 'figcaption', f.caption)),
  map: (f, refs) => h('section', { class: 'section map' }, field('title', 'h2', f.title), h('p', { class: 'pre', 'data-epic-field': 'address' }, f.address || ''),
    h('a', { class: 'btn', href: f.link ? href(f.link, refs) : `https://www.openstreetmap.org/search?query=${encodeURIComponent(f.address || '')}` }, 'Voir sur la carte'),
    field('directions', 'p', f.directions, { class: 'pre muted' })),
  embed: (f, refs) => h('section', { class: 'section' }, h('a', { class: 'embed-card', href: href(f.link, refs) || '#' }, h('strong', { 'data-epic-field': 'title' }, f.title || ''), field('text', 'span', f.text), h('span', { class: 'muted small' }, 'Ouvrir ↗'))),
  // ---------------------------------------------------------------- structure
  faq_item: (f) => h('details', { class: 'faq-item' }, h('summary', { 'data-epic-field': 'question' }, f.question || ''), richtext(f.answer)),
  faq: (f, refs) => h('section', { class: 'faq' }, heading(f), blocks(f.items, refs)),
  tab_item: (f, refs, ctx) => h('details', { class: 'tab', name: ctx?.group, open: ctx?.first }, h('summary', { 'data-epic-field': 'label' }, f.label || ''), h('div', { 'data-epic-field': 'body' }, richtext(f.body))),
  tabs: (f, refs, ctx) => h('section', { class: 'section tabs' }, heading(f), blocks(f.items, refs, { group: `tabs-${anchor(ctx?.id || '')}` })),
  accordion_item: (f) => h('details', { class: 'faq-item' }, h('summary', { 'data-epic-field': 'title' }, f.title || ''), h('div', { 'data-epic-field': 'body' }, richtext(f.body))),
  accordion: (f, refs) => h('section', { class: 'faq' }, heading(f), blocks(f.items, refs)),
  table: (f) => {
    const rows = lines(f.rows).map((r) => r.split(';').map((c) => c.trim()));
    const head = f.header && rows.length ? rows.shift() : null;
    return h('section', { class: 'section' }, heading(f), h('div', { class: 'table-wrap' }, h('table', { class: 'table' },
      field('caption', 'caption', f.caption),
      head ? h('thead', {}, h('tr', {}, head.map((c) => h('th', { scope: 'col' }, c)))) : null,
      h('tbody', {}, rows.map((r) => h('tr', {}, r.map((c) => h('td', {}, c))))))));
  },
  divider: (f) => (f.style === 'space' ? h('div', { class: 'spacer', 'aria-hidden': 'true' }) : h('hr', { class: `divider divider-${f.style || 'line'}` })),
  // ---------------------------------------------------------------- navigation
  link_item: (f, refs) => h('li', {}, link(f.link, refs, '', 'Lien'), field('description', 'span', f.description, { class: 'muted small' })),
  breadcrumb: (f, refs) => h('nav', { class: 'breadcrumb', 'aria-label': "Fil d'Ariane" }, h('ol', {}, blocks(f.items, refs))),
  toc: (f, refs, ctx) => h('nav', { class: 'section toc', 'aria-label': f.title || 'Sommaire' }, h('strong', { 'data-epic-field': 'title' }, f.title || 'Sommaire'),
    h('ol', {}, (ctx?.headings || []).map((x) => h('li', {}, h('a', { href: `#${x.anchor}` }, x.label))))),
  link_list: (f, refs) => h('section', { class: 'section' }, heading(f), h('ul', { class: 'link-list' }, blocks(f.items, refs))),
  // ---------------------------------------------------------------- commerce (ADR-010)
  // The shop plugin fills the slot with its own product box; the link is the fallback.
  product_item: (f, refs, ctx) => {
    const id = shopId(f.product);
    return h('article', { class: 'product', 'data-epic-product': id },
      h('slot', { name: `product-${ctx?.id || ''}` }, id ? h('a', { class: 'product-link', href: shopLink(id, 'product') }, f.product.label || 'Voir le produit') : null));
  },
  products: (f, refs) => h('section', { class: 'section' }, heading(f), field('intro', 'p', f.intro, { class: 'lead' }), h('div', { class: `grid cols-${f.columns || '4'}` }, blocks(f.items, refs))),
  // The shop fills the slot with its own listing (limit and order are hints for it).
  category_products: (f, refs, ctx) => {
    const id = shopId(f.category);
    const limit = Number.isInteger(f.limit) && f.limit >= 1 && f.limit <= 24 ? f.limit : 8;
    return h('section', { class: 'section' }, heading(f), field('intro', 'p', f.intro, { class: 'lead' }),
      h('div', { class: 'category-products', 'data-epic-category': id, 'data-epic-limit': id ? String(limit) : null, 'data-epic-order': id ? (f.order || 'topseller') : null },
        h('slot', { name: `category-${ctx?.id || ''}` }, id ? h('a', { class: 'product-link', href: shopLink(id, 'category') }, f.category.label || 'Voir la catégorie') : null)));
  },
  new_products: collection('newest'),
  sale_products: collection('sale'),
  best_sellers: collection('topseller'),
};

function shopId(ref) {
  if (typeof ref?.id !== 'string') return null;
  if (ref.provider === 'prestashop') return /^[1-9]\d{0,9}$/.test(ref.id) && Number(ref.id) <= 4294967295 ? `ps-${ref.id}` : null;
  return /^[0-9a-f]{32}$/.test(ref.id) ? ref.id : null;
}

function shopLink(id, kind) {
  if (id.startsWith('ps-')) return `/index.php?controller=${kind}&id_${kind}=${id.slice(3)}`;
  return kind === 'product' ? `/detail/${id}` : `/navigation/${id}`;
}

function collection(order) {
  return (f, refs, ctx) => h('section', { class: 'section' }, heading(f),
    h('div', { class: 'category-products', 'data-epic-collection': order,
      'data-epic-limit': Number.isInteger(f.limit) && f.limit >= 1 && f.limit <= 24 ? String(f.limit) : '8' },
      h('slot', { name: `category-${ctx?.id || ''}` })));
}

const STYLES = [
  ['background', 'bg', ['soft', 'accent', 'dark']],
  ['spaceTop', 'pt', ['none', 'small', 'large', 'huge']],
  ['spaceBottom', 'pb', ['none', 'small', 'large', 'huge']],
  ['align', 'align', ['left', 'center', 'right']],
  ['width', 'width', ['narrow', 'wide', 'full']],
  ['hideOn', 'hide', ['mobile', 'desktop']],
];
/** Classes of a block's `style`: only the known choices (see blocks.css). */
const SCREEN = [...STYLES.slice(1, 5),
  ['textSize', 'text', ['small', 'medium', 'large']],
  ['visibility', 'visibility', ['visible', 'hidden']]];
export const styleClasses = (style) => {
  const classes = (obj, choices, prefix = '') => choices
    .filter(([key, , allowed]) => allowed.includes(obj?.[key]))
    .map(([key, name]) => `s-${prefix}${name}-${obj[key]}`);
  return [...classes(style, STYLES), ...classes(style?.desktop, SCREEN, 'd-'),
    ...classes(style?.tablet, SCREEN, 't-'), ...classes(style?.mobile, SCREEN, 'm-')];
};

/** Renders a list of blocks. `ctx` is passed to the renderers (tabs group, table of contents). */
export function blocks(list = [], refs = {}, ctx = {}) {
  const items = list || [];
  const headings = ctx.headings || items
    .filter((b) => b.component !== 'toc' && (b.fields?.heading || (b.component !== 'hero' && b.fields?.title)))
    .map((b) => ({ anchor: anchor(b.id), label: b.fields.heading || b.fields.title }));
  return items.map((b, i) => {
    const render = renderers[b.component];
    const node = render
      ? render(b.fields || {}, refs, { ...ctx, id: b.id, first: i === 0, headings, test: b.experiment })
      : h('div', { class: 'unknown' }, `Composant inconnu : ${b.component}`);
    node.attrs = { ...node.attrs, 'data-epic-block-id': b.id, 'data-epic-component': LABELS[b.component] || b.component };
    if (!ctx.group && !node.attrs.id) node.attrs.id = anchor(b.id);
    const style = styleClasses(b.style);
    if (style.length) node.attrs.class = [node.attrs.class, ...style].filter(Boolean).join(' ');
    return node;
  });
}

const VOID = new Set(['br', 'hr', 'img', 'source', 'input']);
const escHtml = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

/** Serialises a tree to HTML (server rendering). Text and attributes are escaped. */
export function toHtml(node) {
  if (Array.isArray(node)) return node.map(toHtml).join('');
  if (typeof node === 'string' || typeof node === 'number') return escHtml(node);
  if (!node) return '';
  const attrs = Object.entries(node.attrs || {})
    .filter(([, v]) => v !== null && v !== undefined && v !== false)
    .map(([k, v]) => (v === true ? ` ${k}` : ` ${k}="${escHtml(v)}"`)).join('');
  if (VOID.has(node.tag)) return `<${node.tag}${attrs}>`;
  return `<${node.tag}${attrs}>${node.children.map(toHtml).join('')}</${node.tag}>`;
}
