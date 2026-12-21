import { expect, test } from '@playwright/test';
import { login } from './helpers';

for (const [platform, space, prefix, origin] of [
  ['Shopware', 'boutique', '/promo/', process.env.EPICCMS_TEST_SHOPWARE_URL],
  ['PrestaShop', 'presta', '/campagnes/', process.env.EPICCMS_TEST_PRESTA_URL],
] as const) {
  test(`${platform} : publier et annuler deux pages de campagne`, async ({ page }) => {
    test.skip(!origin, 'Nécessite le banc boutique et ses webhooks.');
    test.setTimeout(240_000);
    await login(page);
    const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
    const api = async (method: string, path: string, data?: object) => {
      const res = await page.request.fetch(`/api/v1/spaces/${space}${path}`, {
        method, data, headers: { 'x-csrf-token': csrfToken },
      });
      expect(res.ok(), `${method} ${path}: ${res.status()}`).toBeTruthy();
      return res.status() === 204 ? null : res.json();
    };
    const key = Date.now().toString(36);
    const campaign = await api('POST', '/campaigns', { name: `Recette ${key}` });
    const base = `/campaigns/${campaign.id}`;
    const pages: { id: string; path: string }[] = [];
    const check = async (title: string) => {
      for (const { path } of pages) {
        await expect(async () => {
          await page.goto(origin + path);
          await expect(page.locator('epic-region .hero h1').first()).toHaveText(title, { timeout: 2000 });
        }).toPass({ timeout: 30_000, intervals: [1000, 2000] });
      }
    };
    let live = false;
    try {
      for (const suffix of ['a', 'b']) {
        const path = `${prefix}lot-${key}-${suffix}`;
        const { id } = await api('POST', '/contents', { name: `Page ${suffix}`, type: 'page', path });
        pages.push({ id, path });
        const saved = await api('POST', `/contents/${id}/revisions`, {
          expectedVersion: 1, operations: [{ op: 'add_block', field: 'body',
            block: { component: 'hero', fields: { title: `Avant ${key}`, variant: 'light' } } }],
        });
        await api('POST', `/contents/${id}/publish`, { revision: saved.version });
        await api('PUT', `${base}/items`, { contentId: id });
        saved.document.fields.body[0].fields.title = `Pendant ${key}`;
        await api('POST', `/contents/${id}/revisions?campaignId=${campaign.id}`, {
          expectedVersion: saved.version, document: saved.document,
        });
      }
      await check(`Avant ${key}`);
      await api('POST', `${base}/publish`, {});
      live = true;
      await check(`Pendant ${key}`);
      await api('POST', `${base}/stop`, {});
      live = false;
      await check(`Avant ${key}`);
    } finally {
      if (live) await api('POST', `${base}/stop`, {});
      await api('DELETE', base);
      for (const { id } of pages) {
        if ((await api('GET', `/contents/${id}`)).publishedVersion)
          await api('POST', `/contents/${id}/unpublish`, {});
        await api('PATCH', `/contents/${id}`, { archived: true });
      }
    }
  });
}
