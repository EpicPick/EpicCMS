import { expect, test } from '@playwright/test';
import { login } from './helpers';

test('Fédération : lien OIDC et autorisation OAuth sans secret local (fournisseurs simulés)', async ({page}) => {
  await page.route('**/api/v1/auth/providers', route => route.fulfill({ json: { oidc: true, mcpOAuth: true } }));
  await page.goto('/login');
  await expect(page.getByRole('link', {name:'Connexion avec mon organisation'}))
    .toHaveAttribute('href','/api/v1/auth/oidc/start');
  await login(page);
  await page.goto('/s/atelier/settings');
  await page.getByRole('tab', {name:'Jetons API'}).click();
  await page.getByTestId('new-token').click();
  await page.getByText('MCP (agents)').click();
  await page.locator('#tok-name').fill('Poste de rédaction');
  await page.getByLabel('Autoriser un client OAuth 2.1').check();
  await page.getByLabel('Client ID').fill('desk');
  await page.getByLabel('Sujet (sub)').fill('alice');
  await page.route('**/api/v1/spaces/atelier/tokens', route => route.request().method() === 'POST'
    ? route.fulfill({status: 201, json: {secret:'', token: {id:crypto.randomUUID(), kind:'mcp',
      name:'Poste de rédaction', prefix:'OAuth 2.1', scopes:['content:read'], createdAt:new Date().toISOString()}}})
    : route.continue());
  const pending = page.waitForRequest(r => r.method() === 'POST' && r.url().endsWith('/tokens'));
  await page.getByRole('button',{name:'Créer',exact:true}).click();
  expect((await pending).postDataJSON().oauth).toEqual({clientId:'desk',subject:'alice'});
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByTestId('token-secret')).toHaveCount(0);
});
