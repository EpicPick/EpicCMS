// Demo site entry: public mode (Delivery API) or preview mode (Preview Bridge).
import { renderFooter, renderPage, renderHeader, applyTheme, el } from '/render.js';
import { renderers } from '/render-core.js';

async function loadConfig() {
  try {
    return (await import('/config.local.js')).default;
  } catch {
    return (await import('/config.example.js')).default;
  }
}

const config = await loadConfig();
const app = document.getElementById('app');
const footer = document.getElementById('footer');
const params = new URLSearchParams(location.search);
const locale = params.get('locale') || 'fr-FR';
document.documentElement.lang = locale.slice(0, 2);

async function delivery(path) {
  const res = await fetch(`${config.cms}/delivery/v1/${config.space}${path}`, { headers: { Authorization: `Bearer ${config.deliveryToken}` } });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`Delivery API: ${res.status}`);
  return (await res.json()).data;
}

function notFound() {
  app.replaceChildren(el('section', { class: 'text-block' }, el('h1', {}, 'Page introuvable'), el('p', {}, "Cette page n'existe pas ou n'est pas publiée.")));
}

async function publicMode() {
  try {
    const [page, foot, head, theme] = await Promise.all([
      delivery(`/content?slug=${encodeURIComponent(location.pathname)}&locale=${locale}`),
      delivery(`/content?slug=/globals/footer&locale=${locale}`),
      delivery(`/content?slug=/globals/header&locale=${locale}`),
      delivery(`/content?slug=/globals/theme&locale=${locale}`),
    ]);
    applyTheme(theme);
    if (!page) return notFound();
    page.forms = { base: `${config.cms}/delivery/v1/${config.space}/forms/${page.id}/`, query: `?locale=${page.locale}` };
    page.experiments = `${config.cms}/delivery/v1/${config.space}/experiments/`;
    import(`${config.cms}/sdk/forms.js`).then(({ enhanceForms }) => enhanceForms(app)).catch(() => {});
    renderPage(app, page);
    if (app.querySelector('[data-epic-experiment]')) import(`${config.cms}/sdk/ab.js`).then(({ runExperiments }) => runExperiments(app)).catch(() => {});
    renderHeader(document.querySelector('.site-header'), head);
    renderFooter(footer, foot);
  } catch (e) {
    app.replaceChildren(el('section', { class: 'text-block error' }, el('h1', {}, 'Erreur'), el('p', {}, String(e.message || e))));
  }
}

async function previewMode() {
  const { createEpicCMS } = await import(`${config.cms}/sdk/preview-bridge.js`);
  // site_theme is not a block: declaring it tells Epic this site applies /globals/theme.
  const site = createEpicCMS({space:config.space, components:{...renderers, site_theme: applyTheme}});
  let refs = { contents: {}, assets: {} };
  let page = null;
  let navigate;
  window.addEventListener('click', event => {
    const link = event.target.closest?.('a[href]');
    if (!navigate || !link) return;
    const url = new URL(link.href);
    if (url.origin !== location.origin) return;
    event.preventDefault();
    event.stopPropagation();
    navigate(url.pathname);
  }, true);
  const bridge = site.preview({
    cmsOrigin: config.cms,
    incremental: true,
    framework: 'vanilla-js',
    async onInit(ctx) {
      const draft = await ctx.fetchDraft();
      if (draft.campaign) {
        const get = async path => {
          const query = new URLSearchParams({ slug: path, locale: ctx.locale });
          const response = await fetch(`${config.cms}/preview/v1/${config.space}/content?${query}`, {
            headers: { Authorization: `Bearer ${ctx.token}` }, cache: 'no-store', credentials: 'omit',
          });
          return response.ok ? (await response.json()).data : null;
        };
        const [head, foot, theme] = await Promise.all(['/globals/header', '/globals/footer', '/globals/theme'].map(get));
        applyTheme(theme);
        renderHeader(document.querySelector('.site-header'), head);
        renderFooter(footer, foot);
        let sequence = 0;
        if (ctx.navigateSite) navigate = async path => {
          const request = ++sequence;
          const next = await get(path).catch(() => null);
          if (request !== sequence) return;
          if (!next) return notFound();
          page = next;
          refs = page.references;
          renderPage(app, page);
          window.scrollTo(0, 0);
        };
      }
      page = draft.data;
      refs = page.references;
      renderPage(app, page);
      document.documentElement.setAttribute('data-preview-revision', String(ctx.revision));
    },
    async onContentUpdated(doc, payload, ctx) {
      page = { ...page, content: doc.fields, seo: doc.seo };
      const missing = renderPage(app, { ...page, references: refs });
      // assets picked in the editor are resolved (signed URLs) once the draft is saved
      if (payload.saved && missing.length) {
        const draft = await ctx.fetchDraft();
        refs = draft.data.references;
        renderPage(app, { ...page, references: refs });
      }
      document.documentElement.setAttribute('data-preview-revision', String(payload.revision));
    },
  });
  if (!bridge) return publicMode();
  window.__epicBridge = bridge;
  app.replaceChildren(el('p', { class: 'loading' }, 'Connexion à l’éditeur…'));
  footer.replaceChildren(el('p', { class: 'muted small' }, 'Mode aperçu EpicCMS'));
}

if (params.has('epic_preview') && window.parent !== window) previewMode();
else publicMode();
