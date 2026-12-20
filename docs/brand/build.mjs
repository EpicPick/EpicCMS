// Builds the EpicCMS logo files (SVG, PNG) and copies them where the code uses them:
//   node docs/brand/build.mjs
// The mark: an E of 3×5 blocks; the missing block (yellow) is being placed.
import { mkdirSync, writeFileSync, copyFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from '@playwright/test';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
export const COLORS = { night: '#0B1F3A', block: '#3B82F6', slot: '#24426B', move: '#FACC15' };
const E = ['111', '100', '110', '100', '111'];

/** The square mark on a 120 grid. `slots`: outline of empty cells (off for small sizes). */
export function mark({ bg = COLORS.night, block = COLORS.block, slot = COLORS.slot, move = COLORS.move,
  slots = true, outlineMove = false, border = null, radius = 26 } = {}) {
  const parts = [`<rect width="120" height="120" rx="${radius}" fill="${bg}"${border ? ` stroke="${border}" stroke-width="1"` : ''}/>`];
  E.forEach((row, i) => [...row].forEach((cell, j) => {
    const x = 31 + j * 21, y = 10 + i * 21;
    if (cell === '1') parts.push(`<rect x="${x}" y="${y}" width="16" height="16" rx="4" fill="${block}"/>`);
    else if (slots) parts.push(`<rect x="${x + 0.75}" y="${y + 0.75}" width="14.5" height="14.5" rx="4" fill="none" stroke="${slot}" stroke-width="1.5"${i === 2 && j === 2 ? ' stroke-dasharray="3 3"' : ''}/>`);
  }));
  parts.push(outlineMove
    ? `<rect x="93" y="45" width="14" height="14" rx="4" fill="none" stroke="${move}" stroke-width="2" transform="rotate(12 100 52)"/>`
    : `<rect x="92" y="44" width="16" height="16" rx="4" fill="${move}" transform="rotate(12 100 52)"/>`);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" role="img" aria-label="EpicCMS">${parts.join('')}</svg>\n`;
}

const variants = {
  'epiccms-mark.svg': mark(),
  'epiccms-mark-light.svg': mark({ bg: '#FFFFFF', block: COLORS.night, slot: '#D5DEEA', border: '#D5DEEA' }),
  'epiccms-mark-black.svg': mark({ bg: '#FFFFFF', block: '#111111', slot: '#CCCCCC', move: '#111111', outlineMove: true, border: '#DDDDDD' }),
  'epiccms-mark-white.svg': mark({ bg: '#111111', block: '#FFFFFF', slot: '#444444', move: '#FFFFFF', outlineMove: true }),
  'epiccms-favicon.svg': mark({ slots: false, radius: 22 }),
};
for (const [name, svg] of Object.entries(variants)) writeFileSync(resolve(here, name), svg);

// PNG renders: [source, size, output paths relative to the repository]
const renders = [
  ['epiccms-favicon.svg', 32, ['docs/brand/png/epiccms-favicon-32.png']],
  ['epiccms-favicon.svg', 16, ['docs/brand/png/epiccms-favicon-16.png']],
  ['epiccms-mark.svg', 180, ['docs/brand/png/epiccms-mark-180.png', 'crates/admin/assets/apple-touch-icon.png']],
  ['epiccms-mark.svg', 512, ['docs/brand/png/epiccms-mark-512.png']],
  ['epiccms-mark.svg', 256, ['docs/brand/png/epiccms-mark-256.png']],
  ['epiccms-mark.svg', 128, ['integrations/shopware/EpicCms/src/Resources/config/plugin.png',
    'integrations/prestashop/epiccms/logo.png']],
];
mkdirSync(resolve(here, 'png'), { recursive: true });
mkdirSync(resolve(root, 'crates/admin/assets'), { recursive: true });
copyFileSync(resolve(here, 'epiccms-favicon.svg'), resolve(root, 'crates/admin/assets/favicon.svg'));
const browser = await chromium.launch();
const page = await browser.newPage();
for (const [source, size, outputs] of renders) {
  await page.setViewportSize({ width: size, height: size });
  await page.setContent(`<style>html,body{margin:0;background:transparent}svg{display:block;width:${size}px;height:${size}px}</style>${variants[source]}`);
  const png = await page.screenshot({ omitBackground: true });
  for (const out of outputs) writeFileSync(resolve(root, out), png);
  console.log(`${source} ${size}px → ${outputs.join(', ')} (${png.length} bytes)`);
}
await browser.close();
