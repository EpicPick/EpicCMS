// Delivery load test: N concurrent clients, mix of hot (cache hit) and cold paths.
// Usage: node tests/bench/load.mjs [seconds] [concurrency] [hotRatio]
import { readFileSync } from 'node:fs';
const BASE = process.env.CMS || 'http://localhost:8080';
const [secs = 30, conc = 100, hot = 0.7] = process.argv.slice(2).map(Number);
const { spaces } = JSON.parse(readFileSync('var/bench-spaces.json', 'utf8'));
const list = Object.entries(spaces);
const locales = ['fr-FR', 'en-GB', 'de-DE'];
const lat = []; let errors = 0, bytes = 0, hits = 0;
const end = Date.now() + secs * 1000;
async function worker() {
  while (Date.now() < end) {
    const [slug, { token, count }] = list[Math.floor(Math.random() * list.length)];
    const i = Math.random() < hot ? Math.floor(Math.random() * 20) : Math.floor(Math.random() * count);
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
lat.sort((a, b) => a - b);
const p = (q) => lat[Math.min(lat.length - 1, Math.floor(q * lat.length))].toFixed(1);
console.log(JSON.stringify({ seconds: secs, concurrency: conc, hotRatio: hot, requests: lat.length, rps: (lat.length / secs).toFixed(0), errors, cacheHitRatio: (hits / Math.max(1, lat.length - errors)).toFixed(2), avgPayloadKB: (bytes / Math.max(1, lat.length - errors) / 1024).toFixed(1), p50: p(0.5), p95: p(0.95), p99: p(0.99), clientRssMB: ((process.memoryUsage().rss - mem0) / 1e6).toFixed(0) }));
