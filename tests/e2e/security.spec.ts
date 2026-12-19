import { test, expect } from '@playwright/test';
import { login, creds } from './helpers';

test('messages forgés rejetés des deux côtés du protocole', async ({ page }) => {
  await login(page);
  await page.goto(`/s/atelier/edit/${creds.contents.home}?locale=fr-FR`);
  await expect(page.getByTestId('bridge-status')).toBeVisible({ timeout: 20_000 });
  const before = Number(await page.getByTestId('stage').getAttribute('data-rejected-messages'));
  // forged from the admin origin itself (not the preview origin)
  await page.evaluate(() => window.postMessage({ protocol: 'epiccms.preview', version: 1, sessionId: 'forged', type: 'block_selected', payload: { blockId: '00000000-0000-0000-0000-000000000000' } }, '*'));
  await expect.poll(async () => Number(await page.getByTestId('stage').getAttribute('data-rejected-messages'))).toBeGreaterThan(before);
  await expect(page.locator('[data-testid=block-item].selected')).toHaveCount(0);
  // forged inside the site: origin is the site, not the CMS -> rejected by the bridge
  const frame = page.frames().find((f) => f.url().includes(':4000'))!;
  const rejected = await frame.evaluate(async () => {
    const bridge = (window as any).__epicBridge;
    window.postMessage({ protocol: 'epiccms.preview', version: 1, sessionId: bridge.sessionId, type: 'select_block', payload: { blockId: 'x' } }, '*');
    await new Promise((r) => setTimeout(r, 200));
    return bridge.rejected;
  });
  expect(rejected).toBeGreaterThan(0);
});

test('en-têtes de sécurité de l’administration', async ({ request }) => {
  const r = await request.get('/login');
  const csp = r.headers()['content-security-policy'];
  expect(csp).toContain("frame-ancestors 'none'");
  expect(csp?.split(';').find(d => d.trim().startsWith('frame-src '))?.trim().split(/\s+/))
    .toContain('http://localhost:4000');
  expect(csp).not.toContain("script-src 'self' 'unsafe-inline'");
  expect(r.headers()['x-frame-options']).toBe('DENY');
});

test('identifiants invalides refusés', async ({ page }) => {
  await page.goto('/login');
  await page.fill('#email', creds.users.admin.email);
  await page.fill('#password', 'mauvais-mot-de-passe');
  await page.click('button[type=submit]');
  await expect(page.getByRole('alert')).toContainText('incorrect');
});

test('éditeur : pas de publication, espace étranger invisible', async ({ page }) => {
  await login(page, 'editor');
  const spaces = await page.locator('.space-switch option').allTextContents();
  expect(spaces).toEqual(['Atelier Lumen']);
  await page.goto(`/s/atelier/edit/${creds.contents.services}?locale=fr-FR`);
  await expect(page.getByRole('button', { name: 'Demander la publication' })).toBeVisible();
  await expect(page.getByTestId('publish')).toHaveCount(0);
  await page.goto('/s/studio');
  await expect(page.getByText('Espace introuvable')).toBeVisible();
});
