import { test, expect } from '@playwright/test';
import { login, shot, delivery, waitSaved, treeNames, creds } from './helpers';
import { resolve } from 'node:path';

const ts = Date.now().toString(36);
const path = `/recette-${ts}`;

test.describe.serial('ADR §13 — parcours visuel complet', () => {
  let editorUrl = '';

  test('schéma créé sans redéploiement et autorisé dans la page', async ({ page }) => {
    await login(page);
    await page.goto('/s/atelier/components');
    await page.getByTestId('new-component').click();
    await page.fill('#nc-cname', `Témoignage ${ts}`);
    await page.getByRole('button', { name: 'Créer (v1)' }).click();
    await expect(page.locator('.toast').last()).toContainText('Composant créé');
    await page.getByTestId('add-field').click();
    await page.fill('#af-label', 'Citation');
    await page.selectOption('#af-type', 'textarea');
    await page.getByRole('button', { name: 'Ajouter', exact: true }).click();
    await expect(page.getByTestId('component-preview').locator('.schema-sample')).toContainText('Citation');
    await page.getByTestId('create-version').click();
    await expect(page.locator('.toast').last()).toContainText('Version 2 créée');
    await shot(page, '04-schema-builder');
    // allow it in page.body (new page version)
    await page.locator('[data-component=page]').click();
    await page.locator('.field-row[data-field=body]').click();
    await page.getByTestId('field-props').getByLabel(new RegExp(`Témoignage ${ts}`)).check();
    await page.getByTestId('analyze').click();
    await expect(page.getByTestId('compat-report')).toBeVisible();
    await page.getByTestId('create-version').click();
    await expect(page.locator('.toast').last()).toContainText('créée');
  });

  test('création de page et édition visuelle en direct', async ({ page }) => {
    await login(page);
    await page.goto('/s/atelier/contents');
    await shot(page, '02-contenus');
    await page.getByTestId('new-content').click();
    await page.selectOption('#nc-type', 'page');
    await page.fill('#nc-name', `Recette ${ts}`);
    await page.fill('#nc-path', path);
    await page.getByRole('button', { name: 'Créer le brouillon' }).click();
    await page.waitForURL(/\/edit\//);
    editorUrl = page.url();
    await expect(page.getByTestId('bridge-status')).toContainText('incrémental', { timeout: 20_000 });
    const frame = page.frameLocator('[data-testid=preview-frame]');

    // add hero, type title -> iframe updates without save
    await page.getByTestId('add-block').click();
    await page.locator('button[data-component=hero]').click();
    const t0 = Date.now();
    await page.locator('[data-field=title] input').fill('Titre E2E');
    await expect(frame.locator('.hero h1')).toHaveText('Titre E2E', { timeout: 3000 });
    const latency = Date.now() - t0;
    console.log(`edit->iframe latency (incl. Playwright overhead): ${latency} ms`);
    await waitSaved(page);

    // text + new component (schema created above)
    await page.getByTestId('root-node').click();
    await page.getByTestId('add-block').click();
    await page.locator('button[data-component=text]').click();
    const body = page.locator('[data-field=body] epic-richtext');
    const editor = body.getByRole('textbox');
    await editor.click();
    await page.keyboard.type('Un paragraphe de recette.');
    await expect(editor).toHaveText('Un paragraphe de recette.');
    await editor.locator('p').evaluate(p => {
      const text = p.firstChild!;
      window.getSelection()!.setBaseAndExtent(text, 3, text, 13);
    });
    await expect.poll(() => page.evaluate(() => getSelection()?.toString())).toBe('paragraphe');
    await body.getByRole('button', { name: 'Gras' }).click();
    await expect(editor.locator('strong')).toHaveText('paragraphe');
    await expect(frame.locator('.text-block strong')).toHaveText('paragraphe');
    await page.keyboard.press('Control+i');
    await expect(frame.locator('.text-block em')).toHaveText('paragraphe');
    await waitSaved(page);
    await page.getByTestId('root-node').click();
    await page.locator('[data-testid=block-item]', { hasText: 'Texte' }).click();
    await expect(editor.locator('strong em')).toHaveText('paragraphe');
    await shot(page, '03c-texte-riche');
    expect(await treeNames(page)).toEqual(['Hero', 'Texte']);

    // keyboard move: Alt+ArrowUp on Texte
    await page.locator('[data-testid=block-item]', { hasText: 'Texte' }).focus();
    await page.keyboard.press('Alt+ArrowUp');
    await expect.poll(() => treeNames(page)).toEqual(['Texte', 'Hero']);
    // drag & drop back
    await page.locator('[data-testid=block-item]', { hasText: 'Hero' }).dragTo(page.locator('[data-testid=block-item]', { hasText: 'Texte' }), { targetPosition: { x: 20, y: 4 } });
    await expect.poll(() => treeNames(page)).toEqual(['Hero', 'Texte']);
    await waitSaved(page);

    // selection from the site -> tree
    await frame.locator('.hero h1').click();
    await expect(page.locator('[data-testid=block-item].selected')).toContainText('Hero');
    await shot(page, '03-editeur-visuel');

    // image upload from the inspector picker
    await page.getByTestId('pick-asset').click();
    await page.getByTestId('picker-upload').setInputFiles(resolve(__dirname, '../fixtures/sample-photo.png'));
    await expect(frame.locator('.hero img.hero-img')).toBeVisible({ timeout: 20_000 });
    await waitSaved(page);

    // viewports
    await page.locator('button[data-viewport=mobile]').click();
    await expect(page.locator('.device')).toHaveAttribute('data-viewport', 'mobile');
    await shot(page, '03b-editeur-mobile');
    await page.locator('button[data-viewport=desktop]').click();
  });

  test('versions, publication, invariance du publié, restauration, dépublication', async ({ page, request }) => {
    await login(page);
    await page.goto(editorUrl);
    await waitSaved(page);
    const schedule = page.getByTestId('schedule');
    await schedule.click();
    const date = await page.evaluate(() => {
      const d = new Date(Date.now() + 86400000);
      return new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
    });
    await page.getByLabel('Date et heure locales').fill(date);
    await shot(page, '03d-programmation');
    await page.getByRole('button', { name: 'Confirmer la programmation' }).click();
    await expect(schedule).toHaveText('Programmée');
    expect((await delivery(request, `/atelier/content?slug=${path}`)).status()).toBe(404);
    await page.reload();
    await waitSaved(page);
    await expect(schedule).toHaveText('Programmée');
    await schedule.click();
    await expect(page.getByRole('dialog')).toContainText(date.replace('T', ' '));
    await page.getByRole('button', { name: 'Annuler la programmation' }).click();
    await expect(schedule).toHaveText('Programmer');
    await page.getByTestId('publish').click();
    await expect(page.locator('.toast').last()).toContainText('publiée');
    let res = await delivery(request, `/atelier/content?slug=${path}`);
    expect(res.status()).toBe(200);
    expect((await res.json()).data.content.body[0].fields.title).toBe('Titre E2E');
    const publishedRev = (await (await delivery(request, `/atelier/content?slug=${path}`)).json()).data.revision;

    // modify the draft: published content unchanged
    await page.locator('[data-testid=block-item]', { hasText: 'Hero' }).click();
    await page.locator('[data-field=title] input').fill('Titre modifié');
    await waitSaved(page);
    res = await delivery(request, `/atelier/content?slug=${path}`);
    expect((await res.json()).data.content.body[0].fields.title).toBe('Titre E2E');

    // compare and restore
    await page.locator('button[data-mode=history]').click();
    const rows = page.getByTestId('revisions').locator('tbody tr');
    await rows.nth(0).getByRole('button', { name: 'Comparer' }).click();
    await rows.nth(1).getByRole('button', { name: 'Comparer' }).click();
    await expect(page.getByTestId('diff')).toContainText('Titre modifié');
    await shot(page, '05-historique-diff');
    await page.getByTestId('revisions').locator('tr', { hasText: 'publiée' }).getByRole('button', { name: 'Restaurer' }).click();
    await expect(page.locator('.toast').last()).toContainText('restaurée');
    await page.locator('button[data-mode=visual]').click();
    await page.locator('[data-testid=block-item]', { hasText: 'Hero' }).click();
    await expect(page.locator('[data-field=title] input')).toHaveValue('Titre E2E');
    expect(publishedRev).toBeGreaterThan(0);

    // unpublish
    await page.getByRole('button', { name: 'Dépublier' }).click();
    await expect(page.locator('.toast').last()).toContainText('dépublié');
    res = await delivery(request, `/atelier/content?slug=${path}`);
    expect(res.status()).toBe(404);
  });

  test('conflit de version détecté et résolu', async ({ browser }) => {
    const a = await browser.newPage();
    const b = await browser.newPage();
    await login(a);
    await login(b);
    await a.goto(editorUrl);
    await b.goto(editorUrl);
    await waitSaved(a);
    await waitSaved(b);
    await a.locator('[data-field=title] input').fill('Version A');
    await waitSaved(a);
    await b.locator('[data-field=title] input').fill('Version B');
    await expect(b.getByTestId('conflict-banner')).toBeVisible({ timeout: 15_000 });
    await shot(b, '06-conflit');
    await b.getByRole('button', { name: 'Recharger la version serveur' }).click();
    await expect(b.getByTestId('conflict-banner')).toBeHidden();
    await expect(b.locator('[data-field=title] input')).toHaveValue('Version A');
    await a.close();
    await b.close();
  });

  test('mode formulaire sans aperçu', async ({ page }) => {
    await login(page);
    await page.goto(editorUrl);
    await page.locator('button[data-mode=form]').click();
    await expect(page.getByTestId('stage')).toHaveCount(0);
    await page.locator('[data-field=title] input').fill('Titre formulaire');
    await waitSaved(page);
  });
});
