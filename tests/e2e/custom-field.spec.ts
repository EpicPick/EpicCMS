import { expect, test } from '@playwright/test';
import { login, waitSaved } from './helpers';

test('Champ personnalisé : le créer, le remplir depuis une page du site, annuler', async ({ page }) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const space = '/api/v1/spaces/atelier';
  const headers = { 'x-csrf-token': csrfToken };
  const key = `avis_${Date.now().toString(36)}`;
  const created = await page.request.post(`${space}/components`, { headers, data: { schema: {
    key, name: `Avis ${key}`, kind: 'root', fields: [
      { key: 'title', label: 'Titre', type: 'text' },
      { key: 'rating', label: 'Note', type: 'custom', url: '/epic-fields/stars.html', settings: { max: 4 } },
      { key: 'elsewhere', label: 'Ailleurs', type: 'custom', url: 'https://non-autorise.test/champ.html' },
    ] } } });
  expect(created.ok(), await created.text()).toBeTruthy();
  const { id } = await (await page.request.post(`${space}/contents`, { headers, data: { name: key, type: key, path: `/${key.replace('_', '-')}` } })).json();
  await page.goto(`/s/atelier/edit/${id}`);
  const stars = page.locator('[data-field=rating]').frameLocator('iframe').getByRole('button');
  await expect(stars).toHaveCount(4);
  await stars.nth(2).click();
  await waitSaved(page);
  const rating = async () => (await (await page.request.get(`${space}/contents/${id}`)).json()).document.fields.rating;
  await expect.poll(rating).toEqual({ stars: 3 });

  // undoing in the editor reaches the page
  await page.getByRole('button', { name: 'Annuler', exact: true }).first().click();
  await expect(page.locator('[data-field=rating]').frameLocator('iframe').locator('button[data-on]')).toHaveCount(0);

  // an origin the space does not allow is never loaded
  await expect(page.locator('[data-field=elsewhere]')).toContainText('n’est pas une origine d’aperçu autorisée');
  await expect(page.locator('[data-field=elsewhere] iframe')).toHaveCount(0);
  await page.request.patch(`${space}/contents/${id}`, { headers, data: { archived: true } });
});
