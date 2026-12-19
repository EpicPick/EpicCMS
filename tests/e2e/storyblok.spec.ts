import { test, expect } from '@playwright/test';
import { login, shot } from './helpers';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

test('Storyblok : simulation, correspondances, création et réimport', async ({page}) => {
  const data = JSON.parse(readFileSync(resolve(__dirname,'../fixtures/storyblok.json'),'utf8'));
  const suffix = Date.now().toString(36);
  const ids = new Map(data.stories.map((s: {uuid:string}) => [s.uuid,crypto.randomUUID()]));
  for (const story of data.stories) {
    story.uuid = ids.get(story.uuid);
    story.full_slug += '-' + suffix;
    if (story.content.next) story.content.next.id = ids.get(story.content.next.id);
  }
  await login(page);
  await page.goto('/s/atelier/settings');
  await page.getByRole('tab',{name:'Import Storyblok'}).click();
  await page.getByLabel('Export Storyblok').setInputFiles({
    name:'storyblok.json', mimeType:'application/json', buffer:Buffer.from(JSON.stringify(data))
  });
  const analyze = page.getByRole('button',{name:'Analyser le fichier'});
  const apply = page.getByRole('button',{name:'Importer les brouillons'});
  await analyze.click();
  await expect(page.getByTestId('import-summary')).toContainText('2 brouillon(s)');
  await expect(page.getByTestId('storyblok-import')).toContainText('badge');
  await page.getByLabel('Clé cible pour landing').fill('landing_' + suffix);
  await expect(apply).toHaveCount(0);
  await page.getByRole('button',{name:'Relancer la simulation'}).click();
  await expect(apply).toBeEnabled();
  await shot(page,'13-import-storyblok');
  await apply.click();
  await expect(page.getByText('Import terminé')).toBeVisible();
  await analyze.click();
  await expect(page.getByTestId('import-summary')).toContainText('2 déjà importé(s)');
  await expect(apply).toBeDisabled();
});
