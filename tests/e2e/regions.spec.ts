// Regions in a shop page (ADR-010): declarative shadow root, styles isolated both ways,
// product boxes projected into their slots, and live preview of a draft inside the
// shadow root. The CMS and the shop are simulated with routes: no server is needed.
import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { blocks, toHtml } from '../../examples/demo-site/render-core.js';

const dist = resolve(__dirname, '../../packages/preview-bridge/dist');
const CMS = 'https://cms.test';
const SHOP = 'https://shop.test';
const BOL = '0123456789abcdef0123456789abcdef';
const list = [
  { id: '0190aaaa-0000-7000-8000-000000000001', component: 'cards', fields: { heading: 'Nos ateliers', items: [
    { id: '0190aaaa-0000-7000-8000-000000000002', component: 'card', fields: { title: 'Tournage' } }] } },
  { id: '0190aaaa-0000-7000-8000-000000000003', component: 'products', fields: { heading: 'Nos bols', items: [
    { id: '0190aaaa-0000-7000-8000-000000000004', component: 'product_item', fields: { product: { provider: 'shopware', id: BOL, label: 'Bol' } } }] } },
];
const region = (items: unknown[]) => `<epic-region data-epic-boxes="/epiccms/boxes" data-epic-space="shop" data-epic-content="c1" data-epic-field="body" data-epic-path="/ateliers">`
  + `<template shadowrootmode="open"><link rel="stylesheet" href="${CMS}/sdk/epic-region.css"><div class="epic-root">${toHtml(blocks(items, {}))}</div></template>`
  + `<div slot="product-0190aaaa-0000-7000-8000-000000000004" class="epic-product-box card product-box">Bol en grès · 24 €</div></epic-region>`;

async function serve(page: Page) {
  await page.route(`${CMS}/sdk/**`, (route) => {
    const file = new URL(route.request().url()).pathname.replace('/sdk/', '');
    const type = file.endsWith('.css') ? 'text/css' : 'text/javascript';
    route.fulfill({ body: readFileSync(resolve(dist, file)), contentType: type, headers: { 'access-control-allow-origin': '*' } });
  });
  // a shop theme whose generic classes would collide with the kit's
  const shop = `<!doctype html><html><head><style>.card{border:7px solid rgb(255,0,0)} h2{color:rgb(0,128,0)} epic-region{--accent:rgb(1,2,3)}</style></head>`
    + `<body><div class="card" id="shop-card">Carte de la boutique</div>${region(list)}`
    + `<script type="module" src="${CMS}/sdk/epic-region.js"></script></body></html>`;
  await page.route(`${SHOP}/**`, (route) => route.fulfill({ body: shop, contentType: 'text/html; charset=utf-8' }));
}

test('Une région isole ses styles et reçoit les vignettes produits de la boutique', async ({ page }) => {
  await serve(page);
  await page.goto(`${SHOP}/ateliers`);
  const host = page.locator('epic-region');
  await expect(host.locator('.cards .card')).toHaveText('Tournage');
  const styles = await page.evaluate(() => {
    const root = document.querySelector('epic-region')!.shadowRoot!;
    const card = root.querySelector('.card') as HTMLElement;
    const h2 = root.querySelector('h2') as HTMLElement;
    const box = document.querySelector('.product-box') as HTMLElement;
    return {
      shadow: !!root,
      cardBorder: getComputedStyle(card).borderTopWidth,
      h2Color: getComputedStyle(h2).color,
      shopCardBorder: getComputedStyle(document.getElementById('shop-card')!).borderTopWidth,
      shopCardBackground: getComputedStyle(document.getElementById('shop-card')!).backgroundColor,
      accent: getComputedStyle(root.querySelector('.epic-root')!).getPropertyValue('--accent').trim(),
      slotted: box.assignedSlot?.name ?? null,
      boxVisible: box.getBoundingClientRect().height > 0,
      fallbackHidden: (root.querySelector('.product-link') as HTMLElement | null)?.getBoundingClientRect().height ?? 0,
    };
  });
  expect(styles.shadow).toBe(true);
  expect(styles.cardBorder).not.toBe('7px');
  expect(styles.h2Color).not.toBe('rgb(0, 128, 0)');
  expect(styles.shopCardBorder).toBe('7px');
  expect(styles.shopCardBackground).toBe('rgba(0, 0, 0, 0)');
  expect(styles.accent).toBe('rgb(1,2,3)');
  expect(styles.slotted).toBe('product-0190aaaa-0000-7000-8000-000000000004');
  expect(styles.boxVisible).toBe(true);
  expect(styles.fallbackHidden).toBe(0);
});

