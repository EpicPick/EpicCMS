import { test, expect } from '@playwright/test';
import { enableAssistant, login, waitSaved } from './helpers';

// Requires the server to run with EPICCMS_ASSISTANT=simulated (see docs/runbooks/development.md).
test('SEO : suggérer le titre et la description, refuser puis accepter', async ({ page }) => {
  await login(page);
  await enableAssistant(page, 'atelier');
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  expect((await (await page.request.get('/api/v1/spaces/atelier/assistant')).json()).enabled,
    'start the server with EPICCMS_ASSISTANT=simulated').toBe(true);
  const slug = `seo-${Date.now()}`;
  const post = async (path: string, data: object) => {
    const response = await page.request.post(`/api/v1/spaces${path}`, { headers: { 'x-csrf-token': csrfToken }, data });
    expect(response.ok(), await response.text()).toBeTruthy();
    return response.json();
  };
  await post('', { organization: 'demo', name: 'SEO', slug, locales: ['fr-FR'] });
  await enableAssistant(page, slug);
  await post(`/${slug}/components`, { schema: {
    key: 'page', name: 'Page', version: 1, kind: 'root',
    fields: [{ key: 'title', label: 'Titre', type: 'text' }, { key: 'intro', label: 'Introduction', type: 'textarea' }],
  } });
  const content = await post(`/${slug}/contents`, { type: 'page', name: 'Accueil', path: '/accueil' });
  const base = `/${slug}/contents/${content.id}`;
  await post(`${base}/revisions`, { expectedVersion: 1, operations: [
    { op: 'set_field', field: 'title', value: 'Atelier Dupont' },
    { op: 'set_field', field: 'intro', value: 'Menuiserie sur mesure à Lyon depuis 1998.' },
    { op: 'set_seo', seo: { robots: 'index, follow' } },
  ] });
  const current = async () => (await (await page.request.get(`/api/v1/spaces${base}`)).json());

  await page.goto(`/s/${slug}/edit/${content.id}?locale=fr-FR`);
  await page.getByRole('tab', { name: 'Formulaire' }).click();
  await waitSaved(page);
  const seo = page.getByTestId('seo-assistant').locator('..');

  // Reject: nothing is written.
  await page.getByTestId('seo-suggest').click();
  const proposal = seo.getByTestId('assistant-proposal');
  await expect(proposal.locator('[data-field=title] .diff-add')).toHaveText('Atelier Dupont');
  await expect(proposal.locator('[data-field=description] .diff-add')).toHaveText('Menuiserie sur mesure à Lyon depuis 1998.');
  await seo.getByTestId('assistant-reject').click();
  await expect(proposal).toHaveCount(0);
  expect((await current()).version).toBe(2);

  // Accept: one revision, other SEO settings kept, fields updated in the inspector.
  await page.getByTestId('seo-hint').fill('artisans lyonnais');
  await page.getByTestId('seo-suggest').click();
  await seo.getByTestId('assistant-accept').click();
  await expect(page.locator('.toast').last()).toContainText('Proposition acceptée : révision 3');
  await expect(page.locator('#seo-title')).toHaveValue('Atelier Dupont');
  const doc = await current();
  expect(doc.version).toBe(3);
  expect(doc.document.seo).toEqual({ title: 'Atelier Dupont', description: 'Menuiserie sur mesure à Lyon depuis 1998.', robots: 'index, follow' });
});
