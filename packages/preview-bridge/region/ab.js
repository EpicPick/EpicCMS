// A/B tests of the kit: picks the variant of each visitor and sends anonymous counts.
//
//   import { runExperiments } from '<CMS>/sdk/ab.js';
//   runExperiments(document, { events: '<CMS>/delivery/v1/{space}/experiments/' });
//
// The page holds both variants, so it can be cached for everyone. The browser remembers
// one number per test: the same visitor keeps the same variant, and raising the share of
// B only moves people from A to B. No identifier is ever sent.
//
// Nothing is stored nor counted, and A is shown, when the visitor's browser refuses
// tracking (Global Privacy Control) or when the site says so:
//   <html data-epic-ab="off">      e.g. until the visitor accepts measurement
const KEY = 'epic-ab:';
const started = new WeakSet();

const allowed = () => navigator.globalPrivacyControl !== true
  && document.documentElement.dataset.epicAb !== 'off'
  && !/bot|crawl|spider|headless|lighthouse/i.test(navigator.userAgent);

function recall(id) {
  try {
    const v = JSON.parse(localStorage.getItem(KEY + id));
    if (v && v.n >= 0 && v.n < 100) return v;
  } catch { /* storage refused, or an unreadable value */ }
  return null;
}

function remember(id, state) {
  try {
    localStorage.setItem(KEY + id, JSON.stringify(state));
    return true;
  } catch {
    return false;
  }
}

function show(el, variant) {
  for (const part of el.children) {
    const which = part.getAttribute('data-epic-variant');
    if (which) part.hidden = which !== variant;
  }
  el.setAttribute('data-epic-shown', variant);
}

function send(events, id, variant, event) {
  const body = JSON.stringify({ variant, event });
  // text/plain: no preflight, and the request survives the change of page
  fetch(`${events}${id}`, { method: 'POST', body, keepalive: true, credentials: 'omit', headers: { 'Content-Type': 'text/plain' } }).catch(() => {});
}

export function runExperiments(root, options = {}) {
  for (const el of root.querySelectorAll('[data-epic-experiment]')) {
    if (started.has(el)) continue;
    started.add(el);
    const id = el.getAttribute('data-epic-experiment');
    const share = Number(el.getAttribute('data-epic-share'));
    const goal = el.getAttribute('data-epic-goal');
    const events = options.events || el.getAttribute('data-epic-events');
    if (!allowed() || !(share > 0)) { show(el, 'a'); continue; }
    const state = recall(id) || { n: Math.random() * 100 };
    const variant = state.n < share ? 'b' : 'a';
    show(el, variant);
    // without memory, each page view would count as a new visitor
    if (!remember(id, state) || !events) continue;
    const once = (event) => {
      const now = recall(id) || state;
      if (now[event] || (event !== 'view' && !now.view)) return;
      now[event] = 1;
      if (remember(id, now)) send(events, id, variant, event);
    };
    // counted when the visitor can really see it
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      once('view');
    }, { threshold: 0.2 });
    seen.observe(el);
    if (goal === 'click') {
      el.addEventListener('click', (e) => {
        const target = e.composedPath()[0];
        if (target instanceof Element && target.closest('a[href], button')) { once('view'); once('click'); }
      });
    } else if (goal === 'form') {
      // any form of the page: the test is often a banner above it
      root.addEventListener('epic-form-sent', () => once('form'));
    }
  }
}
