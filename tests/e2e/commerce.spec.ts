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

test('Shopware : garder le canal choisi en passant à la traduction allemande', async ({ page }) => {
  const content = process.env.EPICCMS_TEST_SHOP_CONTENT;
  const channel = process.env.EPICCMS_TEST_SHOP_CHANNEL;
  test.skip(!content || !channel, 'Nécessite deux canaux et une page traduite en de-DE');
  await login(page);
  const slug = process.env.EPICCMS_TEST_SHOP_SPACE || 'atelier';
  await page.goto(`/s/${slug}/edit/${content}?locale=en-GB`);
  const select = page.getByLabel('Canal de vente', { exact: true });
  const frame = page.getByTestId('stage').locator('iframe');
  const ready = page.getByTestId('bridge-status');
  await expect(ready).toContainText('incrémental');
  await expect(select).not.toHaveValue(channel!);
  await select.selectOption(channel!);
  await expect.poll(async () => new URL((await frame.getAttribute('src'))!).origin).toBe(channel);
  await expect(ready).toContainText('incrémental');
  const previous = new URL((await frame.getAttribute('src'))!).searchParams.get('epic_preview');
  await page.getByRole('button', { name: 'de-DE', exact: true }).click();
  await expect(frame).toHaveAttribute('src', /locale=de-DE/);
  await expect(ready).toContainText('incrémental');
  await expect(select).toHaveValue(channel!);
  const url = new URL((await frame.getAttribute('src'))!);
  expect(url.origin).toBe(channel);
  expect(url.searchParams.get('epic_preview')).not.toBe(previous);
  await expect(page.frameLocator('iframe').locator('html')).toHaveAttribute('lang', 'de-DE');
});
