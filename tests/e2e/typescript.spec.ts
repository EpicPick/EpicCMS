import { test, expect } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { login } from './helpers';

test('Composants : télécharger les types TypeScript du site', async ({ page }) => {
  await login(page);
  await page.goto('/s/atelier/components');
  const download = page.waitForEvent('download');
  await page.getByTestId('download-types').click();
  const file = await download;
  expect(file.suggestedFilename()).toBe('epiccms-atelier.ts');
  const source = await readFile(await file.path(), 'utf8');
  expect(source).toContain('schemas of space "atelier"');
  expect(source).toContain('export type EpicNestedBlock =');
  expect(source).toMatch(/export type HeroBlock = EpicBlock<"hero", \d+, HeroFields>;/);
  expect(source).toContain('export interface EpicContentTypes {');
});
