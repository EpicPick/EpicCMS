import { test, expect } from '@playwright/test';
import { login, shot } from './helpers';

// Requires the server to run with EPICCMS_ASSISTANT=simulated (see docs/runbooks/development.md).
test('Epic : proposer une page, refuser, appliquer puis traduire', async ({page}) => {
  await login(page);
  const status = await (await page.request.get('/api/v1/spaces/atelier/assistant')).json();
  expect(status.chat, 'start the server with EPICCMS_ASSISTANT=simulated').toBe(true);
  await page.goto('/s/atelier/contents');
  await page.getByTestId('epic-launcher').click();
  const panel = page.getByTestId('epic-panel');
  await expect(panel).toContainText('Je suis Epic');
  const name = `Services ${Date.now()}`;
  const ask = async () => {
    await panel.getByTestId('epic-input').fill(`Crée une page ${name} (menuiserie, restauration, agencement)`);
    await panel.getByTestId('epic-send').click();
  };

  // Refuse: nothing is written.
  await ask();
  const plan = panel.getByTestId('epic-plan').last();
  await expect(plan).toContainText(`Créer la page « ${name} »`);
  await expect(plan).toContainText('Bloc : Grille de cartes');
  await shot(page, '16-epic-plan');
  await plan.getByTestId('epic-discard').click();
  await expect(plan).toContainText("Plan refusé : rien n'a été enregistré.");
  const search = async () => (await (await page.request.get(`/api/v1/spaces/atelier/contents?q=${encodeURIComponent(name)}&limit=10`)).json()).data
    .filter((c: { name: string }) => c.name === name);
  expect(await search()).toHaveLength(0);

  // Apply: one draft page, nothing published, link to the editor.
  await ask();
  const second = panel.getByTestId('epic-plan').last();
  await second.getByTestId('epic-apply').click();
  await expect(second.getByTestId('epic-applied')).toContainText('Appliqué en brouillon. Rien n\'est publié.');
  await shot(page, '17-epic-applique');
  const created = await search();
  expect(created).toHaveLength(1);
  await expect(page.getByRole('link', { name })).toBeVisible(); // the list refreshes
  await second.getByRole('link', { name: 'Ouvrir la page' }).click();
  await expect(page.getByTestId('content-name')).toHaveText(name);

  // Epic stays open across screens, and in the editor it knows "this page".
  await expect(panel).toBeVisible();
  await page.getByRole('button', { name: 'Traduis cette page en anglais' }).click();
  const translation = page.getByTestId('epic-plan').last();
  await expect(translation).toContainText(`Traduire « ${name} » en en-GB`);
  await translation.getByTestId('epic-apply').click();
  await expect(translation.getByTestId('epic-applied')).toBeVisible();
  const en = await page.request.get(`/api/v1/spaces/atelier/contents/${created[0].id}?locale=en-GB`);
  expect(en.ok()).toBeTruthy();
  expect((await en.json()).publishedVersion).toBeNull();
});
