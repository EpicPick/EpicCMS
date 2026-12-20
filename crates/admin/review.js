// Page of Epic's visual review (/assistant-review), opened by a headless browser on
// the CMS host. The single-use ticket comes in the URL fragment, which is never sent
// to a server; it is exchanged once for the job, then removed from the address.
// A proposal is rendered with the same code as the HTML export; a draft is shown on
// the real website, driven exactly like the editor's preview (origin, source and
// session checked, token sent by postMessage only).
import { snapshot } from './template-preview.js';

const PROTOCOL = 'epiccms.preview';
const ticket = location.hash.slice(1);
history.replaceState(null, '', location.pathname);

function fail(message) {
  document.body.textContent = message;
}

// Pages are laid out in a frame of the requested width: headless browsers refuse
// narrow windows, and the server crops the shot to this frame.
function frameOf(job) {
  const frame = document.createElement('iframe');
  frame.style.width = `${Number(job.width) || 1280}px`;
  document.body.append(frame);
  return frame;
}

// The proposal replaces this page (a frame loaded this late is not painted before a
// headless shot). Its width is capped instead: 390 and 500 px fall on the same side
// of every breakpoint of the shared sheets.
function renderProposal(job) {
  const width = Number(job.width) || 1280;
  const html = snapshot(job.site, '', job.page)
    .replace('</head>', `<style>html{max-width:${width}px;overflow:hidden}</style></head>`);
  document.open();
  document.write(html);
  document.close();
}

function renderSite(job) {
  const frame = frameOf(job);
  frame.title = 'Site';
  frame.sandbox = 'allow-scripts allow-same-origin allow-forms';
  frame.referrerPolicy = 'strict-origin';
  frame.src = job.previewUrl;
  window.addEventListener('message', (ev) => {
    const d = ev.data;
    if (ev.origin !== job.origin || ev.source !== frame.contentWindow) return;
    if (!d || d.protocol !== PROTOCOL || d.version !== 1 || d.sessionId !== job.sessionId) return;
    if (d.type === 'bridge_ready') {
      frame.contentWindow.postMessage(
        { protocol: PROTOCOL, version: 1, sessionId: job.sessionId, type: 'editor_init', payload: job.init },
        job.origin,
      );
    } else if (d.type === 'render_error') {
      document.title = 'render_error';
    }
  });
}

(async () => {
  if (!/^ecms_rev_[\w-]+$/.test(ticket)) return fail('Ticket de relecture absent.');
  const res = await fetch('/assistant-review/job', { method: 'POST', headers: { 'x-review-ticket': ticket }, credentials: 'omit' });
  if (!res.ok) return fail('Ticket de relecture invalide ou expiré.');
  const job = await res.json();
  if (job.kind === 'snapshot') renderProposal(job);
  else if (job.kind === 'site') renderSite(job);
  else fail('Relecture inconnue.');
})();
