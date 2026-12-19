import { test, expect } from '@playwright/test';
import { login, waitSaved } from './helpers';

test('Modèles : créer depuis le kit, enregistrer, dupliquer un espace et supprimer', async ({ page }) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const headers = { 'x-csrf-token': csrfToken };
  const base = '/api/v1/spaces/atelier';
  const kit = await page.request.post(`${base}/kits/starter/install`, { headers, data: {} });
  expect(kit.ok(), await kit.text()).toBeTruthy();
  const suffix = Date.now();
  const name = `Exemple ${suffix}`;
  const template = `Modele ${suffix}`;
  const project = `projet-${suffix}`;
  await page.goto('/s/atelier/contents');
  await page.getByTestId('new-content').click();
  const card = page.locator('[data-template="tarifs"]');
  await card.click();
  await expect(card).toHaveAttribute('aria-pressed', 'true');
  const preview = page.getByRole('region', { name: 'Aperçu de la page' });
  await expect(preview.locator('h1')).toHaveText('Des prix clairs');
  await expect(preview.locator('.plan').first()).toBeVisible();
  await page.locator('#nc-type').selectOption('article');
  await expect(card).toHaveCount(0);
  await page.locator('#nc-type').selectOption('page');
  await expect(card).toHaveAttribute('aria-pressed', 'false');
  await card.click();
  await page.locator('#nc-name').fill(name);
  await page.getByRole('button', { name: 'Créer le brouillon' }).click();
  await expect(page.getByTestId('content-name')).toHaveText(name);
  await expect(page.getByTestId('block-item').first()).toBeVisible();
  await waitSaved(page);
  await page.getByRole('button', { name: 'Enregistrer comme modèle' }).click();
  await page.getByLabel('Nom du modèle').fill(template);
  await page.getByRole('button', { name: 'Créer le modèle' }).click();
  await expect(page.getByText('Modèle enregistré')).toBeVisible();

  await page.goto('/s/atelier/settings');
  const toggle = page.getByLabel('Modèle d’espace');
  const initiallyMarked = await toggle.isChecked();
  try {
    if (!initiallyMarked) {
      await toggle.click();
      await expect(page.getByText('Statut du modèle mis à jour')).toBeVisible();
      await expect(toggle).toBeChecked();
    }
    await page.getByRole('button', { name: /Nouvel espace/ }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel('Nom du nouvel espace').fill(project);
    await expect(dialog.locator('optgroup[label="Partir d’un modèle"] option[value="atelier"]')).toHaveCount(1);
    await dialog.getByLabel('Point de départ').selectOption('atelier');
    await expect(dialog.getByRole('group', {name: 'Modèles de pages de cet espace'})).toBeVisible();
    await dialog.getByRole('button', {name: template, exact: true}).click();
    await expect(preview.locator('h1')).toHaveText('Des prix clairs');
    await expect(dialog.getByLabel('Inclure les brouillons et les médias')).not.toBeChecked();
    await dialog.getByRole('button', { name: 'Dupliquer' }).click();
    await page.waitForURL(`**/s/${project}`);
    const copied = await (await page.request.get(`/api/v1/spaces/${project}/templates`)).json();
    expect(copied.map((t: {name: string}) => t.name)).toContain(template);
  } finally {
    if (!initiallyMarked) {
      await page.request.put(`${base}/template`, { headers, data: { isTemplate: false } });
    }
  }
  await page.goto('/s/atelier/components');
  await page.getByRole('button', { name: 'Modèles de pages' }).click();
  const row = page.locator('.template-row').filter({ hasText: template });
  await row.getByText('Aperçu').click();
  await expect(preview.locator('h1')).toHaveText('Des prix clairs');
  await row.getByText('Supprimer').click();
  await row.getByText('Confirmer').click();
  await expect(row).toHaveCount(0);
  await expect(page.getByText('Modèle supprimé')).toBeVisible();
});

test('Nouvel espace : explorer les modèles intégrés et créer les brouillons', async ({ page }) => {
  await login(page);
  await page.getByRole('button', { name: /Nouvel espace/ }).click();
  const dialog = page.getByRole('dialog');
  const preview = dialog.getByRole('region', { name: 'Aperçu de la page' });
  await expect(dialog.locator('.template-thumb')).toHaveCount(3);
  await expect(preview.locator('h1')).toHaveText('Votre promesse en une phrase');
  await expect(dialog.locator('.template-thumb').first().locator('h1')).toBeVisible();
  await expect(preview.locator('a[href]')).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Services', exact: true }).click();
  await expect(preview.locator('h1')).toHaveText('Ce que nous faisons pour vous');
  await dialog.getByRole('button', { name: /Blog/ }).click();
  await expect(preview.locator('h1')).toHaveText("Titre de l'article");
  await expect(preview.locator('.rt')).toContainText('Rédigez votre article');
  await dialog.getByLabel('Point de départ').selectOption({label:'Espace vide'});
  await expect(preview).toHaveCount(0);
  await dialog.getByLabel('Point de départ').selectOption({label:'Modèles EpicCMS'});
  await dialog.getByRole('button', { name: /Offre commerciale/ }).click();
  await dialog.getByRole('button', { name: 'Tarifs' }).click();
  await expect(preview.locator('h1')).toHaveText('Des prix clairs');
  expect(await preview.evaluate(el => el.scrollHeight > el.clientHeight)).toBe(true);
  const project = `offre-${Date.now()}`;
  await dialog.getByLabel('Nom du nouvel espace').fill(project);
  await dialog.getByLabel('Organisation').fill('Recette');
  await dialog.getByRole('button', { name: 'Créer avec ce modèle' }).click();
  await page.waitForURL(`**/s/${project}`);
  const { data } = await (await page.request.get(`/api/v1/spaces/${project}/contents`)).json();
  expect(data.map((p: {path:string}) => p.path).sort()).toEqual(['/', '/contact', '/tarifs']);
  await page.goto(`/s/${project}/contents`);
  await page.getByTestId('new-content').click();
  await expect(page.locator('[data-template="tarifs"]')).toBeVisible();
});
