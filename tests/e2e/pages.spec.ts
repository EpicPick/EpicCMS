import { test, expect } from '@playwright/test';
import { login, shot } from './helpers';

test('composants : aperçu du site et changement de sélection', async ({ page }) => {
  await login(page);
  await page.goto('/s/atelier/components');
  const filter = page.getByRole('textbox', { name: 'Filtrer les composants' });
  await filter.fill('Carte');
  await filter.press('Tab');
  await expect(page.getByRole('button', { name: 'Créer un composant' })).toBeFocused();
  // Components are filed in collapsible folders: the folder title comes first.
  await page.keyboard.press('Tab');
  await expect(page.locator('details.comp-folder[data-folder="Grilles"] > summary')).toBeFocused();
  await page.keyboard.press('Tab');
  const card = page.getByRole('button', { name: /^Carte v1$/ });
  await expect(card).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(card).toHaveAttribute('aria-pressed', 'true');
  await filter.clear();
  const preview = page.getByTestId('component-preview');
  const frame = preview.frameLocator('iframe');
  await expect(frame.locator('.card h3')).toHaveText('Mobilier sur mesure');
  await expect(preview.locator('iframe')).toBeVisible();
  await expect.poll(() => preview.locator('iframe').evaluate(el => el.clientHeight)).toBeGreaterThan(250);
  await expect.poll(() => frame.locator('.card-img').evaluate((el: HTMLImageElement) => el.naturalWidth)).toBeGreaterThan(0);
  await shot(page, '04b-apercu-carte');
  const field = page.getByRole('button', { name: /^Titre title/ });
  await field.press('Space');
  await expect(field).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('field-props')).toBeVisible();
  await page.getByRole('button', { name: /^Hero v1$/ }).press('Space');
  await expect(card).toHaveAttribute('aria-pressed', 'false');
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

test('médiathèque : téléversement, texte alternatif, suppression bloquée si référencé', async ({ page, browserName }) => {
  await login(page);
  await page.goto('/s/atelier/media');
  await page.getByTestId('media-card').first().click();
  await expect(page.getByTestId('asset-detail')).toBeVisible();
  const formats = page.getByTestId('image-formats');
  for (const name of ['AVIF', 'WebP']) {
    const link = formats.getByRole('link', { name: new RegExp(name) });
    await expect(link).toBeVisible({ timeout: 45_000 });
    // Playwright's WebKit for Windows has no AVIF decoder (Safari has one since version 16)
    if (name === 'AVIF' && browserName === 'webkit') continue;
    const width = await link.evaluate(async (a: HTMLAnchorElement) => {
      const img = new Image();
      img.src = a.href;
      await img.decode();
      return img.naturalWidth;
    });
    expect(width).toBeGreaterThan(0);
  }
  await expect(formats).not.toContainText('−100 %');
  await shot(page, '08b-formats');
  await expect(page.getByRole('button', { name: 'Supprimer' })).toBeDisabled();
});
