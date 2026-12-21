import { test, expect } from '@playwright/test';
import { enableAssistant, login, waitSaved } from './helpers';

// Requires the server to run with EPICCMS_ASSISTANT=simulated (see docs/runbooks/development.md).
test('Traduction : créer avec l’assistant puis compléter sans écraser les textes traduits', async ({ page }) => {
  await login(page);
  await enableAssistant(page, 'atelier');
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  expect((await (await page.request.get('/api/v1/spaces/atelier/assistant')).json()).enabled,
    'start the server with EPICCMS_ASSISTANT=simulated').toBe(true);
  const slug = `trad-${Date.now()}`;
  const post = async (path: string, data: object) => {
    const response = await page.request.post(`/api/v1/spaces${path}`, { headers: { 'x-csrf-token': csrfToken }, data });
    expect(response.ok(), await response.text()).toBeTruthy();
    return response.json();
  };
  await post('', { organization: 'demo', name: 'Traduction', slug, locales: ['fr-FR', 'en-GB'] });
  await enableAssistant(page, slug);
  await post(`/${slug}/components`, { schema: {
    key: 'page', name: 'Page', version: 1, kind: 'root',
    fields: [{ key: 'title', label: 'Titre', type: 'text' }, { key: 'intro', label: 'Introduction', type: 'textarea' },
      { key: 'cta', label: 'Lien', type: 'link' }],
  } });
  const content = await post(`/${slug}/contents`, { type: 'page', name: 'Accueil', path: '/accueil' });
  const base = `/${slug}/contents/${content.id}`;
  await post(`${base}/revisions`, { expectedVersion: 1, operations: [
    { op: 'set_field', field: 'title', value: 'Atelier Dupont' },
    { op: 'set_field', field: 'intro', value: 'Menuiserie sur mesure.' },
    { op: 'set_field', field: 'cta', value: { kind: 'url', url: '/contact', label: 'Nous écrire' } },
  ] });
  const english = async () => (await (await page.request.get(`/api/v1/spaces${base}?locale=en-GB`)).json());

  // Missing locale: the proposal creates the translation from the source.
  await page.goto(`/s/${slug}/edit/${content.id}?locale=en-GB`);
  await expect(page.getByText('Pas encore de traduction en en-GB')).toBeVisible();
  await page.getByTestId('translate-ask').click();
  await expect(page.getByTestId('translation-summary')).toHaveText('3 texte(s) traduit(s) depuis fr-FR');
  await expect(page.getByTestId('assistant-proposal')).toContainText('[en-GB] Nous écrire');
  await page.getByTestId('assistant-accept').click();
  await expect(page.locator('.toast').last()).toContainText('Proposition acceptée');
  let en = await english();
  expect(en.document.fields.title).toBe('[en-GB] Atelier Dupont');
  expect(en.document.fields.cta).toEqual({ kind: 'url', url: '/contact', label: '[en-GB] Nous écrire' });

  // A person translates the title; the intro is copied back from the source.
  await post(`${base}/revisions`, { locale: 'en-GB', expectedVersion: en.version, operations: [
    { op: 'set_field', field: 'title', value: 'Dupont Workshop' },
    { op: 'set_field', field: 'intro', value: 'Menuiserie sur mesure.' },
  ] });
  // Playwright's WebKit for Windows may crash when the page is left while it still loads
  await page.waitForLoadState('networkidle');
  await page.waitForTimeout(1000);
  await page.goto(`/s/${slug}/edit/${content.id}?locale=en-GB`);
  await page.getByRole('tab', { name: 'Formulaire' }).click();
  await waitSaved(page);
  await page.getByTestId('translate-ask').click();
  await expect(page.getByTestId('translation-summary')).toHaveText('1 texte(s) traduit(s) depuis fr-FR · 2 déjà traduit(s), conservé(s)');
  await page.getByTestId('assistant-accept').click();
  await expect(page.locator('.toast').last()).toContainText('Proposition acceptée');
  en = await english();
  expect(en.document.fields.title).toBe('Dupont Workshop');
  expect(en.document.fields.intro).toBe('[en-GB] Menuiserie sur mesure.');
});
