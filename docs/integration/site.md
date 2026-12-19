# Intégrer un site

1. **Lecture publiée** : `GET /delivery/v1/{space}/content?slug=/chemin&locale=fr-FR` avec un jeton
   delivery (`Authorization: Bearer ecms_dlv_…`). ETag/304, `fallback=none|chain`, `resolve=0..2`.
   Les médias sont dans `data.references.assets` (URL publiques si publiés).
2. **Aperçu** : configurer l'URL d'aperçu et les origines dans Paramètres → Aperçu ; autoriser
   l'iframe (`Content-Security-Policy: frame-ancestors <origine du CMS>`).
3. Marquer les blocs : `data-epic-block-id="<id>"` (optionnel `data-epic-component`, `data-epic-field`).
4. Charger le bridge : `import { createBridge } from '<CMS>/sdk/preview-bridge.js'` ;
   `onInit(ctx)` → `ctx.fetchDraft()` (Preview API, jeton transmis par postMessage, jamais dans l'URL) ;
   `onContentUpdated(doc)` pour le rendu incrémental, ou `incremental:false` + re-rendu après `saved:true`.
5. Exemples : `examples/demo-site` (JS natif, incrémental), `examples/demo-ssr` (Node SSR, rechargement contrôlé).
