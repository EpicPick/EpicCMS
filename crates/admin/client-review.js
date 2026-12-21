// Page opened by a client from a review link (/relecture#token). The token stays in the
// fragment, never sent in an address. The page shows the draft on the real site, collects
// comments on blocks and an answer; it cannot change or publish anything.
import './site-frame.js';

const token = location.hash.slice(1);
const el = (tag, attrs = {}, ...children) => {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith('on')) n.addEventListener(k.slice(2), v);
    else if (v === true) n.setAttribute(k, '');
    else if (v !== false && v != null) n.setAttribute(k, v);
  }
  n.append(...children.flat().filter((c) => c != null && c !== false));
  return n;
};

async function call(path, body, page) {
  if (page) path += `?page=${encodeURIComponent(page)}`;
  const res = await fetch(`/api/v1/client-review${path}`, {
    method: 'POST', credentials: 'omit', cache: 'no-store',
    headers: { 'content-type': 'application/json', 'x-review-token': token }, body: JSON.stringify(body || {}),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.errors?.[0]?.message || data.detail || 'Une erreur est survenue. Réessayez.');
  return data;
}

function message(text) {
  document.body.replaceChildren(el('main', { class: 'solo' }, el('h1', {}, 'Relecture'), el('p', {}, text)));
}

async function start(page) {
  if (!token.startsWith('ecms_lnk_')) return message('Ce lien est incomplet. Demandez-en un nouveau.');
  let data;
  try { data = await call('', {}, page); } catch (e) { return message(e.message); }
  const { review } = data;
  let block = null;
  let decision = review.decision;
  document.title = `Relecture · ${data.spaceName}`;

  const frame = el('epic-site-frame', { 'data-session': JSON.stringify(data.session) });
  const name = el('input', { id: 'name', maxlength: '80', autocomplete: 'name', required: true });
  try { name.value = localStorage.getItem('epic-review-name') || ''; } catch { /* private mode */ }
  name.addEventListener('change', () => { try { localStorage.setItem('epic-review-name', name.value); } catch { /* idem */ } });
  const text = el('textarea', { id: 'text', rows: '4', maxlength: '2000', required: true, placeholder: 'Votre remarque…' });
  const about = el('p', { class: 'about' });
  const error = el('p', { class: 'error', role: 'alert' });
  const list = el('ol', { class: 'comments' });
  const answer = el('p', { class: 'answer', role: 'status' });

  const showAbout = () => {
    about.replaceChildren(block ? 'Sur la section sélectionnée. ' : 'Cliquez sur une section de la page pour la commenter, ou écrivez sur la page entière.',
      block ? el('button', { type: 'button', class: 'link', onclick: () => { block = null; frame.select(null); showAbout(); } }, 'Page entière') : null);
  };
  const showComments = () => list.replaceChildren(...review.comments.map((c) => el('li', { class: c.resolved ? 'resolved' : null },
    el('strong', {}, c.author), c.resolved ? el('span', { class: 'done' }, ' Traité') : null, el('p', {}, c.message),
    c.blockId ? el('button', { type: 'button', class: 'link', onclick: () => frame.select(c.blockId) }, 'Voir la section') : null)));
  const showAnswer = () => {
    answer.className = `answer ${decision?.decision || ''}`;
    answer.textContent = !decision ? '' : `${decision.decision === 'approved' ? 'Page validée' : 'Modifications demandées'} par ${decision.by}${decision.revision === data.revision ? '' : ' (version précédente)'}.`;
  };
  const guard = async (button, run) => {
    error.textContent = '';
    if (!name.value.trim()) { error.textContent = 'Indiquez votre nom.'; name.focus(); return; }
    button.disabled = true;
    try { await run(); } catch (e) { error.textContent = e.message; } finally { button.disabled = false; }
  };
  const decide = (value) => (e) => guard(e.currentTarget, async () => {
    decision = await call('/decision', { author: name.value, decision: value, revision: data.revision }, review.id);
    showAnswer();
  });
  const send = el('button', { type: 'submit' }, 'Envoyer la remarque');
  const form = el('form', { onsubmit: (e) => {
    e.preventDefault();
    guard(send, async () => {
      review.comments.push(await call('/comments', { author: name.value, message: text.value, blockId: block }, review.id));
      text.value = '';
      showComments();
    });
  } }, el('label', { for: 'name' }, 'Votre nom'), name, el('label', { for: 'text' }, 'Remarque'), about, text, send);

  frame.addEventListener('blockselected', (e) => { block = e.detail; showAbout(); text.focus({ preventScroll: true }); });
  document.body.replaceChildren(
    el('main', { class: 'site' }, frame),
    el('aside', {}, el('header', {}, el('small', {}, data.spaceName), el('h1', {}, review.label), el('p', { class: 'muted' }, `${data.path} · version ${data.revision}`)),
      data.pages.length ? el('select', { 'aria-label': 'Page à relire', onchange: e => {
        e.target.disabled = true;
        start(e.target.value);
      } }, data.pages.map(p => el('option', { value: p.id, selected: p.id === review.id }, `${p.path} (${p.locale})`))) : null,
      el('div', { class: 'decision' }, el('button', { type: 'button', class: 'ok', onclick: decide('approved') }, 'Valider la page'), el('button', { type: 'button', onclick: decide('changes') }, 'Demander des modifications')),
      answer, error, form, list,
      el('p', { class: 'muted' }, 'Ce brouillon n’est pas public. Merci de ne pas partager ce lien.')));
  showAbout();
  showComments();
  showAnswer();
}
start();
