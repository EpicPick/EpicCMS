import { test, expect } from '@playwright/test';
import { login, shot, waitSaved } from './helpers';

test('Circuit par espace : configuration, validation, publication et nouvelle révision', async ({page}) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const slug = `validation-${Date.now()}`;
  const post = async (path: string, data: object) => {
    const response = await page.request.post(`/api/v1/spaces${path}`, {
      headers: { 'x-csrf-token': csrfToken }, data
    });
    expect(response.ok(), await response.text()).toBeTruthy();
    return response.json();
  };
  await post('', { organization: 'demo', name: 'Validation', slug, locales: ['fr-FR'] });
  await post(`/${slug}/components`, { schema: {
    key: 'page', name: 'Page', version: 1, kind: 'root',
    fields: [{ key: 'title', label: 'Titre', type: 'text' }]
  } });
  const content = await post(`/${slug}/contents`, { type: 'page', name: 'Présentation', path: '/presentation' });
  await page.goto(`/s/${slug}/settings`);
  await page.getByRole('tab', {name:'Validation'}).click();
  await page.getByLabel('Activer le circuit de validation').check();
  await page.getByRole('button', {name:'Ajouter une étape'}).click();
  await page.getByLabel('Nom de l’étape 3').fill('Validation client');
  await page.locator('.workflow-step').nth(2).getByLabel('Éditeur').uncheck();
  await shot(page,'14-circuit-validation');
  await page.getByRole('button', {name:'Enregistrer le circuit'}).click();
  await expect(page.getByText('Circuit de validation enregistré')).toBeVisible();
  await page.goto(`/s/${slug}/edit/${content.id}?locale=fr-FR`);
  const current = page.getByTestId('workflow-step');
  const publish = page.getByTestId('publish');
  await expect(current).toHaveText('Brouillon');
  await expect(publish).toBeDisabled();
  for (const step of ['Relecture','Validation client','Prêt à publier']) {
    await page.getByRole('button',{name:`Passer à : ${step}`}).click();
    await expect(current).toHaveText(step);
  }
  await publish.click();
  await expect(page.getByRole('button',{name:'Dépublier'})).toBeVisible();
  await page.getByRole('tab',{name:'Formulaire'}).click();
  await page.locator('[data-field=title] input').fill('Nouvelle version');
  await waitSaved(page);
  await expect(current).toHaveText('Brouillon');
  await expect(publish).toBeDisabled();
});
