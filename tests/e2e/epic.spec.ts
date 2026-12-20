import { test, expect } from '@playwright/test';
import { enableAssistant, login, shot } from './helpers';

test('Epic : prévisualiser, télécharger et refuser le remplacement des brouillons', async ({page}) => {
  await login(page);
  await enableAssistant(page, 'atelier');
  await page.goto('/s/atelier/contents');
  await page.getByTestId('epic-launcher').click();
  await page.getByTestId('epic-input').fill('Crée un site complet de menuiserie');
  await page.getByTestId('epic-send').click();
  const preview=page.frameLocator('epic-site-preview iframe');
  await expect(preview.locator('h1:visible')).toHaveText('Du bois à votre mesure');
  await preview.getByText('Explorer nos services').click();
  await expect(preview.locator('h1:visible')).toHaveText('Nos services');
  await preview.getByRole('link',{name:'Contact',exact:true}).click();
  await expect(preview.locator('h1:visible')).toHaveText('Parlons de votre projet');
  const download=page.waitForEvent('download');
  await page.getByText('Télécharger le site HTML').click();
  const file=await download;
  expect(file.suggestedFilename()).toBe('index.html');
  const html=require('node:fs').readFileSync(await file.path(),'utf8');
  expect(html).not.toContain('about:srcdoc');
  expect(html).not.toContain('<script');
  // atelier is connected to the demo site, which has not declared site_theme
  expect(html).not.toMatch(/<html[^>]*class="[^"]*epic-theme/);
  expect(html).toContain('class="marquee');
  await expect(page.getByText('garde son propre design')).toBeVisible();
  const standalone=await page.context().newPage();
  await standalone.setContent(html);
  await standalone.getByText('Explorer nos services').click();
  await expect(standalone.locator('h1:visible')).toHaveText('Nos services');
  await standalone.close();
  await expect(page.getByTestId('epic-apply')).toBeDisabled();
  await page.getByLabel(/J’accepte de remplacer/).check();
  await expect(page.getByTestId('epic-apply')).toBeEnabled();
  await page.getByTestId('epic-discard').click();
  await expect(page.locator('epic-site-preview')).toHaveCount(0);
});

test('Epic : valider un site dans un espace vide', async ({page}) => {
  await login(page);
  const project=`epic-${Date.now()}`;
  await page.getByRole('button',{name:/Nouvel espace/}).click();
  const dialog=page.getByRole('dialog');
  await dialog.getByLabel('Point de départ').selectOption({label:'Espace vide'});
  await dialog.getByLabel('Nom du nouvel espace').fill(project);
  await dialog.getByLabel('Organisation').fill('Recette');
  await dialog.getByRole('button',{name:'Créer l’espace'}).click();
  await page.waitForURL(`**/s/${project}`);
  await page.getByTestId('epic-launcher').click();
  // a new space sends nothing to the model before someone agrees
  await expect(page.getByTestId('epic-consent')).toContainText('Rien n’est envoyé avant votre accord');
  await page.getByTestId('epic-consent-give').click();
  await expect(page.getByTestId('epic-consent')).toHaveCount(0);
  // the panel can take the whole screen, and remembers it
  const panel = page.getByTestId('epic-panel');
  await page.getByTestId('epic-wide').click();
  await expect(panel).toHaveClass(/epic-wide/);
  await expect(page.getByTestId('epic-stage')).toContainText('Le site ou la page s’affichera ici');
  await page.reload();
  await page.getByTestId('epic-launcher').click();
  await expect(panel).toHaveClass(/epic-wide/);
  await page.getByText('Crée un site complet : pose-moi les questions utiles').click();
  await expect(page.getByTestId('epic-plan')).toContainText('Installer le kit');
  // no connected site: the proposal carries its own art direction
  const preview=page.frameLocator('epic-site-preview iframe');
  await expect(preview.locator('html')).toHaveClass(/epic-theme.*t-fx-orbits/);
  await expect(page.getByTestId('epic-tab-shots')).toHaveText('Ce qu’Epic regarde (0)');
  await page.getByTestId('epic-wide').click();
  await expect(panel).not.toHaveClass(/epic-wide/);
  expect(await preview.locator('h1:visible').evaluate(e => getComputedStyle(e).fontStyle)).toBe('italic');
  await page.getByTestId('epic-apply').click();
  await expect(page.getByTestId('epic-applied')).toContainText('Appliqué en brouillon');
  const {data}=await (await page.request.get(`/api/v1/spaces/${project}/contents`)).json();
  expect(data.map((p:{path:string})=>p.path).sort()).toEqual(['/','/contact','/globals/footer','/globals/header','/globals/theme','/services']);
});

// Requires the server to run with EPICCMS_ASSISTANT=simulated (see docs/runbooks/development.md).
test('Epic : proposer une page, refuser, appliquer puis traduire', async ({page}) => {
  await login(page);
  await enableAssistant(page, 'atelier');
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

test('Epic : retirer l’accord, puis une personne sans droit ne peut pas l’activer', async ({page}) => {
  await login(page);
  await enableAssistant(page, 'atelier');
  await page.goto('/s/atelier/contents');
  await page.getByTestId('epic-launcher').click();
  page.once('dialog', dialog => dialog.accept());
  await page.getByTestId('epic-consent-withdraw').click();
  await expect(page.getByTestId('epic-consent')).toContainText('Rien n’est envoyé avant votre accord');
  const chat = await page.request.post('/api/v1/spaces/atelier/assistant/chat', {
    headers: { 'x-csrf-token': (await (await page.request.get('/api/v1/auth/session')).json()).csrfToken },
    data: { messages: [{ role: 'user', content: 'Bonjour' }] },
  });
  expect(chat.status()).toBe(403);
  // an editor sees why, without being able to agree
  await page.context().clearCookies();
  await login(page, 'editor');
  await page.goto('/s/atelier/contents');
  await page.getByTestId('epic-launcher').click();
  await expect(page.getByTestId('epic-consent')).toContainText('Demandez à une personne qui gère les paramètres');
  await expect(page.getByTestId('epic-consent-give')).toHaveCount(0);
  await expect(page.getByTestId('epic-consent-withdraw')).toHaveCount(0);
  // leave the demo space as it was
  await page.context().clearCookies();
  await login(page);
  await enableAssistant(page, 'atelier');
});
