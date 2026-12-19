// Renders the static mockups in docs/design/mockups to PNG (light + dark).
import { chromium } from '@playwright/test';
import { readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const dir = resolve('docs/design/mockups');
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
for (const file of readdirSync(dir).filter((f) => f.endsWith('.html'))) {
  for (const theme of ['light', 'dark']) {
    const url = pathToFileURL(resolve(dir, file)).href + `?theme=${theme}`;
    await page.goto(url);
    await page.waitForTimeout(400); // let theme transitions settle
    const out = resolve(dir, 'png', file.replace('.html', `-${theme}.png`));
    await page.screenshot({ path: out });
    console.log('wrote', out);
  }
}
await browser.close();
