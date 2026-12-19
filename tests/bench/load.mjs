// Delivery load test: N concurrent clients, mix of hot (cache hit) and cold paths.
// Usage: node tests/bench/load.mjs [seconds] [concurrency] [hotRatio]
import { readFileSync } from 'node:fs';
const BASE = process.env.CMS || 'http://localhost:8080';
const [secs = 30, conc = 100, hot = 0.7] = process.argv.slice(2).map(Number);
if (!Number.isFinite(secs) || secs <= 0 || !Number.isInteger(conc) || conc < 1 || !(hot >= 0 && hot <= 1)) {
  throw new Error('Expected positive seconds, integer concurrency and hotRatio in [0,1]');
}
const { spaces } = JSON.parse(readFileSync('var/bench-spaces.json', 'utf8'));
const list = Object.entries(spaces);
const locales = ['fr-FR', 'en-GB', 'de-DE'];
const lat = []; let errors = 0, bytes = 0, hits = 0;
const start = performance.now();
const end = start + secs * 1000;
async function worker() {
  while (performance.now() < end) {
    const [slug, { token, count }] = list[Math.floor(Math.random() * list.length)];
    const range = Math.random() < hot ? Math.min(20, count) : count;
    const i = Math.floor(Math.random() * range);
    const url = `${BASE}/delivery/v1/${slug}/content?slug=/p/${i}&locale=${locales[i % 3]}`;
    const t = performance.now();
    try {
      const r = await fetch(url, { headers: { authorization: `Bearer ${token}` } });
      const b = await r.arrayBuffer();
      if (r.status !== 200) errors++; else { bytes += b.byteLength; if (r.headers.get('x-epic-cache') === 'hit') hits++; }
    } catch { errors++; }
    lat.push(performance.now() - t);
  }
}
const mem0 = process.memoryUsage().rss;
await Promise.all(Array.from({ length: conc }, worker));
const elapsed = (performance.now() - start) / 1000;
lat.sort((a, b) => a - b);
const p = (q) => lat[Math.min(lat.length - 1, Math.floor(q * lat.length))].toFixed(1);
const successes = Math.max(1, lat.length - errors);
console.log(JSON.stringify({
  seconds: secs, elapsed: elapsed.toFixed(3), concurrency: conc, hotRatio: hot,
  requests: lat.length, rps: (lat.length / elapsed).toFixed(0), errors,
  cacheHitRatio: (hits / successes).toFixed(3), avgPayloadKiB: (bytes / successes / 1024).toFixed(1),
  p50: p(0.5), p95: p(0.95), p99: p(0.99),
  clientRssDeltaMB: ((process.memoryUsage().rss - mem0) / 1e6).toFixed(0),
}));
if (errors) process.exitCode = 1;
