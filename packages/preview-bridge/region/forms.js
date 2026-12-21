// Sends the kit's forms without leaving the page. Without this script the browser posts
// the form itself and the CMS answers with a small page.
//
//   import { enhanceForms } from '<CMS>/sdk/forms.js';
//   enhanceForms(document);            // or a shadow root
const done = new WeakSet();

export function enhanceForms(root) {
  if (done.has(root)) return;
  done.add(root);
  const since = Date.now();
  root.addEventListener('submit', async (event) => {
    const form = event.target;
    if (!(form instanceof HTMLFormElement) || !form.hasAttribute('data-epic-form')) return;
    event.preventDefault();
    if (document.documentElement.hasAttribute('data-epic-preview') || !form.getAttribute('action')) return;
    const status = form.querySelector('[data-epic-form-status]');
    const button = form.querySelector('button[type=submit]');
    const say = (text, state) => {
      if (!status) return;
      status.textContent = text;
      status.dataset.state = state;
    };
    form.querySelectorAll('[aria-invalid]').forEach((f) => f.removeAttribute('aria-invalid'));
    const answers = Object.fromEntries(new FormData(form).entries());
    answers.elapsed = String(Date.now() - since);
    if (button) button.disabled = true;
    say('Envoi…', 'busy');
    try {
      const res = await fetch(form.action, { method: 'POST', headers: { 'Content-Type': 'application/json' }, credentials: 'omit', body: JSON.stringify(answers) });
      const data = await res.json().catch(() => ({}));
      if (res.ok) {
        form.reset();
        form.dispatchEvent(new CustomEvent('epic-form-sent', { bubbles: true }));
        say(data.message || 'Merci, votre message a bien été envoyé.', 'ok');
      } else {
        const errors = Array.isArray(data.errors) ? data.errors : [];
        for (const e of errors) form.elements.namedItem(String(e.path).slice(1))?.setAttribute('aria-invalid', 'true');
        say(errors.map((e) => e.message).join(' ') || 'L’envoi a échoué. Réessayez dans un instant.', 'error');
      }
    } catch {
      say('L’envoi a échoué. Vérifiez votre connexion et réessayez.', 'error');
    } finally {
      if (button) button.disabled = false;
    }
  });
}
