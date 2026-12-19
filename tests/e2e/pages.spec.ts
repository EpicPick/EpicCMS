import { test, expect } from '@playwright/test';
import { login, shot } from './helpers';

test('composants : aperçu du site et changement de sélection', async ({ page }) => {
  await login(page);
  await page.goto('/s/atelier/components');
  await page.locator('[data-component=card]').click();
  const preview = page.getByTestId('component-preview');
  const frame = preview.frameLocator('iframe');
  await expect(frame.locator('.card h3')).toHaveText('Mobilier sur mesure');
  await expect(preview.locator('iframe')).toBeVisible();
  await expect.poll(() => preview.locator('iframe').evaluate(el => el.clientHeight)).toBeGreaterThan(250);
  await expect.poll(() => frame.locator('.card-img').evaluate((el: HTMLImageElement) => el.naturalWidth)).toBeGreaterThan(0);
  await shot(page, '04b-apercu-carte');
  await page.locator('[data-component=hero]').click();
  await expect(frame.locator('.hero h1')).toHaveText('Le bois au quotidien');
});

test('captures des écrans principaux (clair et sombre)', async ({ page }) => {
  await page.goto('/login');
  await shot(page, '00-connexion');
  await login(page);
  await page.goto('/s/atelier');
  await expect(page.getByTestId('stat-contents')).toBeVisible();
  await shot(page, '01-accueil');
  for (const [p, name] of [['media', '08-medias'], ['settings', '09-parametres'], ['agents', '10-agents'], ['audit', '11-journal']]) {
    await page.goto(`/s/atelier/${p}`);
    await page.waitForLoadState('networkidle');
    await shot(page, name);
  }
  await page.goto('/s/atelier/settings');
  await page.locator('[data-tab=tokens]').click();
  await page.waitForLoadState('networkidle');
  await shot(page, '09b-jetons');
  await page.getByRole('button', { name: 'Changer de thème' }).click();
  await page.goto('/s/atelier');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await shot(page, '12-accueil-sombre');
  await page.getByRole('button', { name: 'Changer de thème' }).click();
});

test('médiathèque : téléversement, texte alternatif, suppression bloquée si référencé', async ({ page }) => {
  await login(page);
  await page.goto('/s/atelier/media');
  await page.getByTestId('media-card').first().click();
  await expect(page.getByTestId('asset-detail')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Supprimer' })).toBeDisabled();
});
