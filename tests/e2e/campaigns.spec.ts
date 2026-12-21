import { test, expect, type Page } from '@playwright/test';
import { login, shot, delivery, waitSaved } from './helpers';

const ts = Date.now().toString(36);

test('Sans date : lien vers une nouvelle page et conflit avant publication', async ({ page, request }) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const write = async (path: string, data: object, method = 'POST') => {
    const response = await page.request.fetch(`/api/v1/spaces/atelier/${path}`, {
      method, data, headers: { 'x-csrf-token': csrfToken },
    });
    expect(response.ok(), `${path}: ${response.status()}`).toBeTruthy();
    return response.json();
  };
  const home = `/lot-${ts}`;
  const id = await (await api(page)).page('Avant', home);
  const target = await write('contents', { name: 'Cible', type: 'page', path: `${home}/cible` });
  await write(`contents/${target.id}/revisions`, { expectedVersion: 1, operations: [
    { op: 'add_block', field: 'body', block: { component: 'hero', fields: { title: 'Nouvelle page' } } },
  ] });
  const label = `Sans date ${ts}`;
  const campaign = await write('campaigns', { name: label });
  for (const contentId of [id, target.id])
    await write(`campaigns/${campaign.id}/items`, { contentId }, 'PUT');
  const original = await (await page.request.get(`/api/v1/spaces/atelier/contents/${id}`)).json();
  const block = original.document.fields.body[0];
  block.fields.title = 'Offre';
  block.fields.cta = { kind: 'content', contentId: target.id, label: 'Visiter' };
  await write(`contents/${id}/revisions?campaignId=${campaign.id}`, { expectedVersion: 2, document: original.document });
  const correction = await write(`contents/${id}/revisions`, { expectedVersion: 2, operations: [
    { op: 'set_field', block_id: block.id, field: 'title', value: 'Correction' },
  ] });
  await write(`contents/${id}/publish`, { revision: correction.version });
  await page.goto('/s/atelier/campaigns');
  await page.getByTestId('campaigns').getByRole('button', { name: label }).click();
  const publish = page.getByRole('button', { name: 'Publier maintenant' });
  await expect(publish).toBeDisabled();
  await expect(page.getByTestId('campaign-conflict')).toContainText('Correction');
  await page.locator(`[data-campaign-item="${home}"]`).getByRole('button', { name: 'Voir' }).click();
  const preview = page.frameLocator('epic-site-frame iframe');
  await preview.getByRole('link', { name: 'Visiter' }).click();
  await expect(preview.locator('.hero h1')).toHaveText('Nouvelle page');
  expect((await delivery(request, `/atelier/content?slug=${home}/cible`)).status()).toBe(404);
  await page.getByRole('dialog').getByRole('button', { name: 'Fermer' }).click();
  await page.getByRole('button', { name: 'Confirmer le remplacement' }).click();
  await publish.click();
  await page.getByRole('button', { name: 'Annuler la publication' }).click();
  await page.getByRole('button', { name: 'Arrêter', exact: true }).click();
  await expect(page.getByTestId('campaign')).toContainText('Terminée');
  expect((await (await delivery(request, `/atelier/content?slug=${home}`)).json()).data.content.body[0].fields.title).toBe('Correction');
});

const local = (ms: number) => {
  const d = new Date(Date.now() + ms);
  return new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
};

async function api(page: Page) {
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const base = '/api/v1/spaces/atelier/contents';
  const headers = { 'x-csrf-token': csrfToken };
  return {
    /** A page with one hero, published. */
    async page(name: string, path: string) {
      const { id } = await (await page.request.post(base, { headers, data: { type: 'page', name, path } })).json();
      await page.request.post(`${base}/${id}/revisions`, { headers, data: { expectedVersion: 1, operations: [{ op: 'add_block', field: 'body', block: { component: 'hero', fields: { title: name } } }] } });
      const r = await page.request.post(`${base}/${id}/publish`, { headers, data: { revision: 2 } });
      expect(r.ok(), await r.text()).toBe(true);
      return id as string;
    },
  };
}

