import { test, expect, type Browser, type Page } from '@playwright/test';
import { SITE, login, shot, waitSaved } from './helpers';

const ts = Date.now().toString(36);
const path = `/ab-${ts}`;
const UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36';

/** A visitor whose draw is known: `n` out of 100 decides the variant. */
async function visitor(browser: Browser, n: number, setup?: string) {
  const context = await browser.newContext({ userAgent: UA });
  await context.addInitScript(`Math.random = () => ${n / 100}; ${setup ?? ''}`);
  // Delivery answers may be reused for 30 s: a routed request always reaches the server
  await context.route('**/delivery/v1/**', (route) => route.continue());
  const page = await context.newPage();
  const visit = async () => {
    await page.goto(`${SITE}${path}`);
    await expect(page.locator('[data-epic-shown], .cta').first()).toBeVisible();
    return page.locator('.cta h2:visible').textContent();
  };
  return { page, visit, close: () => context.close() };
}

async function tests(page: Page) {
  const list = await (await page.request.get('/api/v1/spaces/atelier/experiments')).json();
  return list.find((e: { path: string }) => e.path === path);
}

test('Test A/B : créer une variante, partager les visiteurs, mesurer et garder la gagnante', async ({ page, browser }) => {
  test.setTimeout(150_000);
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const base = '/api/v1/spaces/atelier/contents';
  const headers = { 'x-csrf-token': csrfToken };
  const { id } = await (await page.request.post(base, { headers, data: { type: 'page', name: `AB ${ts}`, path } })).json();
  await page.request.post(`${base}/${id}/revisions`, { headers, data: { expectedVersion: 1, operations: [
    { op: 'add_block', field: 'body', block: { component: 'cta_banner', fields: { title: 'Un projet ?', primary: { kind: 'url', url: '#contact', label: 'Nous écrire' } } } }] } });

  // in the editor: the section becomes A, its copy B is edited in the page
  await page.goto(`/s/atelier/edit/${id}`);
  await waitSaved(page);
  const frame = page.frameLocator('[data-testid=preview-frame]');
  await frame.locator('.cta').click({ position: { x: 8, y: 8 } });
  await page.getByTestId('make-variant').click();
  await expect(page.locator('.toast').last()).toContainText('Version B créée');
  await frame.locator('[data-epic-variant=b] h2').click();
  await page.keyboard.press('Control+a');
  await page.keyboard.type('Votre devis en 48 h');
  await page.keyboard.press('Enter');
  await waitSaved(page);
  await page.locator('[data-testid=block-item]', { hasText: 'Test A/B' }).first().click();
  const panel = page.getByTestId('experiment-panel');
  await panel.locator('[data-variant=a]').click();
  await expect(frame.locator('.cta h2:visible')).toHaveText('Un projet ?');
  await panel.locator('[data-variant=b]').click();
  await expect(frame.locator('.cta h2:visible')).toHaveText('Votre devis en 48 h');
  await panel.getByLabel('Nom du test').fill(`Promesse ${ts}`);
  await panel.getByLabel('Nom du test').blur();
  await panel.getByTestId('split').fill('30');
  await expect.poll(async () => (await tests(page))?.share).toBe(30);
  await expect(panel).toContainText('B : 30 %');
  await expect(panel.getByTestId('start-experiment')).toBeDisabled();
  await page.getByTestId('publish').click();
  await expect(page.locator('.toast').last()).toContainText('publiée');

  // online but not started: everybody sees A
  const early = await visitor(browser, 5);
  expect(await early.visit()).toBe('Un projet ?');
  await early.close();
  await panel.getByTestId('start-experiment').click();
  await expect(panel).toContainText('Mettre en pause');

  const low = await visitor(browser, 10);
  const high = await visitor(browser, 80);
  expect(await low.visit()).toBe('Votre devis en 48 h');
  expect(await high.visit()).toBe('Un projet ?');
  // the same person keeps the same version, and is counted once
  expect(await low.visit()).toBe('Votre devis en 48 h');
  await low.page.locator('.cta a:visible').click();
  await low.page.locator('.cta a:visible').click();
  await expect.poll(async () => { const t = await tests(page); return [t.a.views, t.a.goals, t.b.views, t.b.goals]; }).toEqual([1, 0, 1, 1]);

  // refusals: version A, nothing stored, nothing counted
  const refusing = await visitor(browser, 10, "Object.defineProperty(navigator, 'globalPrivacyControl', { value: true });");
  expect(await refusing.visit()).toBe('Un projet ?');
  expect(await refusing.page.evaluate(() => Object.keys(localStorage))).toEqual([]);
  await refusing.close();

  // the split moves live, without publishing: a person can only go from A to B
  await page.goto('/s/atelier/experiments');
  const card = page.getByTestId('experiment-card').filter({ hasText: `Promesse ${ts}` });
  await expect(card).toContainText('Trop tôt pour choisir');
  await card.getByTestId('split').fill('90');
  await expect.poll(async () => (await tests(page)).share).toBe(90);
  expect(await low.visit()).toBe('Votre devis en 48 h');
  expect(await high.visit()).toBe('Votre devis en 48 h');
  await shot(page, '58-tests-ab');

  await card.getByRole('button', { name: 'Garder B' }).click();
  await page.getByRole('button', { name: 'Terminer', exact: true }).click();
  await expect(card).toContainText('B gagne');
  const last = await visitor(browser, 99);
  expect(await last.visit()).toBe('Votre devis en 48 h');
  for (const v of [low, high, last]) await v.close();

  // the page can be simplified afterwards
  await page.goto(`/s/atelier/edit/${id}`);
  await waitSaved(page);
  await page.locator('[data-testid=block-item]', { hasText: 'Test A/B' }).first().click();
  await page.getByRole('button', { name: 'Ne garder que B dans la page' }).click();
  await expect(page.locator('[data-testid=block-item]')).toHaveCount(1);
  await expect(frame.locator('.cta h2')).toHaveCount(1);
  await expect(frame.locator('.cta h2')).toHaveText('Votre devis en 48 h');
  await waitSaved(page);
});

