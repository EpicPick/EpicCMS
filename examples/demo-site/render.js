// Renders EpicCMS content with plain DOM APIs (never innerHTML on content).
// The block renderers live in render-core.js, shared with the SSR demo: this file only
// turns their trees into DOM nodes. Each block carries data-epic-block-id so the visual
// editor can select it.
import { blocks as coreBlocks, richtext as coreRichtext, link } from './render-core.js';
import { themeCss, themeClasses } from './theme.js';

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

/** Turns a render-core tree into DOM nodes (text stays text). */
export function toDom(node) {
  if (Array.isArray(node)) return node.map(toDom);
  if (typeof node === 'string' || typeof node === 'number') return document.createTextNode(String(node));
  const svg = node.tag === 'svg' || node.tag === 'path';
  const n = svg ? document.createElementNS('http://www.w3.org/2000/svg', node.tag) : document.createElement(node.tag);
  for (const [k, v] of Object.entries(node.attrs || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k === 'class') n.setAttribute('class', v);
    else n.setAttribute(k, v === true ? '' : String(v));
  }
  for (const c of node.children || []) n.append(toDom(c));
  return n;
}

export const richtext = (doc) => { const t = coreRichtext(doc); return t ? toDom(t) : null; };

export function blocks(list = [], refs = {}) {
  return coreBlocks(list, refs).map(toDom);
}

/** Renders a page (fields + references) into `root`. Returns asset ids not yet resolved. */
export function renderPage(root, data) {
  const fields = data.content || {};
  const refs = { ...(data.references || { contents: {}, assets: {} }), forms: data.forms, experiments: data.experiments };
  root.replaceChildren(...blocks(fields.body, refs));
  if (!fields.body || fields.body.length === 0) root.append(el('section', { class: 'text-block' }, el('h1', {}, fields.title || data.name || ''), el('p', { class: 'muted' }, 'Cette page ne contient encore aucune section.')));
  document.title = data.seo?.title || fields.title || 'Atelier Lumen';
  let description = document.head.querySelector('meta[name=description]');
  if (!description) {
    description = el('meta', { name:'description' });
    document.head.append(description);
  }
  description.content = data.seo?.description || '';
  return [...root.querySelectorAll('[data-asset-pending]')].map((n) => n.getAttribute('data-asset-pending'));
}

export function renderHeader(root, data) {
  const f = data?.content;
  if (!root || !f?.site_name || !Array.isArray(f.items)) return;
  root.querySelector('.logo').textContent = f.site_name;
  const links = f.items.map(item => link(item.fields?.link, data.references || {}, '')).filter(Boolean);
  root.querySelector('nav').replaceChildren(...links.map(toDom));
}

/** Applies a published `site_theme` global: validated custom properties and root classes. */
export function applyTheme(data) {
  const f = data?.content;
  if (!f) return;
  let style = document.getElementById('epic-theme');
  if (!style) {
    style = el('style', { id: 'epic-theme' });
    document.head.append(style);
  }
  style.textContent = themeCss(f);
  document.documentElement.classList.add(...themeClasses(f));
}

export function renderFooter(root, data) {
  if (!data) return;
  const f = data.content || {};
  root.replaceChildren(el('p', {}, f.tagline || ''));
  if (f.contact_email) root.append(el('a', { href: `mailto:${f.contact_email}` }, f.contact_email));
  if (Array.isArray(f.links)) root.append(el('ul', {}, blocks(f.links, data.references)));
}
