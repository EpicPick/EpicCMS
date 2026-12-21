// Read-only view of the real site for one preview session: campaign versions and client
// reviews. Same checks as the editor's preview (origin, source window, session); the
// token is only sent by postMessage, never in an address.
const PROTOCOL = 'epiccms.preview';

class SiteFrame extends HTMLElement {
  static observedAttributes = ['data-session'];
  connectedCallback() {
    this.receive = (event) => this.onMessage(event);
    window.addEventListener('message', this.receive);
    this.load();
  }
  disconnectedCallback() {
    window.removeEventListener('message', this.receive);
    this.frame?.remove();
  }
  attributeChangedCallback() { if (this.isConnected && this.receive) this.load(); }
  load() {
    this.frame?.remove();
    this.frame = null;
    this.session = null;
    let s;
    try { s = JSON.parse(this.dataset.session || 'null'); } catch { return; }
    if (!s?.previewUrl) return;
    this.session = s;
    this.origin = new URL(s.previewUrl).origin;
    if (this.origin === location.origin || !(s.allowedOrigins || []).includes(this.origin)) return;
    const frame = document.createElement('iframe');
    frame.title = 'Aperçu du site';
    frame.sandbox = 'allow-scripts allow-same-origin allow-forms allow-popups';
    frame.referrerPolicy = 'strict-origin';
    frame.src = s.previewUrl;
    this.frame = frame;
    this.append(frame);
  }
  post(type, payload) {
    this.frame?.contentWindow?.postMessage({ protocol: PROTOCOL, version: 1, sessionId: this.session.sessionId, type, payload }, this.origin);
  }
  async onMessage(event) {
    const s = this.session;
    const d = event.data;
    if (!s || !this.frame || event.origin !== this.origin || event.source !== this.frame.contentWindow) return;
    if (d?.protocol !== PROTOCOL || d.version !== 1 || d.sessionId !== s.sessionId) return;
    if (d.type === 'bridge_ready') {
      const url = `/preview/v1/${encodeURIComponent(s.space)}/contents/${s.contentId}?locale=${encodeURIComponent(s.locale)}`;
      const res = await fetch(url, { headers: { Authorization: `Bearer ${s.token}` }, credentials: 'omit', cache: 'no-store' });
      if (!res.ok || this.session !== s) return;
      const { data } = await res.json();
      this.post('editor_init', {
        token: s.token, space: s.space, contentId: s.contentId, locale: s.locale, revision: data.revision, apiBase: location.origin,
        navigateSite: this.closest('[data-testid="campaign-preview"]') !== null,
        document: { component: data.type, schemaVersion: 1, fields: data.content, seo: data.seo }, selectedBlockId: null,
      });
      this.dispatchEvent(new CustomEvent('ready', { bubbles: true }));
    } else if (d.type === 'block_selected' && typeof d.payload?.blockId === 'string') {
      this.dispatchEvent(new CustomEvent('blockselected', { bubbles: true, detail: d.payload.blockId }));
    }
  }
  select(blockId) { if (this.session) this.post('select_block', { blockId }); }
}
if (!customElements.get('epic-site-frame')) customElements.define('epic-site-frame', SiteFrame);
