// Benchmark dataset (ADR §10): 10 spaces, 10 000 contents, 3 locales, ~20 blocks per document.
// Usage: node tests/bench/seed.mjs  (needs var/demo-credentials.json for the admin login)
import { readFileSync, writeFileSync } from 'node:fs';
const BASE = process.env.CMS || 'http://localhost:8080';
const creds = JSON.parse(readFileSync(process.env.BENCH_CREDENTIALS || 'var/demo-credentials.json', 'utf8'));
const SPACES = Number(process.env.SPACES || 10), PER_SPACE = Number(process.env.PER_SPACE || 1000), CONC = 16;
let cookie = '', csrf = '';
async function api(method, path, body) {
  const r = await fetch(`${BASE}/api/v1/${path}`, { method, headers: { 'content-type': 'application/json', cookie, 'x-csrf-token': csrf }, body: body ? JSON.stringify(body) : undefined });
  const t = await r.text();
  if (!r.ok) throw new Error(`${method} ${path} -> ${r.status} ${t.slice(0, 200)}`);
  return t ? JSON.parse(t) : null;
}
const login = await fetch(`${BASE}/api/v1/auth/login`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(creds.users.admin) });
if (!login.ok) throw new Error(`Login failed: ${login.status}`);
cookie = login.headers.get('set-cookie').split(';')[0];
csrf = (await login.json()).csrfToken;
const components = JSON.parse(readFileSync('tests/bench/components.json', 'utf8'));
const rt = (t) => ({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: t }] }] });
const uuid = () => crypto.randomUUID();
function body(i) {
  const blocks = [{ id: uuid(), component: 'hero', schemaVersion: 1, fields: { title: `Page ${i}`, description: rt('Lorem ipsum dolor sit amet. '.repeat(3)), variant: 'dark' } }];
  for (let b = 0; b < 18; b++) blocks.push({ id: uuid(), component: 'text', schemaVersion: 1, fields: { heading: `Section ${b}`, body: rt('Contenu de démonstration pour le benchmark. '.repeat(6)) } });
  blocks.push({ id: uuid(), component: 'faq', schemaVersion: 1, fields: { heading: 'FAQ', items: [{ id: uuid(), component: 'faq_item', schemaVersion: 1, fields: { question: 'Q ?', answer: rt('R.') } }] } });
  return blocks;
}
async function pool(n, fn) { let i = 0; await Promise.all(Array.from({ length: CONC }, async () => { while (i < n) { const k = i++; await fn(k); } })); }
const out = { spaces: {} };
const t0 = Date.now();
for (let s = 0; s < SPACES; s++) {
  const slug = `bench-${s}`;
  await api('POST', 'spaces', { organization: 'bench', name: `Bench ${s}`, slug, locales: ['fr-FR', 'en-GB', 'de-DE'] });
  for (const c of components) await api('POST', `spaces/${slug}/components`, { schema: c });
  const tok = await api('POST', `spaces/${slug}/tokens`, { kind: 'delivery', name: 'bench' });
  out.spaces[slug] = { token: tok.secret, count: PER_SPACE };
  await pool(PER_SPACE, async (i) => {
    const c = await api('POST', `spaces/${slug}/contents`, { type: 'page', name: `Page ${i}`, path: `/p/${i}` });
    const doc = { ...c.document, fields: { ...c.document.fields, body: body(i) } };
    const saved = await api('POST', `spaces/${slug}/contents/${c.id}/revisions`, { expectedVersion: 1, document: doc });
    await api('POST', `spaces/${slug}/contents/${c.id}/publish`, { revision: saved.version });
    for (const l of ['en-GB', 'de-DE']) {
      await api('POST', `spaces/${slug}/contents/${c.id}/translations`, { sourceLocale: 'fr-FR', targetLocale: l });
      await api('POST', `spaces/${slug}/contents/${c.id}/publish`, { locale: l, revision: 1 });
    }
  });
  console.log(`${slug}: ${PER_SPACE} contents (${((Date.now() - t0) / 1000).toFixed(0)} s)`);
}
writeFileSync('var/bench-spaces.json', JSON.stringify(out, null, 2));
console.log(`dataset ready in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
