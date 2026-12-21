import { expect, type Page, type APIRequestContext } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

export const creds = JSON.parse(readFileSync(process.env.EPICCMS_TEST_CREDENTIALS ?? resolve(__dirname, '../../var/demo-credentials.json'), 'utf8'));
export const SHOTS = process.env.EPICCMS_TEST_SHOTS ?? resolve(__dirname, '../../docs/recette/captures');

/** Addresses of the CMS and of its demo site (another stack: set both variables). */
export const CMS = process.env.EPICCMS_TEST_URL ?? 'http://localhost:8080';
export const SITE = process.env.EPICCMS_TEST_SITE ?? 'http://localhost:4000';

export async function login(page: Page, who: 'admin' | 'editor' | 'publisher' = 'admin') {
  await page.goto('/login');
  await page.fill('#email', creds.users[who].email);
  await page.fill('#password', creds.users[who].password);
  await page.click('button[type=submit]');
  await page.waitForURL(/\/s\/[a-z]+/);
}

export async function shot(page: Page, name: string) {
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

export async function delivery(request: APIRequestContext, path: string, token = creds.tokens.atelierDelivery) {
  return request.get(`${CMS}/delivery/v1${path}`, { headers: { Authorization: `Bearer ${token}` } });
}

export async function waitSaved(page: Page) {
  await expect(page.getByTestId('save-state')).toHaveText('Enregistré', { timeout: 15_000 });
}

export async function treeNames(page: Page) {
  return page.locator('[data-testid=block-item] .b-name').allTextContents();
}

/** Agrees, as the signed-in admin, to send the space's content to the assistant model. */
export async function enableAssistant(page: Page, slug: string) {
  const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
  const r = await page.request.put(`/api/v1/spaces/${slug}/assistant/consent`, { headers: { 'x-csrf-token': csrfToken } });
  if (!r.ok()) throw new Error(`consent: ${r.status()} ${await r.text()}`);
}
