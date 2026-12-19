// "Studio Nord" — second, independent EpicCMS client.
// Server-side rendering in plain Node.js (no framework, no dependency).
// Preview strategy: non-incremental. The bridge hands the preview token to this page;
// the page POSTs it (header, never URL) to this server, which renders the saved draft
// through the Preview API and returns the <main> HTML. No third-party cookie involved.
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';

const port = Number(process.env.PORT || 4100);
const config = (() => {
  try {
    return JSON.parse(readFileSync(new URL('./config.local.json', import.meta.url)));
  } catch {
    return JSON.parse(readFileSync(new URL('./config.example.json', import.meta.url)));
  }
})();
const cms = process.env.EPICCMS_ORIGIN || config.cms;

import { blocks, toHtml, renderers } from '../demo-site/render-core.js';

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
// Block renderers are shared with the browser demo (render-core.js); this server only
// serialises their trees to HTML. The block styles come from the same shared sheet.
const blockCss = readFileSync(new URL('../demo-site/blocks.css', import.meta.url), 'utf8');

const renderMain = (data) => toHtml(blocks(data.content.body || [], data.references || {})) || `<section class="text"><h1>${esc(data.content.title)}</h1></section>`;

function layout(title, main, preview) {
  const script = preview
    ? `<script type="module">
import { createBridge } from '${cms}/sdk/preview-bridge.js';
let ctx = null;
async function rerender() {
  const res = await fetch('/__preview/render', { method: 'POST', headers: { 'content-type': 'application/json', authorization: 'Bearer ' + ctx.token }, body: JSON.stringify({ space: ctx.space, contentId: ctx.contentId, locale: ctx.locale }) });
  if (!res.ok) throw new Error('render failed: ' + res.status);
  const y = window.scrollY;
  document.querySelector('main').innerHTML = await res.text(); // HTML escaped server-side
  window.scrollTo(0, y);
  document.documentElement.dataset.previewRevision = String(ctx.revision);
  bridge.refresh();
}
const bridge = createBridge({
  space: ${JSON.stringify(config.space)}, siteBlocks: ${JSON.stringify(Object.fromEntries(Object.keys(renderers).map(k=>[k,[1]])))},
  cmsOrigin: '${cms}', incremental: false, framework: 'node-ssr',
  async onInit(c) { ctx = c; await rerender(); },
  async onContentUpdated(doc, payload) { if (payload.saved) await rerender(); },
});
window.__epicBridge = bridge;
</script>`
    : '';
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${esc(title)}</title>
<style>body{margin:0;font-family:'Segoe UI',system-ui,sans-serif;background:#f4f6f8;color:#1d2733}header{padding:22px 8vw;background:#1d2733;color:#fff;font-weight:700;letter-spacing:.08em}main{max-width:960px;margin:0 auto;padding:32px 8vw}.hero{padding:56px 0;border-bottom:4px solid #2f80ed}.hero h1{font-size:48px;margin:0 0 12px}.text{padding:24px 0}.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:16px}.card{background:#fff;padding:18px;border-radius:6px}img{max-width:100%}</style><style>${blockCss}</style>
</head><body><header>STUDIO NORD</header><main>${main}</main>${script}</body></html>`;
}

async function cmsGet(path, token) {
  const res = await fetch(`${config.cms}${path}`, { headers: { authorization: `Bearer ${token}` } });
  return { status: res.status, body: res.ok ? await res.json() : null };
}

const headers = { 'content-type': 'text/html; charset=utf-8', 'content-security-policy': `default-src 'self'; script-src 'self' 'unsafe-inline' ${cms}; connect-src 'self' ${cms}; img-src 'self' ${cms} data:; style-src 'unsafe-inline'; frame-ancestors 'self' ${cms}`, 'x-content-type-options': 'nosniff' };

createServer(async (req, res) => {
  const url = new URL(req.url, `http://localhost:${port}`);
  try {
    if (req.method === 'POST' && url.pathname === '/__preview/render') {
      const token = (req.headers.authorization || '').replace(/^Bearer /, '');
      let raw = '';
      for await (const chunk of req) {
        raw += chunk;
        if (raw.length > 10_000) throw new Error('body too large');
      }
      const { space, contentId, locale } = JSON.parse(raw);
      const r = await cmsGet(`/preview/v1/${encodeURIComponent(space)}/contents/${encodeURIComponent(contentId)}?locale=${encodeURIComponent(locale)}`, token);
      if (!r.body) return res.writeHead(r.status, { 'content-type': 'text/plain' }).end('preview unavailable');
      return res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(renderMain(r.body.data));
    }
    if (url.searchParams.has('epic_preview')) {
      return res.writeHead(200, { ...headers, 'cache-control': 'no-store' }).end(layout('Preview — Studio Nord', '<p>Connecting to the editor…</p>', true));
    }
    const r = await cmsGet(`/delivery/v1/${config.space}/content?slug=${encodeURIComponent(url.pathname)}`, config.deliveryToken);
    if (!r.body) return res.writeHead(404, headers).end(layout('Not found', '<h1>Not found</h1>', false));
    res.writeHead(200, headers).end(layout(r.body.data.seo?.title || r.body.data.content.title, renderMain(r.body.data), false));
  } catch (e) {
    res.writeHead(500, { 'content-type': 'text/plain' }).end('error');
    console.error(e);
  }
}).listen(port, () => console.log(`demo SSR site on http://localhost:${port}`));
