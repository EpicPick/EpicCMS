// <epic-region>: server-rendered EpicCMS content inside a shop or any site (ADR-010).
//
//   <script type="module" src="https://cms.example.com/sdk/epic-region.js"></script>
//
// Outside the editor this script only attaches declarative shadow roots for browsers
// that do not support them. Inside the editor's preview iframe it loads the preview
// bridge and redraws the region of the edited content from the draft, block by block.
// Content is always rendered as text (render-core.js), never as HTML.
import { blocks, renderers } from './render-core.js';
import { enhanceForms } from './forms.js';
import { runExperiments } from './ab.js';

const base = new URL('.', import.meta.url);
const SVG = new Set(['svg', 'path']);

function toDom(node) {
  if (Array.isArray(node)) return node.map(toDom);
  if (typeof node === 'string' || typeof node === 'number') return document.createTextNode(String(node));
  const el = SVG.has(node.tag) ? document.createElementNS('http://www.w3.org/2000/svg', node.tag) : document.createElement(node.tag);
  for (const [k, v] of Object.entries(node.attrs || {})) {
    if (v === null || v === undefined || v === false) continue;
    el.setAttribute(k, v === true ? '' : String(v));
  }
  for (const c of node.children || []) el.append(toDom(c));
  return el;
}

/** Shadow root of a region, created from its template or from scratch. */
function rootOf(region) {
  if (region.shadowRoot) return region.shadowRoot;
  const template = region.querySelector(':scope > template[shadowrootmode]');
  const root = region.attachShadow({ mode: 'open' });
  if (template) {
    root.append(template.content.cloneNode(true));
    template.remove();
  } else {
    const link = document.createElement('link');
    link.rel = 'stylesheet';
    link.href = new URL('epic-region.css', base).href;
    const wrapper = document.createElement('div');
    wrapper.className = 'epic-root';
    root.append(link, wrapper);
  }
  return root;
}

class EpicRegion extends HTMLElement {
  connectedCallback() {
    const root = rootOf(this);
    enhanceForms(root);
    runExperiments(root);
  }
}
if (!customElements.get('epic-region')) customElements.define('epic-region', EpicRegion);

// Only the shop can supply HTML. Draft fields supply identifiers and sort hints.
async function refreshBoxes(region, wrapper, signal) {
  const path = region.dataset.epicBoxes;
  if (!path) return;
  const url = new URL(path, location.href);
  if (url.origin !== location.origin) return;
  const items = [];
  for (const slot of wrapper.querySelectorAll('[data-epic-product] > slot, [data-epic-category] > slot, [data-epic-collection] > slot')) {
    const { epicProduct, epicCategory, epicCollection, epicLimit, epicOrder } = slot.parentElement.dataset;
    items.push([slot.name, { id: epicProduct || epicCategory, limit: epicLimit, order: epicOrder, collection: epicCollection }]);
  }
  region.querySelectorAll(':scope > .epic-product-box').forEach((box) => box.remove());
  for (let i = 0; i < items.length; i += 4) {
    const batch = Object.fromEntries(items.slice(i, i + 4));
    const response = await fetch(url, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      redirect: 'error', body: JSON.stringify(batch), signal,
    });
    if (!response.ok) continue;
    const boxes = await response.json();
    if (signal.aborted) return;
    for (const name of Object.keys(batch)) {
      if (typeof boxes[name] !== 'string') continue;
      const box = document.createElement('div');
      box.className = 'epic-product-box';
      box.slot = name;
      box.append(...new DOMParser().parseFromString(boxes[name], 'text/html').body.childNodes);
      region.append(box);
    }
  }
  if (items.length) await window.PluginManager?.initializePlugins();
}

async function preview() {
  const regions = [...document.querySelectorAll('epic-region')];
  if (!regions.length) return;
  const { createEpicCMS } = await import(new URL('preview-bridge.js', base).href);
  const space = regions[0].getAttribute('data-epic-space') || '';
  const site = createEpicCMS({ space, components: { ...renderers, site_theme: () => {} } });
  let target = null;
  let boxes;
  let refs = { contents: {}, assets: {} };
  const draw = (fields) => {
    if (!target) return [];
    const root = rootOf(target);
    const wrapper = root.querySelector('.epic-root');
    const field = target.getAttribute('data-epic-field') || 'body';
    wrapper.replaceChildren(...toDom(blocks(fields?.[field] || [], refs)));
    boxes?.abort();
    boxes = new AbortController();
    refreshBoxes(target, wrapper, boxes.signal).catch(() => { /* Keep fallback links. */ });
    return [...wrapper.querySelectorAll('[data-asset-pending]')];
  };
  const bridge = site.preview({
    cmsOrigin: base.origin,
    incremental: true,
    framework: 'epic-region',
    async onInit(ctx) {
      const draft = (await ctx.fetchDraft()).data;
      refs = draft.references || refs;
      target = regions.find((r) => r.getAttribute('data-epic-content') === ctx.contentId)
        || regions.find((r) => r.getAttribute('data-epic-path') === draft.path) || null;
      draw(draft.content);
    },
    async onContentUpdated(doc, payload, ctx) {
      const pending = draw(doc.fields);
      if (payload.saved && pending.length) {
        refs = (await ctx.fetchDraft()).data.references || refs;
        draw(doc.fields);
      }
    },
  });
  window.__epicBridge = bridge;
}

const params = new URLSearchParams(location.search);
if (params.has('epic_preview') && window.parent !== window) {
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', preview, { once: true });
  else preview();
}
