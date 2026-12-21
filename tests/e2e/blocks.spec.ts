import { test, expect, type Page, type FrameLocator, type Locator } from '@playwright/test';
import { login, shot, delivery, waitSaved, treeNames } from './helpers';

const ts = Date.now().toString(36);
const path = `/blocs-${ts}`;

async function newPage(page: Page, name: string, slug: string) {
  await page.goto('/s/atelier/contents');
  await page.getByTestId('new-content').click();
  await page.selectOption('#nc-type', 'page');
  await page.fill('#nc-name', name);
  await page.fill('#nc-path', slug);
  await page.getByRole('button', { name: 'Créer le brouillon' }).click();
  await page.waitForURL(/\/edit\//);
  await ready(page);
  return page.url();
}

async function ready(page: Page) {
  await expect(page.getByTestId('bridge-status')).toContainText('incrémental', { timeout: 20_000 });
}

const site = (page: Page) => page.frameLocator('[data-testid=preview-frame]');
/** Components shown by the site, in page order. */
const shown = (frame: FrameLocator) => frame.locator('main > [data-epic-block-id]').evaluateAll((els) => els.map((e) => e.getAttribute('data-epic-component')));

async function center(l: Locator) {
  await l.scrollIntoViewIfNeeded();
  const b = (await l.boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + b.height / 2, box: b };
}

/** A real mouse drag, with intermediate moves: this is not HTML drag and drop. */
async function drag(page: Page, from: { x: number; y: number }, to: { x: number; y: number }, during?: () => Promise<void>) {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 12, from.y + 12, { steps: 3 });
  await page.mouse.move(to.x, to.y, { steps: 12 });
  await page.waitForTimeout(120);
  await during?.();
  await page.mouse.up();
}

