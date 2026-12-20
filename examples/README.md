# Exemples d’intégration

Aucun framework n’est imposé : chaque exemple lit la Delivery API, affiche l’aperçu de
l’éditeur et rend les mêmes blocs du kit (`hero`, `text`, `cards`/`card`, `faq`/`faq_item`).
Les autres blocs sont ignorés ; EpicCMS refuse leur publication si le site déclare ses blocs
([compatibilité](../docs/integration/site.md#déclarer-les-blocs-pris-en-charge)).

| Exemple | Rendu | Aperçu | Port |
|---|---|---|---|
| [demo-site](demo-site) | JS natif dans le navigateur | incrémental | 4000 |
| [demo-ssr](demo-ssr) | Node.js sans dépendance | rechargement | 4100 |
| [next](next) | Next.js (React, App Router) | incrémental | 4200 |
| [nuxt](nuxt) | Nuxt (Vue) | incrémental | 4300 |
| [astro](astro) | Astro, rendu serveur | rechargement | 4400 |
| [symfony](symfony) | Symfony / Twig (PHP 8.4) | rechargement | 4500 |

**Incrémental** : le site re-rend chaque frappe depuis l’instantané envoyé par l’éditeur.
**Rechargement** : après chaque sauvegarde, le serveur du site rend à nouveau le brouillon
avec le jeton d’aperçu, transmis en en-tête et jamais dans l’URL.

## Principes communs

- Le jeton de distribution (`ecms_dlv_…`, lecture seule) reste côté serveur.
- Le SDK d’aperçu est chargé depuis le CMS (`<CMS>/sdk/preview-bridge.js`) : aucune
  dépendance npm, toujours à la version de l’éditeur.
- Les blocs portent `data-epic-block-id` : un clic dans l’aperçu sélectionne le bloc.
- Le texte riche est rendu élément par élément, jamais injecté en HTML.
- Les exemples TypeScript utilisent les [types générés](../docs/integration/site.md#types-typescript)
  (`npm run types` les régénère depuis l’espace).
- `Content-Security-Policy: frame-ancestors 'self' <CMS>` autorise l’iframe de l’éditeur.

## Appliquer le thème du site

Next.js, Nuxt, Astro et Symfony annoncent `site_theme: [1]` au bridge. Pour
activer le thème, installer le kit de départ et publier un global **Thème du site**
à `/globals/theme` dans la langue configurée. Recharger la page ou l’iframe.
L’aperçu d’une page utilise le thème publié, même quand son contenu est en brouillon.
Sans thème publié, les styles propres à l’exemple restent actifs. Le global ne
devient pas une page navigable.

Les quatre exemples lisent le global côté serveur avec le jeton Delivery. Les trois
exemples TypeScript produisent les classes et variables CSS au rendu serveur.
Symfony les applique dans le navigateur à partir des champs échappés par Twig.
Les couleurs hexadécimales et les options sont contrôlées par
[`theme.js`](demo-site/theme.js). Les styles communs de
[`framework-theme.css`](framework-theme.css) complètent ceux de la démo.
Conserver ces fichiers partagés en copiant un exemple hors du dépôt.

Docker Compose monte les trois fichiers requis par Symfony. Pour exécuter PHP
directement, depuis `examples/symfony`, copier `../framework-theme.css` dans
`public/` et `../demo-site/theme.js` et `../demo-site/theme.css` dans `public/demo-site/`.

## Brancher un exemple sur l’éditeur

1. `epiccms seed-demo` affiche le jeton de distribution de l’espace `atelier`
   (aussi dans `var/demo-credentials.json`).
2. Dans **Paramètres → Aperçu**, renseignez l’URL de l’exemple (par exemple
   `http://localhost:4200`) et ajoutez son origine aux origines autorisées. La politique
   de sécurité de l’administration prend la nouvelle origine en compte sous 30 secondes.
3. Ouvrez une page dans l’éditeur.

La recette `tests/e2e/examples.spec.ts` vérifie les quatre exemples de frameworks (pages
publiées, 404, aperçu dans l’éditeur et sélection d’un bloc). Sur une base de recette
neuve, `EPICCMS_TEST_THEME=1` ajoute un cycle de création, publication, retrait et
archivage du thème dans `atelier`. Ce test réserve le chemin `/globals/theme`.
