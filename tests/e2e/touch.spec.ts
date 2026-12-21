import { expect, test } from '@playwright/test';
import { login, waitSaved } from './helpers';

// Touch only (iPhone and iPad profiles, WebKit): no mouse, no keyboard shortcut.
test('Tactile : parcourir, modifier un titre, ajouter et cadrer sans souris', async ({ page }) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const headers = { 'x-csrf-token': csrfToken }, space = '/api/v1/spaces/atelier', key = Date.now().toString(36);
  const assets = (await (await page.request.get(`${space}/assets`)).json()).data;
  const { id } = await (await page.request.post(`${space}/contents`, { headers, data: { name: `Tactile ${key}`, type: 'page', path: `/tactile-${key}` } })).json();
  const saved = await (await page.request.post(`${space}/contents/${id}/revisions`, { headers, data: {
    expectedVersion: 1, operations: [{ op: 'add_block', field: 'body', block: { component: 'hero', fields: { title: 'Avant', image: { assetId: assets[0].id } } } }],
  } })).json();
  const overflow = () => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);

  for (const path of ['', '/contents', '/media', '/components', '/settings']) {
    await page.goto(`/s/atelier${path}`);
    await page.waitForLoadState('networkidle');
    expect(await overflow(), `débordement horizontal ${path || '/'}`).toBeLessThanOrEqual(1);
  }

  await page.goto(`/s/atelier/edit/${id}?block=${saved.createdBlocks[0]}`);
  await expect(page.getByTestId('publish')).toBeInViewport({ ratio: 1 });
  const title = page.locator('[data-field=title]').getByRole('textbox');
  await title.scrollIntoViewIfNeeded();
  await title.tap();
  await title.fill('Après');
  await waitSaved(page);
  await page.locator('[data-field=image]').getByTestId('frame-asset').tap();
  const picker = page.getByTestId('focus-picker');
  await expect(picker.locator('img')).toBeVisible();
  const box = (await picker.boundingBox())!;
  await page.touchscreen.tap(box.x + box.width * 0.25, box.y + box.height * 0.5);
  await page.getByTestId('framing-save').tap();
  await waitSaved(page);
  const fields = (await (await page.request.get(`${space}/contents/${id}`)).json()).document.fields.body[0].fields;
  expect(fields.title).toBe('Après');
  expect(fields.image.focus.x).toBeCloseTo(0.25, 1);
  // the floating button never hides the last action of a page
  await page.goto(`/s/atelier/media?asset=${assets[0].id}`);
  await page.getByTestId('asset-detail').getByRole('button', { name: 'Enregistrer' }).tap();
  await expect(page.locator('.toast').last()).toBeVisible();
  await page.request.patch(`${space}/contents/${id}`, { headers, data: { archived: true } });
});