test('Campagne : préparer, voir, programmer, mettre en ligne et revenir', async ({ page, request }) => {
  test.setTimeout(180_000);
  await login(page);
  const make = await api(page);
  const home = `/campagne-${ts}`;
  const id = await make.page('Accueil habituel', home);
  const online = async () => (await (await delivery(request, `/atelier/content?slug=${home}`)).json()).data.content.body[0].fields.title;

  await page.goto('/s/atelier/campaigns');
  await page.getByTestId('new-campaign').click();
  await page.getByLabel('Nom', { exact: true }).fill(`Soldes ${ts}`);
  await page.getByLabel('Début').fill(local(-60_000));
  await page.getByLabel('Fin').fill(local(3 * 86_400_000));
  await page.getByRole('button', { name: 'Enregistrer' }).click();
  await expect(page.getByTestId('campaign')).toContainText('En préparation');

  // the campaign version is written in the editor, then the draft goes back
  await page.goto(`/s/atelier/edit/${id}`);
  await waitSaved(page);
  await page.locator('[data-testid=block-item]').first().click();
  await page.locator('[data-field=title] input').fill('Accueil des soldes');
  await waitSaved(page);
  await page.getByTestId('schedule').click();
  await page.selectOption('#campaign-choice', { label: `Soldes ${ts}` });
  await page.getByRole('button', { name: 'Ajouter à la campagne' }).click();
  await expect(page.locator('.toast').last()).toContainText('Version ajoutée');
  await expect(page.getByTestId('preview-frame').contentFrame().locator('.hero h1')).toHaveText('Accueil habituel');

  // the real site, as it will be
  await page.getByLabel('Version de travail').selectOption({ label: `Soldes ${ts}` });
  await expect(page.getByTestId('publish')).toHaveCount(0);
  await page.locator('[data-testid=block-item]').first().click();
  await page.locator('[data-field=title] input').fill('Soldes en parallèle');
  await waitSaved(page);
  await page.getByLabel('Version de travail').selectOption('');
  await expect(page.getByTestId('preview-frame').contentFrame().locator('.hero h1')).toHaveText('Accueil habituel');
  await page.goto('/s/atelier/campaigns');
  await page.getByTestId('campaigns').getByRole('button', { name: `Soldes ${ts}` }).click();
  await page.locator(`[data-campaign-item="${home}"]`).getByRole('button', { name: 'Voir' }).click();
  await expect(page.frameLocator('epic-site-frame iframe').locator('.hero h1')).toHaveText('Soldes en parallèle', { timeout: 20_000 });
  await shot(page, '49-campagne-apercu');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('campaign-preview')).toHaveCount(0);
  expect(await online()).toBe('Accueil habituel');

  await page.getByRole('button', { name: 'Relecture client' }).click();
  await page.getByRole('button', { name: 'Créer un lien pour 14 jours' }).click();
  const client = await page.context().newPage();
  await client.goto(await page.getByLabel('Lien de relecture').inputValue());
  await expect(client.getByLabel('Page à relire')).toContainText(home);
  await expect(client.frameLocator('epic-site-frame iframe').locator('.hero h1')).toHaveText('Soldes en parallèle');
  await client.getByLabel('Votre nom').fill('Camille');
  await client.getByRole('button', { name: 'Valider la page' }).click();
  await expect(client.getByRole('status')).toContainText('Page validée');
  await page.getByRole('button', { name: 'Révoquer le lien' }).click();
  await expect(page.getByRole('button', { name: 'Révoquer le lien' })).toHaveCount(0);
  await client.reload();
  await expect(client.locator('main')).toContainText('expiré');
  await client.close();
  await page.keyboard.press('Escape');

  // its start is already past: the worker puts it online at once
  await page.getByTestId('schedule-campaign').click();
  await expect(page.locator('.toast').last()).toContainText('Campagne programmée');
  await expect.poll(online, { timeout: 20_000 }).toBe('Soldes en parallèle');
  await page.reload();
  await page.getByTestId('campaigns').getByRole('button', { name: `Soldes ${ts}` }).click();
  await expect(page.getByTestId('campaign')).toContainText('En ligne');
  await shot(page, '50-campagnes-calendrier');

  await page.getByRole('button', { name: 'Annuler la publication' }).click();
  await page.getByRole('button', { name: 'Arrêter', exact: true }).click();
  await expect(page.locator('.toast').last()).toContainText('Campagne arrêtée');
  expect(await online()).toBe('Accueil habituel');
  await expect(page.getByTestId('campaign')).toContainText('Terminée');
});
