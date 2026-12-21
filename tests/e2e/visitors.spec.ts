import { test, expect, type Page } from '@playwright/test';
import { login, shot, waitSaved } from './helpers';

const ts = Date.now().toString(36);

async function create(page: Page, name: string, path: string, operations: object[]) {
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const base = '/api/v1/spaces/atelier/contents';
  const headers = { 'x-csrf-token': csrfToken };
  const { id } = await (await page.request.post(base, { headers, data: { type: 'page', name, path } })).json();
  const r = await page.request.post(`${base}/${id}/revisions`, { headers, data: { expectedVersion: 1, operations } });
  expect(r.ok(), await r.text()).toBe(true);
  return { id: id as string, publish: async (revision: number) => {
    const p = await page.request.post(`${base}/${id}/publish`, { headers, data: { revision } });
    expect(p.ok(), await p.text()).toBe(true);
  } };
}

test('Formulaire : un visiteur écrit, l’équipe lit la réponse', async ({ page, browser }) => {
  await login(page);
  const path = `/contact-${ts}`;
  const form = crypto.randomUUID();
  const field = (fields: object) => ({ op: 'add_block', parent_id: form, field: 'items', block: { component: 'form_field', fields } });
  const p = await create(page, `Contact ${ts}`, path, [
    { op: 'add_block', field: 'body', block: { component: 'form', id: form, fields: { heading: `Projet ${ts}`, text: 'Réponse sous 48 heures.', consent: 'J’accepte d’être recontacté.', success: 'Merci, à très vite !' } } },
    field({ label: 'Votre nom', kind: 'text', required: true }), field({ label: 'E-mail', kind: 'email', required: true }),
    field({ label: 'Sujet', kind: 'choice', choices: 'Devis\nRéparation' }), field({ label: 'Message', kind: 'textarea' }),
  ]);
  await p.publish(2);

  const visitor = await browser.newPage();
  await visitor.goto(`http://localhost:4000${path}`);
  await visitor.getByLabel('Votre nom').fill('Zoé Martin');
  await visitor.getByLabel('E-mail').fill('zoe@exemple.fr');
  await visitor.getByLabel('Sujet').selectOption('Devis');
  await visitor.getByLabel('Message').fill('Une table en chêne\npour huit personnes.');
  await visitor.getByLabel('J’accepte').check();
  await visitor.waitForTimeout(1600); // people take longer than robots
  await shot(visitor, '53-formulaire');
  await visitor.getByRole('button', { name: 'Envoyer' }).click();
  await expect(visitor.locator('.form-status')).toHaveText('Merci, à très vite !');
  await visitor.close();

  await page.goto('/s/atelier/submissions');
  await page.getByRole('button', { name: `Projet ${ts}` }).click();
  const answer = page.getByTestId('answer');
  await expect(answer).toContainText('Zoé Martin');
  await expect(answer).toContainText('pour huit personnes.');
  await shot(page, '54-reponses');
  await answer.getByRole('button', { name: 'Marquer comme lue' }).click();
  await expect(page.locator('.answer.unread')).toHaveCount(0);
});

test('Relecture : le client commente une section et valide, sans compte', async ({ page, browser }) => {
  await login(page);
  const p = await create(page, `Relire ${ts}`, `/relire-${ts}`, [
    { op: 'add_block', field: 'body', block: { component: 'hero', fields: { title: 'À relire' } } },
    { op: 'add_block', field: 'body', block: { component: 'callout', fields: { title: 'Note', body: 'Un encadré.' } } },
  ]);
  await page.goto(`/s/atelier/edit/${p.id}`);
  await waitSaved(page);
  await page.getByTestId('client-review').click();
  await page.getByLabel('Pour qui ?').fill('Atelier Dupont');
  await page.getByRole('button', { name: 'Créer le lien' }).click();
  const url = (await page.getByTestId('review-url').locator('code').textContent())!;

  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const client = await context.newPage();
  await client.goto(url);
  const site = client.frameLocator('epic-site-frame iframe');
  await expect(site.locator('.hero h1')).toHaveText('À relire', { timeout: 20_000 });
  await client.getByLabel('Votre nom').fill('Mme Dupont');
  await site.locator('.callout').click();
  await expect(client.locator('.about')).toContainText('section sélectionnée');
  // a client never gets the editor's tools
  await expect(site.locator('[data-epic-overlay=toolbar]')).toBeHidden();
  await client.getByLabel('Remarque').fill('Cet encadré est trop discret.');
  await client.getByRole('button', { name: 'Envoyer la remarque' }).click();
  await expect(client.locator('.comments li')).toContainText('trop discret');
  await client.getByRole('button', { name: 'Valider la page' }).click();
  await expect(client.locator('.answer')).toContainText('Page validée par Mme Dupont');
  await shot(client, '55-relecture-client');
  await context.close();

  await page.reload();
  await waitSaved(page);
  await expect(page.getByTestId('client-review')).toContainText('1');
  await page.getByTestId('client-review').click();
  const link = page.getByTestId('review-link');
  await expect(link).toContainText('Validé');
  await shot(page, '56-relecture-equipe');
  await link.getByRole('button', { name: 'Voir la section' }).click();
  await expect(page.locator('[data-testid=block-item].selected')).toContainText('Encadré');
});

test('Contrôle : les problèmes mènent au bloc concerné', async ({ page }) => {
  await login(page);
  const p = await create(page, `Contrôle ${ts}`, `/controle-${ts}`, [
    { op: 'add_block', field: 'body', block: { component: 'hero', fields: { title: 'Bonjour' } } },
    { op: 'add_block', field: 'body', block: { component: 'cta_banner', fields: { text: 'Lorem ipsum', primary: { kind: 'url', url: '/nulle-part', label: 'Voir' } } } },
  ]);
  await page.goto(`/s/atelier/edit/${p.id}`);
  await waitSaved(page);
  await expect(page.getByTestId('checks')).toContainText('5');
  await page.getByTestId('checks').click();
  const list = page.getByTestId('checks-list');
  await expect(list).toContainText('« Titre » est vide.');
  await expect(list).toContainText('Aucune page en ligne à l’adresse /nulle-part.');
  await shot(page, '57-controle');
  await list.locator('li', { hasText: 'nulle-part' }).getByRole('button', { name: 'Voir' }).click();
  await expect(page.locator('[data-testid=block-item].selected')).toContainText("Appel à l'action");
  await page.locator('[data-field=title] input').fill('Un vrai titre');
  await waitSaved(page);
  await expect(page.getByTestId('checks')).toContainText('4');
});
