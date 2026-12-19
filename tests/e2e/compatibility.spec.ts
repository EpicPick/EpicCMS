import { test, expect } from '@playwright/test';
import { login, creds } from './helpers';

test('Compatibilité : détecter le SDK, filtrer les blocs et signaler un brouillon incompatible',async ({page})=>{
  await login(page);
  const root='/api/v1/spaces/atelier';
  const space=await (await page.request.get(root)).json();
  const settings=async()=>{
    await page.goto('/s/atelier/settings');
    await page.locator('[data-tab=preview]').click();
  };
  await settings();
  const card=page.getByTestId('site-compatibility');
  const save=async (text:string)=>{
    await card.locator('textarea').fill(text);
    const saved=page.waitForResponse(r=>r.url().endsWith(root) && r.request().method()==='PATCH');
    await card.getByText('Appliquer la déclaration').click();
    expect((await saved).ok()).toBe(true);
    await expect(page.locator('.toast').last()).toContainText('Paramètres enregistrés');
  };
  try {
    await card.getByText('Détecter les blocs du site').click();
    await expect(card).toContainText('blocs détectés',{timeout:10000});
    expect(JSON.parse(await card.locator('textarea').inputValue()).hero).toEqual([1]);
    await save('{"hero":[2],"text":[1]}');
    await expect(card).toContainText('Version incompatible');
    await expect(card).toContainText('Absent du site');
    await card.getByText('Voir les brouillons concernés').click();
    await expect(card.locator(`a[href*="${creds.contents.home}"]`).first()).toBeVisible();
    await page.goto(`/s/atelier/edit/${creds.contents.home}`);
    await expect(page.getByTestId('bridge-status')).toContainText('incrémental');
    await expect(page.getByTestId('site-check')).toContainText('hero v1');
    await expect(page.getByTestId('publish')).toBeDisabled();
    await page.getByTestId('add-block').click();
    await expect(page.locator('button[data-component=text]')).toBeVisible();
    await expect(page.locator('button[data-component=hero]')).toHaveCount(0);
  } finally {
    await settings();
    await save(space.siteBlocks ? JSON.stringify(space.siteBlocks) : '');
  }
});
