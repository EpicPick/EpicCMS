import { expect, test } from '@playwright/test';
import { login, waitSaved } from './helpers';

test('Cadrer une image dans la page, puis régler le point d’intérêt du média', async ({ page }) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const space = '/api/v1/spaces/atelier';
  const headers = { 'x-csrf-token': csrfToken };
  const upload = await (await page.request.post(`${space}/assets/uploads`, { headers, data: { filename: 'cadrage.png', mime: 'image/png' } })).json();
  const asset = upload.asset.id;
  const { readFileSync } = await import('node:fs');
  const { resolve } = await import('node:path');
  const sent = await page.request.put(`${space}/assets/${asset}/content`, {
    headers: { ...headers, 'x-upload-token': upload.uploadToken, 'content-type': 'application/octet-stream' },
    data: readFileSync(resolve(__dirname, '../fixtures/sample-photo.png')),
  });
  expect(sent.ok()).toBeTruthy();
  expect((await page.request.post(`${space}/assets/${asset}/complete`, { headers, data: {} })).ok()).toBeTruthy();

  const key = Date.now().toString(36);
  const { id } = await (await page.request.post(`${space}/contents`, { headers, data: { name: `Cadrage ${key}`, type: 'page', path: `/cadrage-${key}` } })).json();
  const saved = await page.request.post(`${space}/contents/${id}/revisions`, { headers, data: {
    expectedVersion: 1, operations: [{ op: 'add_block', field: 'body', block: { component: 'hero', fields: { title: 'Cadrage', image: { assetId: asset } } } }],
  } });
  expect(saved.ok()).toBeTruthy();
  const block = (await saved.json()).createdBlocks[0];

  await page.goto(`/s/atelier/edit/${id}?block=${block}`);
  const image = page.getByTestId('stage').frameLocator('iframe').locator('.hero-img');
  await expect(image).toBeVisible();
  await page.locator('[data-field=image]').getByTestId('frame-asset').click();
  const dialog = page.getByRole('dialog', { name: 'Cadrer l’image' });
  await dialog.getByRole('button', { name: '1:1' }).click();
  const picker = dialog.getByTestId('focus-picker');
  await expect(picker.locator('img')).toBeVisible();
  const box = (await picker.boundingBox())!;
  await page.mouse.click(box.x + box.width * 0.2, box.y + box.height * 0.3);
  await dialog.getByTestId('framing-save').click();
  await expect(image).toHaveCSS('object-position', '20% 30%');
  const shape = await image.evaluate((n) => { const r = n.getBoundingClientRect(); return r.width / r.height; });
  expect(shape).toBeCloseTo(1, 1);
  await waitSaved(page);
  const value = (await (await page.request.get(`${space}/contents/${id}`)).json()).document.fields.body[0].fields.image;
  expect(value.ratio).toBe('1:1');
  expect(value.focus.x).toBeCloseTo(0.2, 1);
  expect(value.focus.y).toBeCloseTo(0.3, 1);

  // the media's own point, set with the keyboard
  await page.goto(`/s/atelier/media?asset=${asset}`);
  const detail = page.getByTestId('focus-picker');
  await detail.getByRole('button').focus();
  await page.keyboard.press('Shift+ArrowLeft');
  await page.keyboard.press('ArrowUp');
  await page.getByTestId('asset-detail').getByRole('button', { name: 'Enregistrer' }).click();
  await expect.poll(async () => (await (await page.request.get(`${space}/assets/${asset}`)).json()).focus).toEqual({ x: 0.4, y: 0.48 });

  await page.request.patch(`${space}/contents/${id}`, { headers, data: { archived: true } });
  expect((await page.request.delete(`${space}/assets/${asset}`, { headers })).ok()).toBeTruthy();
});
