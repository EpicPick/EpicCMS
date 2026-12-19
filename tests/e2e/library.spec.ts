import { test, expect } from '@playwright/test';
import { login, shot, waitSaved } from './helpers';

test('Bibliothèque : kit installé, dossiers, rangement et sélecteur de blocs', async ({page}) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const headers = { 'x-csrf-token': csrfToken };
  // Idempotent: installs whatever the demo space is missing.
  const installed = await page.request.post('/api/v1/spaces/atelier/kits/starter/install', { headers, data: {} });
  expect(installed.ok(), await installed.text()).toBeTruthy();

  // Components page: folders and search.
  await page.goto('/s/atelier/components');
  for (const folder of ['En-têtes', 'Contenu', 'Grilles', 'Conversion', 'Médias', 'Structure', 'Navigation']) {
    await expect(page.locator(`details.comp-folder[data-folder="${folder}"]`)).toBeVisible();
  }
  await page.getByLabel('Filtrer les composants').fill('tarif');
  await expect(page.locator('[data-component=pricing]')).toBeVisible();
  await expect(page.locator('[data-component=hero]')).toBeHidden();
  await page.locator('[data-component=pricing]').click();
  await shot(page, '18-bibliotheque-composants');

  // Filing a component in another folder (no new version), then back.
  const organize = page.getByTestId('organize');
  await organize.getByLabel('Dossier').fill('Mes blocs');
  await organize.getByTestId('save-organization').click();
  await expect(page.getByText('Rangé dans « Mes blocs »')).toBeVisible();
  await page.getByLabel('Filtrer les composants').fill('');
  await expect(page.locator('details.comp-folder[data-folder="Mes blocs"]')).toBeVisible();
  await organize.getByLabel('Dossier').fill('Conversion');
  await organize.getByTestId('save-organization').click();
  await expect(page.getByText('Rangé dans « Conversion »')).toBeVisible();

  // Block picker in the editor: folders, search, preview, insertion.
  const created = await page.request.post('/api/v1/spaces/atelier/contents', { headers, data: { type: 'page', name: `Bibliothèque ${Date.now()}` } });
  expect(created.ok(), await created.text()).toBeTruthy();
  const { id } = await created.json();
  await page.goto(`/s/atelier/edit/${id}?locale=fr-FR`);
  await page.getByTestId('add-block').click();
  const picker = page.getByTestId('block-picker');
  await expect(picker.locator('[data-folder="Conversion"]')).toBeVisible();
  await picker.locator('[data-folder="Grilles"]').click();
  await expect(picker.locator('[data-component=team]')).toBeVisible();
  await expect(picker.locator('[data-component=pricing]')).toBeHidden();
  await picker.getByRole('button', { name: 'Tous' }).click();
  await picker.getByLabel('Rechercher un bloc').fill('equipe');
  await picker.locator('[data-component=team]').hover();
  await expect(picker.locator('.bp-preview epic-component-preview')).toHaveAttribute('data-key', 'team');
  await shot(page, '19-selecteur-de-blocs');
  await picker.locator('[data-component=team]').click();
  await expect(picker).toHaveCount(0);
  await expect(page.locator('[data-testid=block-item] .b-name').first()).toHaveText('Équipe');
  await waitSaved(page);
  const doc = await (await page.request.get(`/api/v1/spaces/atelier/contents/${id}`)).json();
  expect(doc.document.fields.body[0].component).toBe('team');
});
