// Render locally, even before a project has a preview origin. The shadow tree
// shares the demo site's styles but cannot submit a form or follow a link.
import { blocks, richtext, h } from '../../examples/demo-site/render-core.js';
import theme from '../../examples/demo-site/styles.css';
import components from '../../examples/demo-site/blocks.css';
import themeRules from '../../examples/demo-site/theme.css';
import { themeCss, themeClasses } from '../../examples/demo-site/theme.js';

const sheet = new CSSStyleSheet();
sheet.replaceSync(theme.replace(':root', '.paper') + components + `
  .paper { width: 1040px; padding: 28px 20px; line-height: 1.4; overflow-wrap: anywhere; }
  .hero:has(.hero-text:only-child), .split:has(.split-media:empty) { grid-template-columns: 1fr; }
  .split:has(.split-media:empty) .split-media { display:none; }
  .hero-text:only-child { max-width: 700px; }
  .article { padding: 36px 70px; }
  .article h1 { font-size: 46px; line-height: 1.1; }
  .unknown { padding: 30px; border: 1px dashed currentColor; }
`);

// Custom schemas may use the same field names as a kit block. Never accept
// arbitrary markup, element names, attributes or source URLs from the document.
const tags = new Set('div section header aside figure figcaption blockquote article time nav ul ol li h1 h2 h3 h4 p span a b strong em code br hr table thead tbody tr th td details summary address dl dt dd small svg path img form label input textarea select option button'.split(' '));
function dom(node, space, routes, images) {
  if (!node || typeof node !== 'object') return document.createTextNode(String(node ?? ''));
  if (!tags.has(node.tag)) return document.createTextNode('');
  const el = ['svg', 'path'].includes(node.tag)
    ? document.createElementNS('http://www.w3.org/2000/svg', node.tag)
    : document.createElement(node.tag);
  const attrs = node.attrs || {};
  for (const key of ['class', 'viewBox', 'fill', 'stroke', 'stroke-width', 'd', 'open', 'aria-hidden', 'aria-label', 'type', 'rows', 'hidden']) {
    if (attrs[key] != null && attrs[key] !== false && !/url\s*\(/i.test(attrs[key])) el.setAttribute(key, attrs[key]);
  }
  if (node.tag === 'img' && images?.has(attrs.src)) {
    el.loading = 'lazy';
    el.alt = String(attrs.alt || '');
    el.src = attrs.src;
  }
  if (node.tag === 'img' && space && /^[a-f0-9-]{36}$/i.test(attrs.src)) {
    el.loading = 'lazy';
    el.alt = String(attrs.alt || '');
    el.src = `/api/v1/spaces/${encodeURIComponent(space)}/assets/${attrs.src}/content`;
  }
  if (node.tag === 'a' && routes) {
    if (routes.has(attrs.href)) el.setAttribute('href', routes.get(attrs.href));
    else if (/^(mailto:[\w.+-]+@[\w.-]+|tel:\+?\d+)$/.test(attrs.href)) el.setAttribute('href', attrs.href);
  }
  if (node.tag === 'form') el.inert = true; // a picture of the form: nothing can be sent
  for (const child of node.children || []) el.append(dom(child, space, routes, images));
  return el;
}

class TemplatePreview extends HTMLElement {
  static observedAttributes = ['data-fields', 'data-space'];
  connectedCallback() {
    if (!this.shadowRoot) {
      this.attachShadow({ mode: 'open' }).adoptedStyleSheets = [sheet];
      this.paper = document.createElement('div');
      this.paper.className = 'paper';
      this.shadowRoot.append(this.paper);
    }
    this.observer = new ResizeObserver(() => {
      this.paper.style.zoom = String(this.clientWidth / 1040);
    });
    this.observer.observe(this);
    this.render();
  }
  disconnectedCallback() { this.observer?.disconnect(); }
  attributeChangedCallback() { if (this.isConnected && this.paper) this.render(); }
  render() {
    const space = this.dataset.space;
    try {
      const fields = JSON.parse(this.dataset.fields);
      const refs = { assets: Object.create(null) };
      function collect(value) {
        if (!value || typeof value !== 'object') return;
        if (space && typeof value.assetId === 'string') refs.assets[value.assetId] = { url: value.assetId };
        Object.values(value).forEach(collect);
      }
      collect(fields);
      const trees = [];
      if (fields.body?.type === 'doc' || fields.excerpt) {
        trees.push(h('article', { class: 'article' }, h('h1', {}, fields.title),
          h('p', { class: 'lead' }, fields.excerpt), richtext(fields.body)));
      }
      for (const value of Object.values(fields)) {
        if (Array.isArray(value) && value.some(b => b?.component)) {
          trees.push(...blocks(value.filter(b => b?.component), refs));
        }
      }
      if (!trees.length) {
        trees.push(h('section', { class: 'text-block' }, h('h1', {}, fields.title),
          ...Object.entries(fields).filter(([k, v]) => k !== 'title' && typeof v === 'string').map(([,v]) => h('p', {}, v)),
          h('p', { class: 'muted' }, 'Aucune section du kit à afficher.')));
      }
      this.paper.replaceChildren(...trees.map(tree => dom(tree, space)));
    } catch {
      this.paper.textContent = 'Ce modèle utilise des champs personnalisés que le kit ne sait pas afficher.';
    }
    this.scrollTop = 0;
  }
}
customElements.define('epic-template-preview', TemplatePreview);

// A script-free snapshot: navigation is confined to local fragments. A proposed
// theme adds its custom properties and root classes; its animations are pure CSS.
const siteStyle = theme + components + themeRules + `
  .site-header, .site-header nav { flex-wrap:wrap; }
  .site-header nav { flex:auto; }
  .site-header a:hover { text-decoration:underline; }
  .hero { grid-template-columns:1fr; }
  .site-page { overflow-wrap:anywhere; }
  .site-page:not(:target) { display:none; }
  body:not(:has(.site-page:target)) .site-page:first-child { display:block; }
`;

/** Standalone HTML of a proposal. `only` shows a single page (visual review). */
export function snapshot(site, prefix = '', only = null) {
  const doc = document.implementation.createHTMLDocument(site.name);
  doc.documentElement.lang = site.locale;
  const charset = doc.createElement('meta');
  charset.setAttribute('charset', 'utf-8');
  doc.head.prepend(charset);
  const viewport = doc.createElement('meta');
  viewport.name = 'viewport';
  viewport.content = 'width=device-width, initial-scale=1';
  const style = doc.createElement('style');
  style.textContent = siteStyle + (site.theme ? themeCss(site.theme) : '')
    + (Number.isInteger(only) ? `.site-page{display:none!important}#page-${only}{display:block!important}` : '');
  doc.head.append(viewport, style);
  if (site.theme) doc.documentElement.className = themeClasses(site.theme).join(' ');
  const routes = new Map(site.pages.map((p,i) => [p.key, `${prefix}#page-${i}`]));
  // only the signed URLs of the space's images chosen for this proposal
  const assets = Object.fromEntries(Object.entries(site.assets || {})
    .filter(([, a]) => typeof a?.url === 'string' && /^https?:\/\//.test(a.url))
    .map(([id, a]) => [id, { url: a.url, alt: a.alt || '', width: a.width, height: a.height }]));
  const images = new Set(Object.values(assets).map(a => a.url));
  const menu = h('nav', {}, site.pages.map(p => h('a', {href:p.key}, p.name)));
  for (const [i,page] of site.pages.entries()) {
    const root = doc.createElement('div');
    root.id = `page-${i}`;
    root.className = 'site-page';
    const tree = h('div', {},
      h('header', {class:'site-header'}, h('a', {class:'logo', href:'/'}, site.name), menu),
      blocks(page.fields.body, { assets }),
      h('div', {class:'site-footer'}, h('p', {}, site.tagline),
        site.email ? h('a', {href:`mailto:${site.email}`}, site.email) : null));
    root.append(dom(tree, null, routes, images));
    doc.body.append(root);
  }
  return '<!doctype html>' + doc.documentElement.outerHTML;
}

class SitePreview extends HTMLElement {
  connectedCallback() {
    const site = JSON.parse(this.dataset.site);
    const html = snapshot(site);
    const toolbar = document.createElement('div');
    toolbar.className = 'epic-site-toolbar';
    const name = document.createElement('strong');
    name.textContent = `${site.name} · ${site.pages.length} pages`;
    const download = document.createElement('a');
    download.className = 'btn btn-sm';
    download.download = 'index.html';
    download.textContent = 'Télécharger le site HTML';
    this.url = URL.createObjectURL(new Blob([html], {type:'text/html;charset=utf-8'}));
    download.href = this.url;
    toolbar.append(name, download);
    const frame = document.createElement('iframe');
    frame.title = 'Aperçu du site';
    frame.sandbox = '';
    frame.srcdoc = snapshot(site, 'about:srcdoc');
    const help = document.createElement('span');
    help.className = 'help';
    help.textContent = site.theme
      ? 'Testez le menu et demandez vos retouches à Epic. Le fichier autonome reprend cette proposition, son thème et ses animations.'
      : 'Le site branché sur cet espace garde son propre design : cet aperçu montre le contenu et l’enchaînement des sections, pas le rendu final.';
    if (Object.keys(site.assets || {}).length) help.textContent += ' Les images restent servies par EpicCMS : dans le fichier téléchargé, leurs liens expirent au bout d’une heure.';
    this.replaceChildren(toolbar, frame, help);
  }
  disconnectedCallback() { URL.revokeObjectURL(this.url); }
}
customElements.define('epic-site-preview', SitePreview);
