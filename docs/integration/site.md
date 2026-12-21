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
5. Avec le pont 0.3, l’équipe [construit la page dans l’aperçu](../api/blocks.md) : glisser-déposer
   des éléments `data-epic-block-id`, et saisie sur place des éléments `data-epic-field` qui
   affichent exactement un champ texte. Rien à coder de plus. Les blocs synchronisés arrivent
   déjà remplacés par leur contenu.
6. Pour les [tests A/B](../api/experiments.md#côté-site), appelez `runExperiments` après le rendu.
7. Exemples : `examples/demo-site` (JS natif, incrémental), `examples/demo-ssr` (Node SSR, rechargement contrôlé),
   et des intégrations [Next.js, Nuxt, Astro et Symfony/Twig](../../examples/README.md).

## Rendu HTML prêt à insérer (régions)

Pour une plateforme qui ne veut pas réécrire les blocs (boutique, CMS existant), le CMS
rend un contenu publié en HTML : `GET /delivery/v1/{space}/render?slug=/chemin` avec le
jeton de distribution, côté serveur uniquement ([ADR-010](../adr/ADR-010-commerce-regions.md)).

- Réponse `text/html` : un élément `<epic-region>` avec une racine fantôme déclarative et
  la feuille `<CMS>/sdk/epic-region.css`. Les styles de la page et ceux du kit restent
  séparés ; les variables `--accent`, `--ink` et `--paper` posées sur `epic-region` sont
  prises en compte.
- Paramètres : `locale`, `fallback`, `field` (champ de blocs, `body` par défaut),
  `theme=0` (ignorer `/globals/theme`), `shadow=0` (balisage simple à styler soi-même).
- ETag/304 et cache public court, comme le JSON. Un brouillon n’est jamais rendu.
- Charger `<script type="module" src="<CMS>/sdk/epic-region.js">` une fois par page :
  il prend en charge l’aperçu dans l’éditeur et les navigateurs sans racine fantôme
  déclarative.
- Les blocs « Produit » exposent un emplacement `product-<bloc>` que la boutique remplit
  avec sa vignette. Voir le [plugin Shopware](shopware.md).

Le rendu serveur reproduit `examples/demo-site/render-core.js` ; la CI compare les deux
(`node crates/delivery/tests/golden/generate.mjs --check`).

## Déclarer les blocs pris en charge

Le site déclare les blocs imbriqués qu’il sait rendre et les **versions exactes** de leur
schéma. Les types de contenu (page, article…) ne sont pas contrôlés.

```js
import { createEpicCMS } from '<CMS>/sdk/preview-bridge.js';
const site = createEpicCMS({
  space: 'atelier',
  components: { hero: renderHero, cards: renderCards, card: renderCard },
  versions: { hero: [1, 2] },          // par défaut : [1]
});
site.supports('hero', 2);              // true
site.preview({ cmsOrigin: '<CMS>', incremental: true, onInit, onContentUpdated });
```

La déclaration est dérivée du registre de rendu : un bloc absent du registre n’est jamais
annoncé. `createBridge({ space, siteBlocks })` reste possible sans registre.

- **Aperçu** : `bridge_ready` transmet `space` et `siteBlocks`. L’éditeur refuse un site qui
  annonce un autre espace, signale les blocs non pris en charge et masque les blocs
  incompatibles dans l’ajout de bloc. Une déclaration détectée n’est pas enregistrée
  automatiquement.
- **Paramètres → Aperçu → Compatibilité du site** : « Détecter les blocs du site » charge
  l’URL d’aperçu dans une iframe cachée, sans jeton de preview, et lit uniquement
  `bridge_ready`. La personne relit puis applique la déclaration (`PATCH /api/v1/spaces/{space}`
  avec `siteBlocks`, droit `settings:write`, audité). Le rapport liste les brouillons concernés.
- **Effets d’une déclaration enregistrée** : la publication (humaine, API ou Epic) est refusée
  en 422 avec `unsupported_block` ou `unsupported_block_version` ; Epic ne propose que des
  blocs pris en charge ; `list_components` (MCP) indique `siteSupported`.
- **Valeurs** : `null` = compatibilité inconnue (aucun contrôle) ; `{}` = aucun bloc rendu.
  Modifier l’URL d’aperçu efface la déclaration, qui doit être redétectée.

### Vérifier en CI

```powershell
$env:EPICCMS_URL='https://cms.example.org'; $env:EPICCMS_SPACE='atelier'; $env:EPICCMS_TOKEN='<jeton lecture>'
npx epiccms check blocs.json
```

`check` (paquet `@epiccms/preview-bridge`) compare un fichier de déclaration (ou, à défaut,
celle enregistrée dans l’espace) aux composants et à tous les brouillons, toutes langues.
Code de sortie : 0 compatible, 1 bloc ou brouillon incompatible, 2 erreur. Le jeton n’est lu
que dans l’environnement et n’est jamais affiché.

## Types TypeScript

EpicCMS génère un module TypeScript autonome à partir des schémas de l’espace : la dernière
version de chaque composant, sans dépendance. Le fichier est téléchargeable depuis
**Composants → Types TypeScript**, via `GET /api/v1/spaces/{space}/typescript`
(droit `schemas:read`) ou en ligne de commande :

```powershell
npx epiccms types src/epiccms.ts           # écrit le fichier
npx epiccms types --check src/epiccms.ts   # CI : code 1 si le fichier n’est plus à jour
```

Le module exporte :

| Export | Contenu |
|---|---|
| `HeroFields`, `PageFields`… | Champs de chaque composant (un champ non obligatoire est optionnel) |
| `HeroBlock`… | Bloc imbriqué : `{ id, component: "hero", schemaVersion: 2, fields }` |
| `EpicNestedBlock` | Union de tous les blocs imbriqués |
| `EpicContentTypes` | Champs de chaque type de contenu (`content` dans la Delivery API) |
| `EPIC_SCHEMA_VERSIONS` | Dernière version de chaque bloc, au format de `siteBlocks` |
| `EpicRenderers<R>` | Un moteur de rendu par bloc, typé par ses champs |
| `EpicAsset`, `EpicLink`, `EpicRelation`, `EpicRichtext` | Valeurs des champs média, lien, relation et texte riche |

```ts
import { createEpicCMS } from '<CMS>/sdk/preview-bridge.js';
import { EPIC_SCHEMA_VERSIONS, type EpicRenderers } from './epiccms';

const components: EpicRenderers<HTMLElement> = {
  hero: (fields) => renderHero(fields.title),   // fields: HeroFields
  // … un oubli ou une faute de frappe est une erreur de compilation
};
const site = createEpicCMS({ space: 'atelier', components, versions: EPIC_SCHEMA_VERSIONS });
```

Une nouvelle version de schéma modifie `schemaVersion` dans le type du bloc : le compilateur
signale alors le code à adapter avant de déclarer la nouvelle version au CMS. Dans l’aperçu,
un brouillon peut encore omettre des champs obligatoires ; un contenu publié les contient.
