import { test, expect } from '@playwright/test';
import { login, waitSaved, shot, creds } from './helpers';

test('second client (Node SSR) : fallback rechargement contrôlé', async ({ page }) => {
  await login(page);
  await page.goto(`/s/studio/edit/${creds.contents.studioHome}?locale=en-GB`);
  await expect(page.getByTestId('bridge-status')).toContainText('rechargement', { timeout: 20_000 });
  const frame = page.frameLocator('[data-testid=preview-frame]');
  await expect(frame.locator('.hero h1')).toHaveText('Studio Nord');
  await page.locator('[data-testid=block-item]', { hasText: 'Hero' }).click();
  await page.locator('[data-field=title] input').fill('Studio Nord — SSR');
  await waitSaved(page);
  await expect(frame.locator('.hero h1')).toHaveText('Studio Nord — SSR', { timeout: 10_000 });
  await shot(page, '07-second-client-ssr');
  await page.locator('[data-field=title] input').fill('Studio Nord');
  await waitSaved(page);
});
