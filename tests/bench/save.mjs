// One unpublished page per concurrent editor. Run only on a disposable local instance.
import { readFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';
import { body } from './document.mjs';

const base = new URL(process.env.CMS);
if (!['localhost', '127.0.0.1'].includes(base.hostname) || !process.env.BENCH_CREDENTIALS) {
  throw new Error('Set CMS to a local test instance and supply BENCH_CREDENTIALS');
}
const [count = 300, interval = 1000, editors = 1] = process.argv.slice(2).map(Number);
if (![count, interval, editors].every(Number.isSafeInteger) || count < 1 || interval < 0 || editors < 1) {
  throw new Error('Usage: node tests/bench/save.mjs [count] [intervalMs] [editors]');
}
const admin = JSON.parse(readFileSync(process.env.BENCH_CREDENTIALS, 'utf8')).users.admin;
const headers = { 'content-type': 'application/json' };
async function post(path, payload) {
  const res = await fetch(new URL(`/api/v1/${path}`, base), {
    method: 'POST', headers, body: JSON.stringify(payload), redirect: 'error', signal: AbortSignal.timeout(15000),
  });
  if (!res.ok) throw new Error(`${path}: HTTP ${res.status}`);
  if (path === 'auth/login') headers.cookie = res.headers.get('set-cookie').split(';')[0];
  return res.json();
}
headers['x-csrf-token'] = (await post('auth/login', admin)).csrfToken;
const slug = `save-${Date.now()}`;
await post('spaces', { organization: 'bench', slug, name: 'Benchmark sauvegarde', locales: ['fr-FR'] });
const space = `spaces/${slug}`;
for (const schema of JSON.parse(readFileSync(new URL('./components.json', import.meta.url), 'utf8'))) {
  await post(`${space}/components`, { schema });
}
async function save(page) {
  const { document, version } = page;
  document.fields.body[0].fields.title = `Révision ${version + 1}`;
  const result = await post(`${space}/contents/${page.id}/revisions`, { expectedVersion: version, document });
  if (result.version !== version + 1) throw new Error('Unexpected revision number');
  page.version = result.version;
}
const pages = [];
for (let i = 0; i < editors; i++) {
  const page = await post(`${space}/contents`, { type: 'page', name: `Benchmark ${i}`, path: `/save-${i}` });
  page.document.fields.body = body(1);
  await save(page);
  pages.push(page);
}
const start = performance.now();
const latencies = [];
await Promise.all(pages.map(async page => {
  for (let i = 0; i < count; i++) {
    await delay(Math.max(0, start + i * interval - performance.now()));
    const before = performance.now();
    await save(page);
    latencies.push(performance.now() - before);
  }
}));
const seconds = (performance.now() - start) / 1000;
latencies.sort((a, b) => a - b);
const p = q => Number(latencies[Math.ceil(q * latencies.length) - 1].toFixed(2));
console.log(JSON.stringify({ count, interval, editors, total: latencies.length, versions: pages.map(p => p.version), seconds,
  bytes: Buffer.byteLength(JSON.stringify(pages[0].document)), p50: p(.5), p95: p(.95), p99: p(.99), max: p(1) }));
