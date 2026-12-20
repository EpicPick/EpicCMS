// Read-only smoke test against a configured PrestaShop 9 demo with active products:
//   PRESTA_URL=… EPIC_CATALOG_KEY=… node tests/smoke.mjs
import assert from 'node:assert/strict';

const { PRESTA_URL, EPIC_CATALOG_KEY } = process.env;
assert(PRESTA_URL && EPIC_CATALOG_KEY, 'Set PRESTA_URL and EPIC_CATALOG_KEY');
const post = (controller, body, auth = false) => fetch(
  `${PRESTA_URL}/index.php?fc=module&module=epiccms&controller=${controller}`, {
    method: 'POST', redirect: 'error',
    headers: { 'Content-Type': 'application/json', ...(auth ? { 'X-Epic-Catalog-Key': EPIC_CATALOG_KEY } : {}) },
    body: JSON.stringify(body),
  });
assert.equal((await post('catalog', { kind: 'products' })).status, 403);
const search = async kind => {
  const response = await post('catalog', { kind, limit: 3 }, true);
  assert.equal(response.status, 200);
  const rows = await response.json();
  assert(rows.length && rows.length <= 3);
  assert(rows.every(row => row.provider === 'prestashop' && /^[1-9]\d*$/.test(row.id)));
  return rows[0].id;
};
const id = await search('products');
await search('categories');
const cards = await (await post('boxes', {
  'product-one': { id: `ps-${id}` }, 'product-invalid': { id },
  'category-new': { collection: 'newest', limit: 2 },
})).json();
assert.match(cards['product-one'], /product-miniature/);
assert(!('product-invalid' in cards));
assert.equal((await post('boxes', [1, 2, 3, 4, 5])).status, 400);
const home = await (await fetch(PRESTA_URL)).text();
assert.match(home, /<epic-region [\s\S]*?slot="(?:product|category)-/);
assert(!home.includes(EPIC_CATALOG_KEY));
console.log('PrestaShop: catalogue, cards, limits and home region OK');
