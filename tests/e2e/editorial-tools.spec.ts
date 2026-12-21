import { expect, test } from '@playwright/test';
import { login, waitSaved } from './helpers';

test('Un rôle sur mesure peut être créé, modifié et retiré', async ({ page }) => {
  await login(page);
  await page.goto('/s/atelier/settings');
  await page.getByText('Membres', { exact: true }).click();
  await page.getByRole('button', { name: 'Nouveau rôle' }).click();
  const name = `Presse ${Date.now()}`;
  await page.getByLabel('Nom du rôle').fill(name);
  await page.getByLabel('Modifier les brouillons').check();
  await page.getByRole('button', { name: 'Enregistrer le rôle' }).click();
  const row = page.locator('div.toolbar').filter({ has: page.getByText(name, { exact: true }) });
  await row.getByRole('button', { name: 'Modifier' }).click();
  await expect(page.getByLabel('Modifier les brouillons')).toBeChecked();
  await page.getByLabel('Valider et publier').check();
  await page.getByRole('button', { name: 'Enregistrer le rôle' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.reload();
  await page.getByText('Membres', { exact: true }).click();
  await row.getByRole('button', { name: 'Modifier' }).click();
  await expect(page.getByLabel('Valider et publier')).toBeChecked();
  await page.getByRole('button', { name: 'Fermer', exact: true }).click();
  await row.getByRole('button', { name: 'Supprimer' }).click();
  await expect(row).toHaveCount(0);
});

test('Ctrl K retrouve un texte et ouvre le bloc pour le régler par écran', async ({ page }) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const base = '/api/v1/spaces/atelier/contents';
  const headers = { 'x-csrf-token': csrfToken };
  const key = Date.now().toString(36);
  const title = `Atelier ${key}`;
  const { id } = await (await page.request.post(base, { headers, data: {
    name: `Écrans ${key}`, type: 'page', path: `/ecrans-${key}`,
  } })).json();
  const result = await page.request.post(`${base}/${id}/revisions`, { headers, data: {
    expectedVersion: 1, operations: [{ op: 'add_block', field: 'body', block: {
      component: 'hero', fields: { title },
    } }],
  } });
  expect(result.ok()).toBeTruthy();
  await page.goto('/s/atelier/contents');
  await expect(page.getByRole('button', { name: 'Recherche globale' })).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.getByLabel('Rechercher dans cet espace').fill(title);
  await page.getByRole('dialog').getByRole('link', { name: new RegExp(key) }).click();
  await expect(page.locator('[data-field=title] input')).toHaveValue(title);
  const style = page.getByTestId('style-section');
  const screens = style.getByRole('group', { name: 'Style par écran' });
  const frame = page.getByTestId('stage').frameLocator('iframe');
  const hero = frame.locator('.hero');
  await expect(hero).toBeVisible();
  await style.locator('[data-style=spaceTop] [data-value=large]').click();
  await screens.getByText('Mobile').click();
  await style.locator('[data-style=spaceTop] [data-value=none]').click();
  await style.locator('[data-style=textSize] [data-value=small]').click();
  await expect(hero).toHaveCSS('padding-top', '0px');
  await expect(hero.locator('h1')).toHaveCSS('font-size', '24px');
  await screens.getByText('Tablette').click();
  await expect(hero).toHaveCSS('padding-top', '72px');
  await style.locator('[data-style=visibility] [data-value=hidden]').click();
  await expect(hero).toBeHidden();
  await screens.getByText('Bureau').click();
  await expect(hero).toBeVisible();
  await waitSaved(page);
  const saved = await (await page.request.get(`${base}/${id}`)).json();
  expect(saved.document.fields.body[0].style).toEqual({
    spaceTop: 'large', mobile: { spaceTop: 'none', textSize: 'small' }, tablet: { visibility: 'hidden' },
  });
  await page.request.patch(`${base}/${id}`, { headers, data: { archived: true } });
});
