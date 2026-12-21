// Reference HTML for the Rust renderer (ADR-010), produced by the JS renderer.
//   node crates/delivery/tests/golden/generate.mjs          rewrite cases.json
//   node crates/delivery/tests/golden/generate.mjs --check  fail if it is stale
// `cargo test -p epiccms-delivery --test golden` compares the Rust output with it.
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { blocks, toHtml } from '../../../../examples/demo-site/render-core.js';
import { themeClasses, themeVariables } from '../../../../examples/demo-site/theme.js';

const here = (p) => fileURLToPath(new URL(p, import.meta.url));
const kit = JSON.parse(readFileSync(here('../../../application/kits/starter.json'), 'utf8'));

// Deterministic block ids, as the CMS stores them.
let n = 0;
const withIds = (list) => (list || []).map((b) => ({
  id: b.id || `0190aaaa-0000-7000-8000-${String(++n).padStart(12, '0')}`,
  component: b.component,
  ...(b.style ? { style: b.style } : {}),
  ...(b.experiment ? { experiment: b.experiment } : {}),
  fields: Object.fromEntries(Object.entries(b.fields || {}).map(([k, v]) =>
    [k, Array.isArray(v) && v.every((x) => x && x.component) ? withIds(v) : v])),
}));

const rich = (text) => ({ type: 'doc', content: [
  { type: 'heading', level: 3, content: [{ type: 'text', text: 'Titre <b>' }] },
  { type: 'paragraph', content: [{ type: 'text', text }, { type: 'hard_break' }, { type: 'text', text: 'gras', marks: ['bold', 'italic'] },
    { type: 'link', href: 'javascript:alert(1)', content: [{ type: 'text', text: 'lien' }] }] },
  { type: 'bullet_list', content: [{ content: [{ type: 'text', text: 'un' }] }, { content: [{ type: 'text', text: 'deux' }] }] },
  { type: 'ordered_list', content: [{ content: [{ type: 'text', text: '' }] }] },
  { type: 'quote', content: [{ type: 'text', text: '« cité »', marks: ['code'] }] },
] });
const img = { assetId: '0190bbbb-0000-7000-8000-000000000001', alt: '' };
const missing = { assetId: '0190bbbb-0000-7000-8000-00000000dead' };
const centred = { assetId: '0190bbbb-0000-7000-8000-000000000002' };
const url = { kind: 'url', url: 'https://exemple.fr/a?b=1&c="2"', label: 'Voir & comparer' };
const page = { kind: 'content', contentId: '0190cccc-0000-7000-8000-000000000001' };
const refs = {
  experiments: 'https://cms.test/delivery/v1/shop/experiments/',
  forms: { base: 'https://cms.test/delivery/v1/shop/forms/0190/', query: '?locale=fr-FR' },
  contents: { '0190cccc-0000-7000-8000-000000000001': { path: '/a-propos' } },
  assets: { '0190bbbb-0000-7000-8000-000000000001': {
    url: 'https://cms.test/delivery/v1/shop/assets/1/bol.jpg', alt: 'Un bol', width: 1200, height: 800, size: 90000,
    variants: [
      { mime: 'image/webp', url: 'https://cms.test/a.webp', width: 1200, height: 800, size: 40000 },
      { mime: 'image/avif', url: 'https://cms.test/a.avif', width: 1200, height: 800, size: 30000 },
      { mime: 'image/png', url: 'https://cms.test/a.png', width: 1200, height: 800, size: 120000 },
    ] },
    // the focal point of the media applies unless the content sets its own
    '0190bbbb-0000-7000-8000-000000000002': { url: 'https://cms.test/b.jpg', width: 900, height: 600, size: 10, focus: { x: 0.125, y: 1 } } },
};
const b = (component, fields, items) => ({ component, fields: items ? { ...fields, items } : fields });
const everything = [
  b('hero', { eyebrow: 'Atelier', title: 'Le <bois>', description: rich('Desc'), cta: url, image: img, variant: 'light' }),
  b('hero', { title: 'Sans image' }),
  { ...b('experiment', { a: [b('hero', { title: 'A' })], b: [b('text', { heading: 'B', body: rich('b') })] }), experiment: { id: '0190dddd-0000-7000-8000-000000000001', share: 30, goal: 'click' } },
  { ...b('experiment', { a: [b('divider', {})], b: [b('divider', {})] }), experiment: { show: 'b' } },
  b('experiment', {}),
  b('form', { heading: 'Écrivez-nous', text: 'Réponse sous 48 h', consent: 'J’accepte <tout>', success: 'Merci' }, [
    b('form_field', { label: 'Nom', kind: 'text', required: true }), b('form_field', { label: 'E-mail', kind: 'email' }), b('form_field', { label: 'Tél.', kind: 'phone' }),
    b('form_field', { label: 'Message', kind: 'textarea', required: true }), b('form_field', { label: 'Sujet', kind: 'choice', choices: 'Devis\n"Autre" & co\n' }), b('form_field', { label: 'Rappel', kind: 'checkbox' })]),
  b('form', {}),
  { ...b('text', { heading: 'Style', body: rich('x') }), style: { background: 'soft', spaceTop: 'huge', spaceBottom: 'none', align: 'center', width: 'narrow', hideOn: 'mobile' } },
  { ...b('divider', {}), style: { background: 'url(x)', align: 'right' } },
  { ...b('text', { heading: 'Responsive' }), style: { desktop: { width: 'wide' }, tablet: { spaceBottom: 'small', visibility: 'hidden' }, mobile: { spaceTop: 'none', textSize: 'large', align: 'left', width: 'url(x)' } } },
  b('hero_split', { title: 'Split', text: rich('x'), cta: page, secondary: url, image: missing, image_side: 'left' }),
  b('page_header', { eyebrow: 'E', title: 'Entête', intro: 'Intro', tone: 'dark' }),
  b('hero_video', { title: 'Vidéo', subtitle: 'Sous', cta: url, video: url, poster: img }),
  b('toc', { title: '' }),
  b('text', { heading: 'Texte', body: rich('Corps') }),
  b('text_image', { heading: 'TI', body: rich('b'), link: page, image: img }),
  b('quote', { quote: "L'atelier", author: 'Claire', role: 'Ébéniste', photo: img }),
  b('quote', { quote: 'Seule' }),
  b('marquee', { items: 'Chêne\n  Noyer \n\nFrêne', style: 'dark', speed: 'slow' }),
  b('marquee', { items: '' }),
  b('stats', { heading: 'Chiffres' }, [b('stat_item', { value: '35 ans', label: 'métier' }), b('stat_item', { value: 0 })]),
  b('steps', { heading: 'Étapes' }, [b('step_item', { title: 'Un', body: 'Corps' }), b('step_item', {})]),
  b('timeline', {}, [b('timeline_item', { date: '1987', title: 'Création', body: 'x' })]),
  b('columns', { heading: 'Cols', columns: '3' }, [b('column_item', { heading: 'C', body: rich('x') })]),
  b('callout', { title: 'Attention', body: 'Texte', tone: 'warning' }),
  b('callout', {}),
  b('cards', { heading: 'Cartes', columns: '2' }, [b('card', { title: 'Carte', body: 'x', image: img, link: url }), b('card', {})]),
  b('features', { heading: 'Atouts', intro: 'Intro' }, [b('feature_item', { icon: 'leaf', title: 'Local' }), b('feature_item', { icon: 'nope' })]),
  b('team', { heading: 'Équipe' }, [b('team_member', { name: 'Claire', role: 'R', bio: 'B', photo: img, link: page })]),
  b('testimonials', {}, [b('testimonial', { quote: 'Super', author: 'Sophie', role: 'Lyon', photo: missing })]),
  b('logos', { heading: 'Logos' }, [b('logo_item', { name: 'Durand', link: url }), b('logo_item', { name: '', image: img }), b('logo_item', {})]),
  b('gallery', { columns: '4' }, [b('gallery_item', { image: img, caption: 'Bol' })]),
  b('cta_banner', { title: 'Go', text: 'T', primary: url, secondary: page, tone: 'dark' }),
  b('pricing', { heading: 'Tarifs', intro: 'I' }, [b('pricing_plan', { name: 'A', price: '10 €', period: '/mois', features: 'x\ny', cta: url, highlighted: true }), b('pricing_plan', { name: 'B' })]),
  b('comparison', { heading: 'Comp', label_a: 'Nous' }, [b('comparison_row', { feature: 'Bois', a: 'Oui' })]),
  b('contact', { heading: 'Contact', text: 'T', email: 'a@b.fr', phone: '+33 (0)4 78 00 00 00', address: '1 rue\nLyon', hours: 'Lun' }),
  b('contact', {}),
  b('newsletter', { title: 'News', text: 'T', privacy: 'P', action: url, button_label: 'Go' }),
  b('newsletter', { title: 'News', action: url }),
  b('media', { image: img, caption: 'Légende', layout: 'wide' }),
  b('media', { image: { ...img, ratio: '16:9', focus: { x: 0.524, y: 0.026 } } }),
  b('media', { image: { ...centred, ratio: '4:5' } }),
  b('media', { image: { ...centred, ratio: 'url(x)', focus: { x: 3, y: -1 } } }),
  b('video', { title: 'Film', video: url, caption: 'C' }),
  b('video', { poster: img }),
  b('map', { title: 'Plan', address: '12 rue de l’Été, Lyon & co', directions: 'Métro A' }),
  b('map', { address: 'x', link: url }),
  b('embed', { title: 'Embed', text: 'T', link: url }),
  b('embed', {}),
  b('faq', { heading: 'FAQ' }, [b('faq_item', { question: 'Q ?', answer: rich('R') }), b('faq_item', {})]),
  b('tabs', { heading: 'Onglets' }, [b('tab_item', { label: 'A', body: rich('a') }), b('tab_item', { label: 'B' })]),
  b('accordion', {}, [b('accordion_item', { title: 'P', body: rich('p') })]),
  b('table', { heading: 'Table', caption: 'Cap', header: true, rows: 'a;b\n1; 2\n\n3' }),
  b('table', { rows: 'x' }),
  b('divider', { style: 'space' }),
  b('divider', { style: 'dots' }),
  b('divider', {}),
  b('breadcrumb', {}, [b('link_item', { link: page }), b('link_item', { link: url, description: 'D' })]),
  b('link_list', { heading: 'Liens' }, [b('link_item', {})]),
  b('products', { heading: 'Nos bols', intro: 'Faits main', columns: '3' }, [
    b('product_item', { product: { provider: 'shopware', id: '0123456789abcdef0123456789abcdef', label: 'Bol <grès>' } }),
    b('product_item', { product: { provider: 'shopware', id: '0123456789abcdef0123456789abcdef' } }),
    b('product_item', { product: { provider: 'shopware', id: 'NOT-AN-ID' } }),
    b('product_item', {}),
  ]),
  b('products', {}),
  b('category_products', { heading: 'Pulls', intro: 'Nos best-sellers', category: { provider: 'shopware', id: 'a515ae260223466f8e37471d279e6406', label: 'Pulls & <gilets>' }, limit: 6, order: 'price-asc' }),
  b('category_products', { category: { provider: 'shopware', id: 'a515ae260223466f8e37471d279e6406' }, limit: 99 }),
  b('category_products', { category: { provider: 'shopware', id: 'nope' } }),
  b('category_products', {}),
  b('new_products', { heading: 'Nouveautés', limit: 3 }),
  b('best_sellers', { limit: 99 }),
  b('sale_products', {}),
  b('category_products', { category: { provider: 'prestashop', id: '18' } }),
  b('products', {}, [b('product_item', { product: { provider: 'prestashop', id: '7', label: 'Bol' } })]),
  b('does_not_exist', { title: 'x' }),
];

