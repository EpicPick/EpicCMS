// Minimal static server for the demo site (no dependency). SPA fallback to index.html.
// Allows framing by the EpicCMS admin only (CSP frame-ancestors).
import { createServer } from 'node:http';
import { readFile, stat } from 'node:fs/promises';
import { extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('.', import.meta.url)));
const port = Number(process.env.PORT || 4000);
const cms = process.env.EPICCMS_ORIGIN || 'http://localhost:8080';
const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.png': 'image/png', '.svg': 'image/svg+xml', '.json': 'application/json' };

createServer(async (req, res) => {
  const url = new URL(req.url, `http://localhost:${port}`);
  let file = normalize(join(root, decodeURIComponent(url.pathname)));
  if (url.pathname === '/example-image.png') {
    const body = await readFile(new URL('../../tests/fixtures/demo-hero.png', import.meta.url)).catch(() => null);
    res.writeHead(body ? 200 : 404, { 'content-type': 'image/png' }).end(body);
    return;
  }
  if (!file.startsWith(root) || url.pathname.includes('server.mjs')) {
    res.writeHead(404).end();
    return;
  }
  try {
    if ((await stat(file)).isDirectory()) file = join(file, 'index.html');
  } catch {
    file = join(root, 'index.html'); // client-side routing
  }
  try {
    const body = await readFile(file);
    res.writeHead(200, {
      'content-type': types[extname(file)] || 'application/octet-stream',
      'content-security-policy': `default-src 'self'; script-src 'self' ${cms}; connect-src 'self' ${cms}; img-src 'self' ${cms} data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'self' ${cms}`,
      'cache-control': 'no-cache',
      'x-content-type-options': 'nosniff',
    });
    res.end(body);
  } catch {
    res.writeHead(404, { 'content-type': 'text/plain' }).end('not found');
  }
}).listen(port, () => console.log(`demo site on http://localhost:${port} (framable by ${cms})`));