test.describe.serial('Construire une page à la souris', () => {
  let editorUrl = '';
  let sourceUrl = '';

  test('glisser depuis la bibliothèque, déplacer dans la page, annuler', async ({ page }) => {
    await login(page);
    editorUrl = await newPage(page, `Blocs ${ts}`, path);
    const frame = site(page);
    await page.getByTestId('tab-library').click();
    const stage = await center(page.getByTestId('preview-frame'));

    // library -> empty page, then above the first section
    await drag(page, await center(page.locator('[data-library=text]')), { x: stage.x, y: stage.y });
    await expect.poll(() => shown(frame)).toEqual(['Texte']);
    await drag(page, await center(page.locator('[data-library=hero]')), { x: stage.x, y: stage.box.y + 12 }, async () => {
      await expect(frame.locator('[data-epic-overlay=drop]')).toBeVisible();
      await shot(page, '44-glisser-depuis-la-bibliotheque');
    });
    await expect.poll(() => shown(frame)).toEqual(['Hero', 'Texte']);
    // names of the fields still to be written, in the preview only
    await expect(frame.locator('.hero h1')).toHaveText('[Titre]');

    // a click adds after the selection
    await page.locator('[data-library=cards]').click();
    await expect.poll(() => shown(frame)).toEqual(['Hero', 'Grille de cartes', 'Texte']);
    await waitSaved(page);

    // inside the page: grab the section itself and drop it at the top
    await page.getByTestId('tab-structure').click();
    const text = frame.locator('main > .text-block');
    await text.scrollIntoViewIfNeeded();
    const from = await center(text);
    await page.mouse.move(from.box.x + 6, from.y);
    await page.mouse.down();
    await page.mouse.move(from.box.x + 30, from.y - 20, { steps: 4 });
    // the page scrolls by itself near its edge
    await page.mouse.move(from.x, stage.box.y + 8, { steps: 10 });
    await expect.poll(() => frame.locator('body').evaluate(() => window.scrollY)).toBe(0);
    await page.waitForTimeout(100);
    await page.mouse.up();
    await expect.poll(() => shown(frame)).toEqual(['Texte', 'Hero', 'Grille de cartes']);
    await expect.poll(() => treeNames(page)).toEqual(['Texte', 'Hero', 'Grille de cartes']);

    // undo / redo from the page, the keyboard and the toolbar
    await page.getByTestId('undo').click();
    await expect.poll(() => shown(frame)).toEqual(['Hero', 'Grille de cartes', 'Texte']);
    await page.getByTestId('redo').click();
    await expect.poll(() => shown(frame)).toEqual(['Texte', 'Hero', 'Grille de cartes']);
    await page.getByTestId('root-node').click();
    await page.keyboard.press('Control+z');
    await expect.poll(() => treeNames(page)).toEqual(['Hero', 'Grille de cartes', 'Texte']);

    // Escape cancels a drag
    await waitSaved(page);
    await page.waitForTimeout(300); // the site redraws once saved
    const hero = await center(frame.locator('.hero'));
    await page.mouse.move(hero.box.x + 8, hero.box.y + 60);
    await page.mouse.down();
    await page.mouse.move(hero.x, hero.y + 40, { steps: 5 });
    await page.keyboard.press('Escape');
    await page.mouse.up();
    await expect.poll(() => treeNames(page)).toEqual(['Hero', 'Grille de cartes', 'Texte']);
    await waitSaved(page);
    // no arrow buttons any more, the keyboard alternative stays
    await expect(page.getByRole('button', { name: 'Monter' })).toHaveCount(0);
  });

  test('écrire un titre directement dans la page', async ({ page }) => {
    await login(page);
    await page.goto(editorUrl);
    await ready(page);
    const frame = site(page);
    const title = frame.locator('.hero h1');
    await expect(title).toHaveText('[Titre]');
    await title.click();
    await page.keyboard.type('Écrit sur place');
    await expect(page.locator('[data-field=title] input')).toHaveValue('Écrit sur place');
    // typing continues while the draft is saved behind
    await waitSaved(page);
    await page.keyboard.type(', sans formulaire');
    await shot(page, '45-ecrire-dans-la-page');
    await page.keyboard.press('Enter');
    await expect(title).toHaveText('Écrit sur place, sans formulaire');
    await waitSaved(page);
    // Escape restores the text
    await title.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' non');
    await page.keyboard.press('Escape');
    await expect(title).toHaveText('Écrit sur place, sans formulaire');
    await expect(page.locator('[data-field=title] input')).toHaveValue('Écrit sur place, sans formulaire');
    // a text left untouched keeps its placeholder out of the document
    const body = frame.locator('.text-block [data-epic-field=body]');
    await expect(body).toContainText('[');
    await waitSaved(page);
    await page.reload();
    await ready(page);
    await expect(title).toHaveText('Écrit sur place, sans formulaire');
  });

  test('copie, gabarit et bloc synchronisé', async ({ page, request }) => {
    await login(page);
    await page.goto(editorUrl);
    await ready(page);
    const frame = site(page);
    // cards need content before publication; keep hero only
    for (const name of ['Grille de cartes', 'Texte']) {
      await page.locator('[data-testid=block-item]', { hasText: name }).click();
      await page.keyboard.press('Delete');
      await page.getByRole('button', { name: 'Supprimer', exact: true }).last().click();
    }
    await expect.poll(() => treeNames(page)).toEqual(['Hero']);

    // layout of the whole page
    await page.getByTestId('root-node').hover();
    await page.getByTestId('save-page-blocks').click();
    await page.getByLabel('Nom', { exact: true }).fill(`Gabarit ${ts}`);
    await expect(page.locator('input[value=layout]')).toBeChecked();
    await page.getByRole('button', { name: 'Enregistrer', exact: true }).click();
    await expect(page.locator('.toast').last()).toContainText('Gabarit enregistré');

    // synchronised block, from the toolbar shown in the page
    await frame.locator('.hero').click({ position: { x: 10, y: 10 } });
    await frame.locator('[data-epic-command=save]').click();
    await page.getByLabel('Nom', { exact: true }).fill(`Bannière ${ts}`);
    await page.locator('input[value=synced]').check();
    await shot(page, '46-enregistrer-un-bloc');
    await page.getByRole('button', { name: 'Enregistrer', exact: true }).click();
    await expect(page.locator('.toast').last()).toContainText('Bloc synchronisé créé');
    await expect.poll(() => treeNames(page)).toEqual(['Bloc synchronisé']);
    await expect(frame.locator('.hero h1')).toHaveText('Écrit sur place, sans formulaire');
    await waitSaved(page);

    // the page cannot go live before its block
    await page.getByTestId('publish').click();
    await expect(page.locator('.toast').last()).toContainText('Publiez d’abord');
    await page.getByTestId('synced-panel').getByRole('link', { name: 'Modifier le bloc' }).click();
    await expect(page.getByTestId('source-bar')).toContainText('utilisé par 1 page');
    sourceUrl = page.url();
    await waitSaved(page);
    await page.getByTestId('publish').click();
    await expect(page.locator('.toast').last()).toContainText('publiée');
    await page.goto(editorUrl);
    await waitSaved(page);
    await page.getByTestId('publish').click();
    await expect(page.locator('.toast').last()).toContainText('publiée');
    const live = async (slug: string) => (await (await delivery(request, `/atelier/content?slug=${slug}`)).json()).data.content.body;
    expect((await live(path))[0].component).toBe('hero');

    // second page: the layout is empty, the synchronised block is the same
    await newPage(page, `Autre ${ts}`, `${path}-2`);
    await page.getByTestId('tab-library').click();
    await page.locator(`[data-saved="Bannière ${ts}"]`).click();
    await expect(frame.locator('.hero h1')).toHaveText('Écrit sur place, sans formulaire');
    await page.locator(`[data-saved="Gabarit ${ts}"]`).click();
    await expect(frame.locator('.hero h1')).toHaveText(['Écrit sur place, sans formulaire', '[Titre]']);
    await shot(page, '47-mes-blocs');
    // a synchronised block is not written in the page
    await frame.locator('.hero h1').first().click();
    await expect(frame.locator('[contenteditable]')).toHaveCount(0);
    await expect(frame.locator('[data-epic-overlay=toolbar]')).toContainText(`Bannière ${ts}`);
    await frame.locator('.hero h1').nth(1).click();
    await page.keyboard.type('Propre à cette page');
    await page.keyboard.press('Enter');
    await waitSaved(page);
    await page.getByTestId('publish').click();
    await expect(page.locator('.toast').last()).toContainText('publiée');

    // edit once, publish once: both pages follow, not before
    await page.goto(sourceUrl);
    await expect(page.getByTestId('source-bar')).toContainText('2 pages en ligne');
    await page.locator('[data-testid=block-item]', { hasText: 'Hero' }).click();
    await page.locator('[data-field=title] input').fill('Nouvelle bannière');
    await waitSaved(page);
    expect((await live(path))[0].fields.title).toBe('Écrit sur place, sans formulaire');
    await shot(page, '48-bloc-synchronise');
    await page.getByTestId('publish').click();
    await expect(page.locator('.toast').last()).toContainText('publiée');
    expect((await live(path))[0].fields.title).toBe('Nouvelle bannière');
    const other = await live(`${path}-2`);
    expect(other.map((b: any) => b.fields.title)).toEqual(['Nouvelle bannière', 'Propre à cette page']);

    // detach: an independent copy
    await page.goto(editorUrl);
    await waitSaved(page);
    await page.locator('[data-testid=block-item]').first().click();
    await page.getByRole('button', { name: 'Détacher' }).click();
    await expect.poll(() => treeNames(page)).toEqual(['Hero']);
    await expect(page.locator('[data-field=title] input')).toHaveValue('Nouvelle bannière');
    await waitSaved(page);
  });
});