const themes = [
  {},
  { mood: 'dark', accent: '#ABC', accent_2: 'red', background: '#000000', ink: '#ffffff', motion: 'none', display_font: 'didone', body_font: 'slab', cards: 'glass' },
  { mood: 'light', accent: '#fcfaf6', shape: 'round', hero: 'editorial', effect: 'aurora', texture: 'grain', headings: 'italic', display_font: 'mono', body_font: 'humanist' },
];

const cases = [
  { name: 'everything', list: withIds(everything), refs },
  ...kit.templates.map((t) => ({ name: `template-${t.key}`, list: withIds(Array.isArray(t.fields.body) ? t.fields.body : t.fields.sections), refs: {} })),
].map((c) => ({ ...c, html: toHtml(blocks(c.list, c.refs)) }));

const themeCases = themes.map((t) => ({ theme: t, classes: themeClasses(t).join(' '),
  vars: Object.entries(themeVariables(t)).map(([k, v]) => `${k}:${v}`).join(';') }));

const out = `${JSON.stringify({ cases, themes: themeCases }, null, 1)}\n`;
const file = here('cases.json');
if (process.argv.includes('--check')) {
  if (readFileSync(file, 'utf8').replace(/\r\n/g, '\n') !== out) {
    console.error('cases.json is stale: run node crates/delivery/tests/golden/generate.mjs');
    process.exit(1);
  }
  console.log('golden cases up to date');
} else {
  writeFileSync(file, out);
  console.log(`${cases.length} cases, ${themeCases.length} themes`);
}
