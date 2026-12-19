// Render locally, even before a project has a preview origin. The shadow tree
// shares the demo site's styles but cannot submit a form or follow a link.
import { blocks, richtext, h } from '../../examples/demo-site/render-core.js';
import theme from '../../examples/demo-site/styles.css';
import components from '../../examples/demo-site/blocks.css';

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
const tags = new Set('div section header aside figure figcaption blockquote article time nav ul ol li h1 h2 h3 h4 p span a b strong em code br hr table thead tbody tr th td details summary address dl dt dd small svg path img'.split(' '));
function dom(node, space) {
  if (!node || typeof node !== 'object') return document.createTextNode(String(node ?? ''));
  if (!tags.has(node.tag)) return document.createTextNode('');
  const el = ['svg', 'path'].includes(node.tag)
    ? document.createElementNS('http://www.w3.org/2000/svg', node.tag)
    : document.createElement(node.tag);
  const attrs = node.attrs || {};
  for (const key of ['class', 'viewBox', 'fill', 'stroke', 'stroke-width', 'd', 'open']) {
    if (attrs[key] != null && attrs[key] !== false && !/url\s*\(/i.test(attrs[key])) el.setAttribute(key, attrs[key]);
  }
  if (node.tag === 'img' && space && /^[a-f0-9-]{36}$/i.test(attrs.src)) {
    el.loading = 'lazy';
    el.alt = String(attrs.alt || '');
    el.src = `/api/v1/spaces/${encodeURIComponent(space)}/assets/${attrs.src}/content`;
  }
  for (const child of node.children || []) el.append(dom(child, space));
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