test('L’aperçu redessine la région du brouillon et sélectionne ses blocs', async ({ page }) => {
  await serve(page);
  const session = 'session-1';
  await page.route(`${SHOP}/epiccms/boxes`, (route) => {
    const items = route.request().postDataJSON();
    return route.fulfill({ json: Object.fromEntries(Object.entries(items).map(([key, item]: [string, any]) =>
      [key, `<div class="product-box">${item.collection || item.order || item.id}</div>`])) });
  });
  await page.route(`${CMS}/preview/v1/**`, (route) => route.fulfill({
    contentType: 'application/json', headers: { 'access-control-allow-origin': SHOP },
    body: JSON.stringify({ data: { id: 'c1', path: '/ateliers', content: { body: list }, references: { contents: {}, assets: {} } } }),
  }));
  await page.route(`${CMS}/editor`, (route) => route.fulfill({ contentType: 'text/html', body:
    `<!doctype html><iframe id="f" src="${SHOP}/ateliers?epic_preview=${session}" style="width:1200px;height:800px"></iframe><script>
      window.messages = [];
      const env = (type, payload) => ({ protocol: 'epiccms.preview', version: 1, sessionId: '${session}', type, requestId: String(Math.random()), payload });
      addEventListener('message', (e) => {
        window.messages.push(e.data);
        if (e.data.type === 'bridge_ready') document.getElementById('f').contentWindow.postMessage(env('editor_init',
          { token: 'preview-token', space: 'shop', contentId: 'c1', locale: 'fr-FR', revision: 3, apiBase: '${CMS}', document: {} }), '${SHOP}');
      });
      window.update = (doc) => document.getElementById('f').contentWindow.postMessage(env('content_updated', { document: doc, revision: 4, saved: false }), '${SHOP}');
    </script>` }));
  await page.goto(`${CMS}/editor`);
  await expect.poll(() => page.evaluate(() => (window as any).messages.some((m: any) => m.type === 'render_complete'))).toBe(true);
  const ready = await page.evaluate(() => (window as any).messages.find((m: any) => m.type === 'bridge_ready').payload);
  expect(ready.space).toBe('shop');
  expect(ready.siteBlocks.product_item).toEqual([1]);

  const cards = page.frameLocator('#f').locator('epic-region .product-box');
  await expect(cards).toHaveText(BOL);
  const edited = structuredClone(list);
  (edited[0].fields.items as any)[0].fields.title = 'Tournage du grès';
  await page.evaluate((doc) => (window as any).update({ fields: { body: [...doc, {
    id: 'category1', component: 'category_products', fields: { category: { id: '0123456789abcdef0123456789abcdef' }, order: 'newest' },
  }] } }), edited);
  await expect(cards).toHaveText([BOL, 'newest']);
  const frame = page.frameLocator('#f');
  await expect(frame.locator('epic-region .cards .card')).toHaveText('Tournage du grès');

  // a click inside the shadow root selects the block in the editor
  await frame.locator('epic-region .cards .card').click();
  await expect.poll(() => page.evaluate(() => (window as any).messages.find((m: any) => m.type === 'block_selected')?.payload.blockId))
    .toBe('0190aaaa-0000-7000-8000-000000000002');
  await page.evaluate(() => (window as any).update({ fields: { body: [
    { id: 'new', component: 'new_products', fields: {} },
    { id: 'sale', component: 'sale_products', fields: {} },
    { id: 'best', component: 'best_sellers', fields: {} },
    { id: 'presta', component: 'product_item', fields: { product: { provider: 'prestashop', id: '42' } } },
  ] } }));
  await expect(cards).toHaveText(['newest', 'sale', 'topseller', 'ps-42']);
});
