#!/usr/bin/env node
// Read-only management client. Never pass a token on the command line.
import { readFile } from 'node:fs/promises';
import { validateSiteBlocks } from './dist/preview-bridge.js';

async function check() {
  const [, , command, file] = process.argv;
  const { EPICCMS_URL, EPICCMS_SPACE, EPICCMS_TOKEN } = process.env;
  if (command !== 'check' || !EPICCMS_URL || !EPICCMS_SPACE || !EPICCMS_TOKEN) {
    throw new Error('Usage : epiccms check [blocs.json] avec EPICCMS_URL, EPICCMS_SPACE et EPICCMS_TOKEN');
  }
  const url = new URL(EPICCMS_URL);
  if (url.username || url.password || url.search || url.hash ||
      !(url.protocol === 'https:' || (url.protocol === 'http:' && ['localhost','127.0.0.1','[::1]'].includes(url.hostname)))) {
    throw new Error('Utilisez une origine HTTPS ou localhost.');
  }
  const base = `${url.origin}/api/v1/spaces/${encodeURIComponent(EPICCMS_SPACE)}`;
  async function get(path) {
    const response = await fetch(base + path, {
      redirect:'error', headers:{ Authorization:`Bearer ${EPICCMS_TOKEN}` },
    });
    if (!response.ok) throw new Error(`Erreur HTTP ${response.status} · vérifiez les droits de lecture`);
    return response.json();
  }
  const space = await get('');
  const blocks = file ? JSON.parse(await readFile(file, 'utf8')) : space.siteBlocks;
  if (blocks == null) throw new Error('Compatibilité inconnue : fournissez un fichier JSON ou synchronisez le site.');
  validateSiteBlocks(blocks);
  const supported = (key, version) => Object.hasOwn(blocks,key) && blocks[key].includes(version);
  const schemas = (await get('/components')).filter(c => c.kind === 'nested');
  const missing = schemas.filter(c => !supported(c.key,c.latestVersion));
  console.log(`${space.slug} : ${schemas.length - missing.length}/${schemas.length} blocs compatibles à leur dernière version`);
  for (const c of missing) console.log(`${c.key} v${c.latestVersion} : ${Object.hasOwn(blocks,c.key) ? 'version incompatible' : 'absent'}`);
  let affected = 0;
  for (const locale of space.locales) {
    const params = new URLSearchParams({ locale, limit:'200' });
    for (;;) {
      const page = await get(`/contents?${params}`);
      for (const row of page.data) {
        const errors = new Set();
        if (!row.blockVersions) throw new Error('Serveur incompatible : blockVersions absent.');
        for (const [key,versions] of Object.entries(row.blockVersions)) {
          for (const version of versions) if (!supported(key,version)) errors.add(`${key} v${version}`);
        }
        if (errors.size) {
          console.log(`${locale} ${row.path} : ${[...errors].join(', ')}`);
          affected++;
        }
      }
      if (!page.nextCursor) break;
      params.set('cursor',page.nextCursor);
    }
  }
  console.log(`Brouillons concernés : ${affected}`);
  if (affected || missing.length) process.exitCode = 1;
}

check().catch(error => {
  console.error(error instanceof SyntaxError ? 'JSON invalide' : error.message);
  process.exitCode = 2;
});
