const cms = new URL(process.env.EPICCMS_URL ?? 'http://localhost:8080').origin;

export default defineNuxtConfig({
  compatibilityDate: '2026-12-01',
  telemetry: false,
  devtools: { enabled: false },
  css: ['~/styles.css'],
  app: { head: { title: 'Atelier — exemple Nuxt', htmlAttrs: { lang: 'fr' } } },
  runtimeConfig: {
    // Private: server only. Overridden by NUXT_EPICCMS_* environment variables.
    epiccms: { url: cms, space: 'atelier', deliveryToken: '', locale: 'fr-FR' },
    public: { epiccms: { url: cms, space: 'atelier' } },
  },
  routeRules: {
    // The EpicCMS editor embeds the site in an iframe for the preview.
    '/**': { headers: { 'content-security-policy': `frame-ancestors 'self' ${cms}`, 'x-content-type-options': 'nosniff' } },
  },
});