test('déplacer une carte dans sa grille', async ({ page }) => {
  await login(page);
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const base = '/api/v1/spaces/atelier/contents';
  const headers = { 'x-csrf-token': csrfToken };
  const { id } = await (await page.request.post(base, { headers, data: { type: 'page', path: `${path}-cartes`, name: 'Cartes' } })).json();
  const cards = '0193f6c2-7a1e-7c3b-9a1e-0000000000f0';
  const add = (parent_id: string | undefined, field: string, component: string, fields: object, blockId?: string) => ({ op: 'add_block', parent_id, field, block: { component, fields, id: blockId } });
  const saved = await page.request.post(`${base}/${id}/revisions`, { headers, data: { expectedVersion: 1, operations: [
    add(undefined, 'body', 'cards', { heading: 'Offres' }, cards),
    ...['Un', 'Deux', 'Trois'].map((title) => add(cards, 'items', 'card', { title })),
  ] } });
  expect(saved.ok(), await saved.text()).toBe(true);
  await page.goto(`/s/atelier/edit/${id}`);
  await ready(page);
  const titles = site(page).locator('.card h3');
  await expect(titles).toHaveText(['Un', 'Deux', 'Trois']);
  const from = await center(titles.nth(0));
  const last = await center(site(page).locator('.card').nth(2));
  await drag(page, from, { x: last.box.x + last.box.width - 4, y: last.y });
  await expect(titles).toHaveText(['Deux', 'Trois', 'Un']);
  await waitSaved(page);
});

