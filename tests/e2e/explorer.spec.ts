import { test, expect } from '@playwright/test';
import { creds, login } from './helpers';

test('Explorateur d’API : lire, confirmer une écriture et appeler la Delivery API', async ({ page }) => {
  await login(page);
  await page.goto('/s/atelier/api');
  const ops = page.getByTestId('api-op');
  await expect(ops.first()).toBeVisible();
  expect(await ops.count()).toBeGreaterThan(80);

  // Read: list the contents of the space, with a query parameter.
  await page.getByLabel('Rechercher une opération').fill('/spaces/{space}/contents');
  await page.locator('[data-op="GET /api/v1/spaces/{space}/contents"]').click();
  const detail = page.getByTestId('api-detail');
  await expect(detail.locator('[data-param=space]')).toHaveValue('atelier');
  await page.getByTestId('api-query').fill('locale=fr-FR&limit=2');
  await expect(page.getByTestId('api-url')).toHaveText('/api/v1/spaces/atelier/contents?locale=fr-FR&limit=2');
  await expect(page.getByTestId('api-curl')).toContainText('$EPICCMS_TOKEN');
  await page.getByTestId('api-send').click();
  await expect(page.getByTestId('api-status')).toHaveText('HTTP 200');
  await expect(page.getByTestId('api-response-body')).toContainText('"nextCursor"');

  // Write: disabled until confirmed; an invalid body is reported by the API (Problem Details).
  await page.getByLabel('Rechercher une opération').fill('folders');
  await page.locator('[data-op="POST /api/v1/spaces/{space}/folders"]').click();
  await expect(page.getByTestId('api-send')).toBeDisabled();
  await page.getByTestId('api-body').fill('{"name": ');
  await expect(detail).toContainText('JSON invalide');
  await page.getByTestId('api-body').fill('{"name": ""}');
  await page.getByTestId('api-confirm').check();
  await page.getByTestId('api-send').click();
  await expect(page.getByTestId('api-status')).toHaveText(/HTTP 4\d\d/);
  await expect(page.getByTestId('api-response-body')).toContainText('validation failed');
  await expect(page.getByTestId('api-confirm')).not.toBeChecked();

  // Delivery API with a token typed for this request only.
  await page.getByLabel('API', { exact: true }).selectOption('Delivery API');
  await page.getByLabel('Rechercher une opération').fill('content');
  await page.locator('[data-op="GET /delivery/v1/{space}/content"]').click();
  await page.getByTestId('api-query').fill('slug=/&locale=fr-FR');
  await page.getByTestId('api-send').click();
  await expect(page.getByTestId('api-status')).toHaveText('HTTP 401');
  await page.getByTestId('api-token').fill(creds.tokens.atelierDelivery);
  await page.getByTestId('api-send').click();
  await expect(page.getByTestId('api-status')).toHaveText('HTTP 200');
  await expect(page.getByTestId('api-response-body')).toContainText('Des solutions sur mesure');
  await expect(page.getByTestId('api-curl')).not.toContainText(creds.tokens.atelierDelivery);

  // Preview and MCP are documented, not called.
  await page.getByLabel('API', { exact: true }).selectOption('Preview API');
  await page.getByLabel('Rechercher une opération').fill('');
  await ops.first().click();
  await expect(page.getByTestId('api-send')).toBeDisabled();
  await page.screenshot({ path: 'test-results/explorer.png', fullPage: false });
});