test('Test A/B : un formulaire de la page comme objectif', async ({ page, browser }) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const api = '/api/v1/spaces/atelier';
  const headers = { 'x-csrf-token': csrfToken };
  const slug = `${path}-form`;
  const [ab, form] = [crypto.randomUUID(), crypto.randomUUID()];
  const { id } = await (await page.request.post(`${api}/contents`, { headers, data: { type: 'page', name: 'AB formulaire', path: slug } })).json();
  const banner = (field: string, title: string) => ({ op: 'add_block', parent_id: ab, field, block: { component: 'callout', fields: { body: title } } });
  const saved = await page.request.post(`${api}/contents/${id}/revisions`, { headers, data: { expectedVersion: 1, operations: [
    { op: 'add_block', field: 'body', block: { component: 'experiment', id: ab } }, banner('a', 'Réponse rapide'), banner('b', 'Réponse sous 48 h'),
    { op: 'add_block', field: 'body', block: { component: 'form', id: form, fields: { heading: 'Écrire', success: 'Merci' } } },
    { op: 'add_block', parent_id: form, field: 'items', block: { component: 'form_field', fields: { label: 'Nom' } } }] } });
  expect(saved.ok(), await saved.text()).toBe(true);
  await page.request.post(`${api}/contents/${id}/publish`, { headers, data: { revision: 2 } });
  const started = await page.request.put(`${api}/experiments/${ab}`, { headers, data: { contentId: id, goal: 'form', action: 'start' } });
  expect(started.ok(), await started.text()).toBe(true);
  const v = await visitor(browser, 10);
  await v.page.goto(`${SITE}${slug}`);
  await expect(v.page.locator('.callout:visible')).toHaveText('Réponse sous 48 h');
  await v.page.getByLabel('Nom').fill('Léa');
  await v.page.waitForTimeout(1600);
  await v.page.getByRole('button', { name: 'Envoyer' }).click();
  await expect(v.page.locator('.form-status')).toHaveText('Merci');
  await expect.poll(async () => {
    const list = await (await page.request.get(`${api}/experiments`)).json();
    const t = list.find((e: { id: string }) => e.id === ab);
    return [t.b.views, t.b.goals];
  }).toEqual([1, 1]);
  await v.close();
});