test('texte riche et style réglés dans la page', async ({ page, request, browserName }) => {
  await login(page);
  const slug = `${path}-riche`;
  await newPage(page, 'Riche', slug);
  const frame = site(page);
  await page.getByTestId('tab-library').click();
  await page.locator('[data-library=text]').click();
  const body = frame.locator('.text-block [data-epic-field=body]');
  await expect(body).toHaveText('[Contenu]');
  await body.locator('p').click();
  const bar = frame.locator('[data-epic-overlay=format]');
  await expect(bar).toBeVisible();
  await page.keyboard.type('Un texte important');
  for (let i = 0; i < 'important'.length; i++) await page.keyboard.press('Shift+ArrowLeft');
  await bar.getByRole('button', { name: 'Gras' }).click();
  await bar.getByRole('button', { name: 'Lien' }).click();
  await bar.getByRole('textbox').fill('/services');
  await page.keyboard.press('Enter');
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await bar.getByRole('button', { name: 'Liste à puces' }).click();
  // Firefox keeps bold on the line after a bold link
  if (browserName === 'firefox') await bar.getByRole('button', { name: 'Gras' }).click();
  await page.keyboard.type('chêne');
  await page.keyboard.press('Enter');
  await page.keyboard.type('noyer');
  await shot(page, '51-texte-riche-dans-la-page');
  await frame.locator('body').click({ position: { x: 5, y: 400 } });
  await expect(bar).toBeHidden();
  await expect(body.locator('li')).toHaveText(['chêne', 'noyer']);
  await expect(page.locator('[data-field=body] epic-richtext')).toContainText('noyer');
  await waitSaved(page);

  await page.getByTestId('tab-structure').click();
  await page.locator('[data-testid=block-item]', { hasText: 'Texte' }).click();
  const style = page.getByTestId('style-section');
  await style.locator('[data-style=background] [data-value=dark]').click();
  await style.locator('[data-style=align] [data-value=center]').click();
  await style.locator('[data-style=hideOn] [data-value=mobile]').click();
  await expect(frame.locator('.text-block')).toHaveClass(/s-bg-dark s-align-center s-hide-mobile/);
  await shot(page, '52-style-de-bloc');
  await page.locator('button[data-viewport=mobile]').click();
  await expect(frame.locator('.text-block')).toBeHidden();
  await page.locator('button[data-viewport=desktop]').click();
  await waitSaved(page);
  await page.getByTestId('publish').click();
  await expect(page.locator('.toast').last()).toContainText('publiée');
  const block = (await (await delivery(request, `/atelier/content?slug=${slug}`)).json()).data.content.body[0];
  expect(block.style).toEqual({ background: 'dark', align: 'center', hideOn: 'mobile' });
  expect(block.fields.body.content).toEqual([
    { type: 'paragraph', content: [{ type: 'text', text: 'Un texte ' }, { type: 'link', href: '/services', content: [{ type: 'text', text: 'important', marks: ['bold'] }] }] },
    { type: 'bullet_list', content: ['chêne', 'noyer'].map((text) => ({ type: 'list_item', content: [{ type: 'text', text }] })) },
  ]);
});
