import { test, expect, type Page } from '@playwright/test';
import { login, waitSaved } from './helpers';

// Framework examples (F6): published rendering through the Delivery API and live preview
// in the real editor. Started by playwright.config.ts (see examples/*/README.md).
const EXAMPLES = [
  { name: 'Next.js', origin: 'http://localhost:4200', incremental: true },
  { name: 'Nuxt', origin: 'http://localhost:4300', incremental: true },
  { name: 'Astro', origin: 'http://localhost:4400', incremental: false },
  { name: 'Symfony/Twig', origin: 'http://localhost:4500', incremental: false },
];
const root = '/api/v1/spaces/atelier';
let original: { previewUrl: string | null; previewOrigins: string[] };

async function patchSpace(page: Page, data: object) {
  const csrf = await page.evaluate(async () => (await (await fetch('/api/v1/auth/session')).json()).csrfToken);
  const res = await page.request.patch(root, { data, headers: { 'x-csrf-token': csrf } });
  expect(res.ok()).toBe(true);
}

test.describe.serial('Exemples de frameworks', () => {
  test.beforeAll(async ({ browser }) => {
    const page = await browser.newPage();
    await login(page);
    original = await (await page.request.get(root)).json();
    const origins = [...new Set([...original.previewOrigins, ...EXAMPLES.map((e) => e.origin)])];
    await patchSpace(page, { previewOrigins: origins });
    // The admin CSP (frame-src) lists the preview origins and is cached for 30 s.
    await expect.poll(async () => (await page.request.get('/login')).headers()['content-security-policy'],
      { timeout: 45_000, intervals: [2_000] }).toContain('http://localhost:4500');
    await page.close();
  });

  test.afterAll(async ({ browser }) => {
    const page = await browser.newPage();
    await login(page);
    await patchSpace(page, { previewUrl: original.previewUrl, previewOrigins: original.previewOrigins });
    await page.close();
  });

  for (const ex of EXAMPLES) {
    test(`Exemple ${ex.name} : pages publiées et aperçu dans l’éditeur`, async ({ page, request }) => {
      await page.goto(`${ex.origin}/`);
      await expect(page.locator('.hero h1')).toHaveText('Des solutions sur mesure');
      await expect(page.locator('[data-epic-component=faq_item]').first()).toBeAttached();
      expect((await request.get(`${ex.origin}/services`)).status()).toBe(200);
      expect((await request.get(`${ex.origin}/nexiste-pas`)).status()).toBe(404);

      await login(page);
      await patchSpace(page, { previewUrl: ex.origin });
      const csrf = await page.evaluate(async () => (await (await fetch('/api/v1/auth/session')).json()).csrfToken);
      const stamp = Date.now();
      const created = await (await page.request.post(`${root}/contents`, {
        data: { type: 'page', name: `Exemple ${ex.name} ${stamp}`, path: `/exemple-${stamp}` },
        headers: { 'x-csrf-token': csrf },
      })).json();
      try {
        await page.goto(`/s/atelier/edit/${created.id}`);
        await expect(page.getByTestId('bridge-status')).toContainText(ex.incremental ? 'incrémental' : 'rechargement', { timeout: 30_000 });
        const frame = page.frameLocator('[data-testid=preview-frame]');
        await page.getByTestId('add-block').click();
        await page.locator('button[data-component=hero]').click();
        await page.locator('[data-field=title] input').fill(`Titre ${ex.name}`);
        // Incremental sites update before the save; the others render the saved draft.
        if (ex.incremental) await expect(frame.locator('.hero h1')).toHaveText(`Titre ${ex.name}`, { timeout: 5_000 });
        await waitSaved(page);
        await expect(frame.locator('.hero h1')).toHaveText(`Titre ${ex.name}`, { timeout: 10_000 });
        // Clicking a block in the site selects it in the editor.
        await page.getByTestId('root-node').click();
        await frame.locator('[data-epic-component=hero] h1').click();
        await expect(page.locator('[data-field=title] input')).toHaveValue(`Titre ${ex.name}`);
      } finally {
        await page.request.patch(`${root}/contents/${created.id}`, { data: { archived: true }, headers: { 'x-csrf-token': csrf } });
      }
    });
  }

  test('Les quatre exemples appliquent uniquement le thème publié', async ({ page }) => {
    test.skip(process.env.EPICCMS_TEST_THEME !== '1', 'Requires a fresh disposable atelier space');
    await login(page);
    const { csrfToken } = await (await page.request.get('/api/v1/auth/session')).json();
    const headers = { 'x-csrf-token': csrfToken };
    const created = await page.request.post(`${root}/contents`, {
      headers, data: { type: 'site_theme', path: '/globals/theme', name: 'Thème de recette',
        fields: { mood: 'dark', accent: '#aabbcc', shape: 'sharp', headings: 'italic', motion: 'none' } },
    });
    expect(created.ok(), await created.text()).toBe(true);
    const { id, version } = await created.json();
    const url = `${root}/contents/${id}`;
    let published = false;
    try {
      for (const { origin } of EXAMPLES) {
        await page.goto(origin);
        await expect(page.locator('html')).not.toHaveClass(/epic-theme/);
      }
      const publish = await page.request.post(`${url}/publish`, { headers, data: { revision: version } });
      published = publish.ok();
      expect(published, await publish.text()).toBe(true);
      for (const { origin } of EXAMPLES) {
        await page.goto(origin);
        await expect(page.locator('html')).toHaveClass(/t-mood-dark/);
        await expect(page.locator('.hero h1')).toHaveCSS('font-style', 'italic');
        await expect(page.locator('.hero')).toHaveCSS('border-radius', '0px');
        await expect(page.locator('html')).toHaveCSS('--t-accent', '#aabbcc');
        expect((await page.request.get(`${origin}/globals/theme`)).status()).toBe(404);
        await page.goto(`${origin}/?epic_preview=1`);
        await expect(page.locator('html')).toHaveClass(/t-motion-none/);
      }
    } finally {
      if (published) expect((await page.request.post(`${url}/unpublish`, { headers, data: {} })).ok()).toBe(true);
      expect((await page.request.patch(url, { headers, data: { archived: true } })).ok()).toBe(true);
    }
  });
});
test('Un thème sans animations immobilise le bandeau et masque les copies', async ({page}) => {
  await page.setContent('<html class="epic-theme t-motion-none"><body><div class="marquee-track"><span class="marquee-item">Accueil</span><span class="marquee-item" aria-hidden="true">Accueil</span></div></body></html>');
  await page.addStyleTag({path:'examples/demo-site/blocks.css'});
  await page.addStyleTag({path:'examples/demo-site/theme.css'});
  await expect(page.locator('.marquee-track')).toHaveCSS('animation-name','none');
  await expect(page.locator('.marquee-item:visible')).toHaveCount(1);
});
