import { test, expect } from '@playwright/test';
import { login } from './helpers';

test('Boutique : clé masquée, changement de plateforme et déconnexion annulable', async ({ page }) => {
  await login(page);
  const slug = process.env.EPICCMS_TEST_SHOP_SPACE || 'atelier';
  await page.route(`**/api/v1/spaces/${slug}/commerce`, route => {
    expect(route.request().method()).toBe('GET');
    return route.fulfill({ json: {
      provider: 'shopware', storeUrl: 'https://shop.example', hasAccessKey: true, allowPrivateNetwork: false,
    } });
  });
  await page.goto(`/s/${slug}/settings`);
  await page.getByRole('tab', { name: 'Boutique' }).click();
  const card = page.getByTestId('commerce-settings');
  await expect(card.getByLabel('URL de la boutique')).toHaveValue('https://shop.example');
  const key = card.locator('#shop-key');
  await expect(key).toHaveAttribute('type', 'password');
  await expect(key).toHaveValue('');
  await expect(key).not.toHaveAttribute('required', '');
  await card.getByLabel('Plateforme').selectOption('prestashop');
  await expect(card.getByLabel('Clé du module EpicCMS')).toHaveJSProperty('required', true);
  await card.getByRole('button', { name: 'Déconnecter' }).click();
  await page.getByRole('button', { name: 'Annuler' }).click();
  await expect(card.getByText('Configurée', { exact: true })).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await card.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
});
