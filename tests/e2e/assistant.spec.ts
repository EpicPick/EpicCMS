import { test, expect } from '@playwright/test';
import { enableAssistant, login, shot, waitSaved } from './helpers';

// Requires the server to run with EPICCMS_ASSISTANT=simulated (see docs/runbooks/development.md).
test('Assistant IA : proposer, refuser, accepter et conflit de version', async ({page}) => {
  await login(page);
  await enableAssistant(page, 'atelier');
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const status = await page.request.get('/api/v1/spaces/atelier/assistant');
  expect((await status.json()).enabled, 'start the server with EPICCMS_ASSISTANT=simulated').toBe(true);
  const slug = `assistant-${Date.now()}`;
  const post = async (path: string, data: object) => {
    const response = await page.request.post(`/api/v1/spaces${path}`, {
      headers: { 'x-csrf-token': csrfToken }, data
    });
    expect(response.ok(), await response.text()).toBeTruthy();
    return response.json();
  };
  await post('', { organization: 'demo', name: 'Assistant', slug, locales: ['fr-FR'] });
  await enableAssistant(page, slug);
  await post(`/${slug}/components`, { schema: {
    key: 'page', name: 'Page', version: 1, kind: 'root',
    fields: [{ key: 'title', label: 'Titre', type: 'text' }, { key: 'intro', label: 'Introduction', type: 'textarea' }]
  } });
  const content = await post(`/${slug}/contents`, { type: 'page', name: 'Présentation', path: '/presentation' });
  const base = `/${slug}/contents/${content.id}`;
  await post(`${base}/revisions`, { expectedVersion: 1, operations: [
    { op: 'set_field', field: 'title', value: 'Atelier Dupont' },
    { op: 'set_field', field: 'intro', value: 'Menuiserie sur mesure.' },
  ] });
  const version = async () => (await (await page.request.get(`/api/v1/spaces${base}`)).json()).version;

  await page.goto(`/s/${slug}/edit/${content.id}?locale=fr-FR`);
  await page.getByRole('tab', {name:'Formulaire'}).click();
  await waitSaved(page);
  const panel = page.getByTestId('assistant');
  const instruction = 'Adapte cette présentation aux artisans de Lyon';
  await panel.getByTestId('assistant-instruction').fill(instruction);

  // Refuse: nothing is written.
  await panel.getByTestId('assistant-ask').click();
  const proposal = panel.getByTestId('assistant-proposal');
  await expect(proposal.locator('[data-field=title] .diff-add')).toHaveText(`Atelier Dupont — ${instruction}`);
  await expect(proposal.locator('[data-field=title] .diff-del')).toHaveText('Atelier Dupont');
  await shot(page, '15-assistant-proposition');
  await panel.getByTestId('assistant-reject').click();
  await expect(proposal).toHaveCount(0);
  expect(await version()).toBe(2);

  // Accept: exactly one new revision, the form shows the new text, nothing is published.
  await panel.getByTestId('assistant-ask').click();
  await page.getByTestId('assistant-accept').click();
  await expect(page.getByText('Proposition acceptée : révision 3')).toBeVisible();
  await expect(page.locator('[data-field=title] input')).toHaveValue(`Atelier Dupont — ${instruction}`);
  await waitSaved(page);
  expect(await version()).toBe(3);
  const saved = await (await page.request.get(`/api/v1/spaces${base}`)).json();
  expect(saved.publishedVersion).toBeNull();
  expect(saved.document.fields.intro).toBe(`Menuiserie sur mesure. — ${instruction}`);

  // A concurrent save makes the pending proposal inapplicable.
  await page.getByTestId('assistant-instruction').fill('Plus court');
  await page.getByTestId('assistant-ask').click();
  await expect(page.getByTestId('assistant-proposal')).toBeVisible();
  await post(`${base}/revisions`, { expectedVersion: 3, operations: [{ op: 'set_field', field: 'intro', value: 'Modifié ailleurs' }] });
  await page.getByTestId('assistant-accept').click();
  await expect(page.getByText('Le contenu a changé depuis la proposition')).toBeVisible();
  expect(await version()).toBe(4);
});
