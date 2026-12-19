// One editor, one unpublished page. Run only on a disposable local instance.
import { readFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';
import { body } from './document.mjs';

const base = new URL(process.env.CMS);
if (!['localhost', '127.0.0.1'].includes(base.hostname) || !process.env.BENCH_CREDENTIALS) {
  throw new Error('Set CMS to a local test instance and supply BENCH_CREDENTIALS');
}
const [count = 300, interval = 1000] = process.argv.slice(2).map(Number);
if (!Number.isInteger(count) || count < 1 || !Number.isInteger(interval) || interval < 0) {
  throw new Error('Usage: node tests/bench/save.mjs [count] [intervalMs]');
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
const page = await post(`${space}/contents`, { type: 'page', name: 'Benchmark', path: '/save' });
const document = page.document;
document.fields.body = body(1);
let version = page.version;
async function save() {
  document.fields.body[0].fields.title = `Révision ${version + 1}`;
  const result = await post(`${space}/contents/${page.id}/revisions`, { expectedVersion: version, document });
  if (result.version !== version + 1) throw new Error('Unexpected revision number');
  version = result.version;
}
await save();
const start = performance.now();
const latencies = [];
for (let i = 0; i < count; i++) {
  await delay(Math.max(0, start + i * interval - performance.now()));
  const before = performance.now();
  await save();
  latencies.push(performance.now() - before);
}
latencies.sort((a, b) => a - b);
const p = q => Number(latencies[Math.ceil(q * count) - 1].toFixed(2));
console.log(JSON.stringify({ count, interval, version, seconds: (performance.now() - start) / 1000,
  bytes: Buffer.byteLength(JSON.stringify(document)), p50: p(.5), p95: p(.95), p99: p(.99), max: p(1) }));
