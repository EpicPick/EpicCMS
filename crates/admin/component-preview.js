import './template-preview.js';
import './site-frame.js';

// Optional, public examples only. Never send a schema, content or preview token.
class ComponentPreview extends HTMLElement {
  connectedCallback() {
    const { origin, key } = this.dataset;
    if (!origin || origin === location.origin || !/^https?:\/\//.test(origin)) return;
    const frame = document.createElement('iframe');
    frame.title = `Aperçu de ${key}`;
    frame.sandbox = 'allow-scripts allow-same-origin';
    frame.referrerPolicy = 'no-referrer';
    frame.src = `${origin}/epic-components.html`;
    frame.hidden = true;
    frame.onload = () => frame.contentWindow?.postMessage({ type: 'epic:example', key }, origin);
    this.receive = event => {
      if (event.origin !== origin || event.source !== frame.contentWindow) return;
      const data = event.data;
      if (data?.type !== 'epic:example-ready' || data.key !== key || !Number.isFinite(data.height)) return;
      frame.hidden = false;
      frame.style.height = `${Math.max(120, Math.min(540, Math.ceil(data.height)))}px`;
      this.classList.add('has-example');
    };
    window.addEventListener('message', this.receive);
    this.append(frame);
    this.frame = frame;
  }
  disconnectedCallback() {
    window.removeEventListener('message', this.receive);
    this.frame?.remove();
    this.classList.remove('has-example');
  }
}
customElements.define('epic-component-preview', ComponentPreview);
