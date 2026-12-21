# Passation — état au 2026-12-21

## Ce qui marche (vérifié)
- **F3 terminé : sites vitrines originaux et animés.** Epic choisit une direction artistique par site
  (global `site_theme` à `/globals/theme` : ambiance, 4 couleurs, typographies, formes, hero, effet,
  texture, cartes, animations, titres) et compose les pages avec 10 types de sections, dont le nouveau
  bloc `marquee`. Rendu partagé : `examples/demo-site/theme.js` (valide puis produit variables et
  classes) et `theme.css` (règles et animations CSS pur, `prefers-reduced-motion` respecté). Aperçu et
  export HTML de l'admin : `crates/admin/template-preview.js`. Compilateur : `crates/application/src/agent/site.rs`
  (dont `simulate_kit` pour les espaces au kit ancien). Un site branché garde son design : thème proposé
  seulement s'il déclare `site_theme` dans `siteBlocks` (`theme_applies`). `atelier` (URL d'aperçu, sans
  déclaration enregistrée) n'en reçoit donc pas. Décision : [ADR-008](docs/adr/ADR-008-site-art-direction.md).
- Essai réel Claude Code (20 décembre) : trois briefs (club de jazz, paysagistes, boulangerie), sites
  générés en moins d'une minute chacun, thèmes distincts, aucun chiffre ni témoignage inventé.
  Rendus locaux dans `var/epic-sites/` (git-ignoré).
- Démo : migration 0007 appliquée, sept modèles installés dans `atelier`, serveur relancé en `EPICCMS_ASSISTANT=claude-code`, `/health/ready` vérifié. Le parcours Epic avec modèle a été testé via le client MCP scénarisé.
- Image Docker construite, test [Compose local](docs/runbooks/deployment.md) réussi via Caddy en HTTPS. Projet de test démonté après vérification.
- F2, F4, F5, F6, F7 et F8 terminés (voir la [roadmap](ROADMAP.md)).
- [4.4 — Circuits de validation](docs/api/workflow.md) terminée.
- [Import Storyblok V3](docs/api/storyblok.md) : tester avec `tests/fixtures/storyblok.json` ; à valider sur un espace réel.
- [Images WebP et AVIF](docs/api/images.md), [publication programmée](docs/api/publication.md) : migrations 0002–0003 et worker requis.
- Benchmark Delivery : 149 465 requêtes sans erreur. Détail : [rapport de recette](docs/recette/RAPPORT.md).
- Démarrage : voir README « Démarrage rapide ». Identifiants de démo : `var/demo-credentials.json` (git-ignoré, générés par `seed-demo`).
  Le binaire ne lit pas `.env` : `set -a; . ./.env; set +a` avant `epiccms serve`.

- **Relecture visuelle (ADR-009).** `EPICCMS_REVIEW_BROWSER` (Chrome, Edge, Chromium) active
  `review_proposal` et `review_page` : `crates/application/src/agent/review.rs` (tickets, lancement,
  recadrage, refus des pages blanches), page `/assistant-review` (`crates/api/src/lib.rs`) et script
  `crates/admin/review.js` (copié tel quel dans `dist/`). Vérifié le 20 décembre avec Claude Code et
  Chrome : Epic a corrigé un hero vide sur une proposition et relu l'accueil réel d'`atelier` sur
  ordinateur et mobile. Le site de démo doit tourner (`node examples/demo-site/server.mjs`).

- **Epic en direct.** Flux SSE `GET …/assistant/streams/{id}` (`crates/application/src/agent/live.rs`,
  route dans `crates/management/src/lib.rs`) ; le panneau (`crates/admin/src/epic.rs`) affiche
  journal (étapes avec début et fin, car le modèle appelle ses outils en parallèle), site proposé et
  captures en direct, visionneuse plein écran, mode agrandi mémorisé et séparation déplaçable.
  Vérifié avec Claude Code (`var/live-check.cjs`, captures dans `var/live/`).
- **Pages, images, retouches.** Une page proposée, modifiée ou traduite a son aperçu (`plan.preview`,
  onglet « Aperçu », `review_proposal` avec `/chemin` ou `/chemin?langue`). `propose_site` accepte les
  images de la médiathèque (hero, cartes, texte avec image, galerie ; URL signées une heure dans
  `SitePreview.assets`) ; le kit est complété dès qu'un bloc manque (`Site::blocks`). `revise_site`
  applique une retouche partielle à la proposition en attente.
- **README illustré** : visite guidée de 35 captures dans `docs/recette/captures` (20 à 30 ajoutées le
  20 décembre ; sites rendus par `var/readme-shots.cjs`).

## Reprendre ici

### Vérifications, sans nouvelle fonction — 21 décembre 2026

Le client ne veut **plus de fonctionnalités** : vérifier et corriger seulement. Commité, non poussé.

- **Boutiques** : parcours `var/p3` et Playwright verts sur Shopware et PrestaShop, cadrage et
  styles par écran compris (`framing-shop.mjs sw|ps`). Lancer d’abord `relay.mjs` (IPv6 vers 8898)
  et `relay97.mjs` (second canal Shopware), puis `verify-campaign-channel.mjs`.
- **Vraie multiboutique PrestaShop** : 15/15 sur deux domaines et 15/15 en sous-dossier
  (`multishop.php`, `multishop-e2e.mjs`, `multishop-dossier.mjs`). Banc restauré ensuite.
- **Corrigé** : le bouton Epic recouvrait les actions des fenêtres sur téléphone ; « Publier »
  était coupé sous 1440 px (barre de l’éditeur sur plusieurs lignes, hauteur stable).
- **Navigateurs** : `npx playwright test -c tests/e2e/playwright.browsers.config.ts --project=firefox`
  (ou `webkit`, `iphone`, `ipad`). Version finale : Chromium 51 réussis et tactile 2/2. **À rejouer
  en entier** : Firefox et WebKit, arrêtés avant la fin ; leurs échecs ont été corrigés un par un.
  WebKit pour Windows plante si l’on quitte la page juste après une traduction (moteur, pas Safari
  réel). Sur téléphone, l’éditeur reste à l’étroit : l’aperçu n’est pas visible.
- **Mémoire** : stable vers 40 Mo pendant 18 min de charge (10 rédacteurs, 4 sauvegardes/s chacun),
  mesure interrompue. Celle du 20 décembre (1 h 57, stable) s’était arrêtée car PostgreSQL avait
  coupé ses connexions. **À refaire** : un passage de deux heures complet (`tests/bench/soak.ps1`).
- **Jamais vérifié** : import Storyblok réel, vrai Safari, appareils physiques.

### Cadrage des images et champs personnalisés — 21 décembre 2026

Demandés par le client ; l’accueil Shopware publiable est **abandonné**. Poussés
(`d8792b5`), CI verte. Migration `0024_asset_focus.sql`, prochaine libre : `0025`.

- **Images** ([guide](docs/api/images.md), [ADR-015](docs/adr/ADR-015-image-framing.md)) :
  `assets.focus`, `focus` et `ratio` dans la valeur du champ, classes `crop-*`, `fx-*`, `fy-*`
  (`render-core.js`, `render.rs`, `blocks.css`). Admin : `crates/admin/src/framing.rs`.
- **Champs personnalisés** ([guide](docs/api/custom-fields.md),
  [ADR-016](docs/adr/ADR-016-custom-fields.md)) : type `custom`, protocole `epiccms.field` v1.
  `crates/admin/src/editor/custom.rs`, `packages/preview-bridge/src/field.ts`, exemple
  `examples/demo-site/epic-fields/`. « Champ personnalisé » a été compris comme les plugins de
  champ de Storyblok (type `custom`) : à confirmer avec le client.
- **Recette** : 167 tests Rust, Clippy (workspace et WASM), `cargo deny check`, références
  JS/Rust. Playwright sur Chromium : 57 réussis, 5 conditionnels ignorés, dont `examples` et
  `ssr` sur la démo et le reste sur une pile isolée (`bash var/fields-stack.sh`, ports 8081 et
  4001, base `epiccms_fields` ; variables `EPICCMS_TEST_URL`, `EPICCMS_TEST_SITE`,
  `EPICCMS_TEST_CREDENTIALS`). Suite : section ci-dessus.

### Rôles sur mesure, recherche globale et édition responsive — 21 décembre 2026

Demande suivante du client, après le push des campagnes (`03d74a4` sur `origin/main`).
Poussé avec son accord jusqu’à `a4ff5cd`, CI verte. Migration `0023_custom_roles.sql`. Aucun nouveau service ni appel IA.

- **Paramètres → Membres** : droits par espace, affectation par nom, suppression refusée
  si le rôle est attribué, révision du rôle vérifiée à la modification. Les droits sont
  relus en base à chaque requête (`application/src/actor.rs`). Le circuit existant utilise
  les étapes de `publisher`, `editor` ou `viewer` selon les droits ; pas de règle par page.
- **Recherche globale** (`Ctrl/Cmd + K`) : `GET /api/v1/spaces/{space}/search?q=…`,
  requête dans `persistence/src/search.rs`. Brouillons courants, campagnes en préparation,
  blocs, médias et composants filtrés par droit de lecture. Lien direct vers la traduction
  et le bloc. Recherche littérale PostgreSQL, sans index externe ; pas de mesure à grande échelle.
- **Style → Tous / Bureau / Tablette / Mobile** : `style.desktop`, `tablet`, `mobile`,
  valeurs fermées. Rendu JS, Rust, CSS de référence et types TypeScript. Refaire
  `npm run build:bridge` pour les régions, puis `trunk build --release` dans `crates/admin`.
  Les sites qui ont leur propre rendu doivent interpréter ces propriétés.
- **Recette** : 162 tests Rust passés sur PostgreSQL (`cargo test --workspace -j 2
  -- --test-threads=6`), Clippy workspace et WASM, formatage, `cargo deny check`,
  `npm run build:bridge`, cas de référence JS/Rust et `trunk build --release` passés.
  Playwright sur Chromium, version finale de l’administration : 55 réussis, 5 conditionnels
  ignorés (bancs boutique, espace atelier jetable), aucun échec. La largeur minimale de
  l’aperçu « Bureau » cassait deux glisser-déposer de `blocks.spec.ts` : elle ne s’applique
  plus que pendant le réglage par écran (classe `fixed-screen`).
  La suite se lance en groupes simultanés, sauf `examples.spec.ts`, à lancer après les
  autres : il change l’URL d’aperçu d’`atelier`. Éviter les compilations
  lourdes simultanées sur ce poste. Les scripts locaux ignorés `var/campaign-server.ps1`
  et `var/campaign-e2e.ps1 -Full` servent à la recette de démo. Laisser la démo
  accessible au client sur `http://localhost:8080/login` avec le site sur le port 4000.
  Guide : [outils éditoriaux](docs/api/editorial-tools.md).

### Versions groupées — R1 à R5 poussées sur main

Les cinq étapes sont dans `cb85848`, `bb896d8`, `ede8fe9`, `e5a8c18` et `6b064be`.
Voir aussi les correctifs et tests qui suivent, le [guide](docs/api/campaigns.md)
et [ADR-014](docs/adr/ADR-014-campaign-heads.md). Migrations 0019 à 0022 appliquées
aux bases locales de démo et P3. Nom conservé à l’écran : **Campagnes**.
Push autorisé et effectué jusqu’à `03d74a4`.

Recette : 159 tests Rust réussis (`cargo test --workspace -j 3 -- --test-threads=6`,
à lancer seul pour limiter la mémoire), Clippy workspace et administration, `cargo deny check`,
`trunk build --release`. Playwright : 53 réussis, 5 conditionnels ; les deux parcours
de campagne sur boutique et les deux tests de canaux passent séparément sur P3.
Le test de thème exige un espace atelier jetable et n’a pas été relancé.
Pour `tests/e2e/campaign-shops.spec.ts`, définir `EPICCMS_TEST_URL` et
`EPICCMS_TEST_CREDENTIALS` comme pour P3, `EPICCMS_TEST_SHOPWARE_URL` et
`EPICCMS_TEST_PRESTA_URL` avec les origines des deux vitrines.
Pour le changement de canal Shopware, il faut également un domaine allemand
`http://127.0.0.1:8897` raccordé au storefront. Le domaine temporaire de recette
a été retiré après vérification.

#### Demande initiale et critères de recette

**But** : préparer plusieurs pages dans une « version » (ex. « Soldes d’hiver »), voir **tout le
site comme il sera**, le faire valider, publier d’un coup, annuler d’un coup. Le site en ligne
reste modifiable pendant ce temps. Zéro appel à l’IA.

**Contraintes du client** : rester headless (le site demande une version à l’API, les plugins
sont facultatifs) ; pas de coût en tokens ; interface simple, glisser-déposer plutôt que boutons
monter/descendre ; ne rien ajouter hors de ce périmètre.

**Ne pas créer un second système : étendre les campagnes** ([guide](docs/api/campaigns.md),
[ADR-012](docs/adr/ADR-012-campaigns-forms-reviews.md)). Déjà en place :
- lot de révisions exactes, publication tout ou rien, répétition à blanc, retour à la révision
  précédente (`previous_revision`), refus de deux campagnes sur la même période ;
- aperçu page par page avec les blocs synchronisés de la campagne (`preview_sessions.campaign_id`).

Code : `crates/application/src/campaigns.rs` (`put_item`, `schedule`, `stop`, `run_due`),
`crates/persistence/src/campaigns.rs`, `migrations/0015_campaigns.sql`,
`crates/application/src/delivery.rs` (`build_preview`), `reviews.rs`, éditeur et page Campagnes
dans `crates/admin/src`.

| ID | Fonctionnalité | Terminé quand |
|---|---|---|
| R1 | **Version sans date.** `starts_at` est obligatoire aujourd’hui : le rendre facultatif, ajouter **Publier maintenant** et **Annuler la publication** | Un lot de 3 pages passe en ligne ensemble, puis revient exactement à l’état d’avant ; une page publiée à la main entre-temps est conservée et signalée |
| R2 | **Travail en parallèle.** Un seul brouillon par page et par langue aujourd’hui. Sélecteur « En ligne / Soldes d’hiver » dans l’éditeur : enregistrer dans une version crée une révision et déplace seulement la révision du lot, pas `draft_revision_id` | Modifier la page dans la version ne change ni le brouillon courant ni le site ; conflit d’écriture = 409 |
| R3 | **Aperçu du site entier.** La session d’aperçu d’une version doit servir liste, chemin, plan de site et liens internes avec les révisions du lot, et la version en ligne pour le reste | On navigue de page en page dans l’aperçu, nouvelles pages comprises ; Delivery publique inchangée |
| R4 | **Relecture client d’une version** : un lien pour tout le lot, avis par page | Le lien n’ouvre que le lot et le contenu déjà public ; révocable, jeton haché |
| R5 | **Conflits et comparaison** : si la page en ligne a changé depuis l’ajout au lot, prévenir avant de publier et montrer les différences (le domaine a déjà un diff) | Aucun changement en ligne n’est écrasé sans confirmation |

Ordre conseillé : R1, R3, R2, R5, R4. Chaque ligne = un commit complet, testé.

**Décision ADR-014** : la révision du lot (`campaign_items.revision`) sert de tête,
avec une version attendue pour le contrôle optimiste. L’historique est commun.

**Pièges**
- Invariants d’`AGENTS.md` : révisions immuables, brouillons jamais publics, `space_id` partout,
  aucune publication sans une personne. L’aperçu d’une version ne passe jamais par le cache public.
- Blocs synchronisés, circuits de validation, publications programmées et tests A/B suivent le
  lot. Un test A/B garde son état dans `experiments` : publier ou annuler une version ne le lance
  ni ne le termine.
- L’annulation doit envoyer les webhooks de chaque page, sinon les caches Shopware et PrestaShop
  gardent l’ancienne page.
- Les migrations de ce chantier vont de `0019` à `0022`.

**Contrôles** : `cargo fmt`, clippy (workspace et admin), `cargo test --workspace -- --test-threads=6`
lancé seul, Playwright, puis Shopware et PrestaShop. Demander au client avant de pousser.

**Écarté par le client** : optimisation continue par Epic (trop chère en tokens), panier et chiffre
d’affaires dans les tests A/B. Accueil Shopware publiable depuis EpicCMS : abandonné le 21 décembre.

### Dernier lot livré

**21 décembre (soir) : tests A/B sur le contenu (T1, T2 ✅).** [Guide](docs/api/experiments.md),
[ADR-013](docs/adr/ADR-013-content-experiments.md), migration 0018. Points d’entrée :
`crates/domain/src/experiment.rs` (résolution, statistiques),
`crates/application/src/experiments.rs`, `agent/testing.rs`,
`packages/preview-bridge/region/ab.js`, éditeur `experiment.rs`, page admin `experiments.rs`.
Tests : `crates/api/tests/experiments.rs`, `agent.rs`, `tests/e2e/experiments.spec.ts`.
Bancs : `var/p3/ab-e2e.mjs sw|ps` 10/10 chacun ; `var/p3/ab-cache.mjs` 5/5 avec Shopware en mode
production (mettre `APP_ENV=prod` dans `.env.local` du conteneur, vider le cache, puis revenir au
fichier vide) : page en test servie du cache, seule purgée au changement de répartition.
**Reste** : T3 (panier, chiffre d’affaires), CDN externe et sites statiques non testés, Firefox et Safari.
Base existante : `epiccms migrate`, puis réinstaller le kit.

À savoir pour la suite :
- **Décidé avec le client** : objectifs clic et formulaire seulement ; panier et chiffre d’affaires
  mis de côté (possible par la page de confirmation de commande du plugin, à demander avant).
- **Cache** : expliqué dans le [guide](docs/api/experiments.md#et-le-cache-de-mon-site-), mesures
  dans le [rapport](docs/recette/RAPPORT.md).
- **Epic, essai réel avec Claude Code** : il propose une variante à 20 %, termine un test au
  résultat fiable et refuse de conclure sur un test de 50 vues (données simulées).
- **Suite Rust** : la lancer seule, avec `-- --test-threads=6`. En parallèle des bancs, PostgreSQL
  sature et des tests échouent en `PoolTimedOut`.
- Les scripts de `var/` sont locaux et git-ignorés : ils n’existent que sur ce poste.
- **Idées proposées, non demandées** : photo achetable, contenu selon les règles Shopware, Epic sur
  tout le catalogue, campagnes liées aux promotions, quiz produit, blocs selon le stock.

**21 décembre (suite) : B5 à B9 ✅** : style par bloc, texte riche dans la page,
[campagnes](docs/api/campaigns.md), [formulaires](docs/api/forms.md),
[relecture client et contrôle](docs/api/reviews.md), et Epic qui sait s’en servir.
Migrations 0015 à 0017, [ADR-012](docs/adr/ADR-012-campaigns-forms-reviews.md).
Points d’entrée : `crates/application/src/{campaigns,forms,reviews,checks}.rs`,
`agent/reuse.rs`, `crates/domain/src/style.rs`, `packages/preview-bridge/src/richtext.ts`,
`packages/preview-bridge/region/forms.js`, `crates/admin/{site-frame,client-review}.js`,
pages admin `campaigns.rs` et `submissions.rs`, éditeur `{style,review,checks}.rs`.
Tests : `crates/api/tests/{campaigns,forms,client_reviews,checks,agent}.rs`,
`tests/e2e/{blocks,campaigns,visitors}.spec.ts`.
Bancs Shopware 6.7.2.2 et PrestaShop 9.0.2 : `var/p3/visitors-e2e.mjs sw|ps` (style,
formulaire envoyé depuis la boutique, texte riche dans la racine fantôme) 4/4 chacun, et
`synced-e2e.mjs` 11/11. Essai réel d’Epic avec Claude Code : campagne de soldes complète en
42 s (bannière synchronisée, page avec formulaire, deux pages modifiées), programmable telle quelle.
**Non vérifié** : campagnes sur les bancs boutique et avec un circuit de validation actif,
exemples Next, Nuxt, Astro et Symfony, Firefox, Safari et tactile.
Base existante : `epiccms migrate`, puis réinstaller le kit (blocs Formulaire).

**21 décembre : construction visuelle et blocs réutilisables (B1 à B4 ✅).**
[Guide](docs/api/blocks.md), [ADR-011](docs/adr/ADR-011-reusable-blocks.md), migration 0014.
Points d’entrée : domaine `crates/domain/src/saved.rs` (résolution, gabarits, noms de champs) ;
service `crates/application/src/saved.rs`, appelé par `delivery::build_content` ; pont
`packages/preview-bridge/src/editing.ts` (glisser, barre d’outils, saisie) ; admin
`crates/admin/src/editor/{palette,saved}.rs` et `model.rs` (`History`, `accepts`, `drop_lists`,
`outgoing`). Tests : `crates/api/tests/saved_blocks.rs`, `tests/e2e/blocks.spec.ts`.
`Editor` suit désormais l’adresse : un lien d’un contenu à un autre ouvre bien le second.
Bancs Shopware 6.7.2.2 et PrestaShop 9.0.2 (`var/p3/synced-e2e.mjs sw|ps`, à copier dans
`tests/e2e/` pour l’exécuter ; PrestaShop demande `node var/p3/relay.mjs`) : 11/11 chacun. Une
publication met à jour une page et une fiche produit, le brouillon reste invisible, puis
glisser, déplacer et écrire dans l’aperçu de la boutique. Base `epiccms_p3` migrée (0014).
**Non vérifié** : Shopware 6.6 avec un bloc synchronisé, le tactile, Firefox et Safari.
Limites : texte riche hors saisie dans la page ; blocs synchronisés au premier niveau seulement.
Base de démo existante : `epiccms migrate`, puis réinstaller le kit pour que les éditeurs
puissent créer le premier bloc synchronisé.

**20 décembre (soir) : module PrestaShop 0.2.0 (U11) ✅, recette locale sur 9.0.2.**
`integrations/prestashop/epiccms` : `src/Delivery.php` (client Delivery, cache par
génération et par boutique dans `var/cache/<env>/epiccms/`, copie de secours 24 h si
Delivery est en panne ou en 5xx, index des pages par langue, `Delivery::signed`),
hooks `displayFooterProduct` et `displayFooterCategory` (`/prestashop/products/{id}`,
`/prestashop/categories/{id}`, appel seulement si l’index liste le chemin), route
`campagnes/{slug}` → `controllers/front/page.php` (titre, description, `noindex`,
canonique, vraie 404), `controllers/front/webhook.php` (signature `epic-signature`,
401 sinon), réglage `SECRET`, `upgrade/upgrade-0.2.0.php`. Admin : sélecteur
« Boutique » dans l’aperçu quand l’URL d’aperçu est celle du module et que plusieurs
origines sont autorisées (`crates/admin/src/editor/preview.rs`).
Vérifié : `var/p3/ps-e2e.mjs` 9/9 (webhook refusé sans signature, campagne avec SEO,
404, régions fiche 1 et catégorie 3, retouche visible via webhook, dépublication),
`test.mjs` (devenu `epiccms/tests/smoke.mjs`) OK, `tests/run.php` 7/7
(ajouté à la CI), Playwright `commerce.spec.ts` « PrestaShop : choisir la boutique »
vert sur le banc, clippy admin vert. **Non vérifié** : la copie de secours en cas de
panne de Delivery (le serveur P3 n’a pas été arrêté) et une vraie multiboutique (le
test simule la seconde origine). ZIP local : `var/p3/epiccms-prestashop-0.2.0.zip`.

**Banc PrestaShop** : conteneurs `epic-ps9` (`prestashop/prestashop:9.0.2-apache`,
http://localhost:8898, lié à 127.0.0.1 seulement) et `epic-ps9-db` (MariaDB, base
`prestashop`), espace EpicCMS `presta` sur P3 (:8090), page `/collection` (`var/p3/psid.txt`),
clés du module dans `var/p3/ps.json`. Le module n’est **pas monté** : après une
modification, `docker cp integrations/prestashop/epiccms/. epic-ps9:/var/www/html/modules/epiccms/`
puis `chown -R www-data:www-data` sur le module. Pièges : un `bin/console` lancé en root
crée un cache illisible (toute la boutique en 500) → `chown -R www-data:www-data /var/www/html/var` ;
EpicCMS résout `localhost` en ::1, que le conteneur n’écoute pas : pour les webhooks, lancer
un relais [::1]:8898 → 127.0.0.1:8898 (aucun fichier dans le dépôt, quelques lignes de
`net.createServer`) ou recréer le conteneur sur `0.0.0.0`.
Lancer la recette Playwright PrestaShop : `EPICCMS_TEST_URL=http://localhost:8090`,
`EPICCMS_TEST_SHOP_SPACE=presta`, `EPICCMS_TEST_PRESTA_CONTENT=$(cat var/p3/psid.txt)` et
`EPICCMS_TEST_CREDENTIALS` comme dans `var/p3/verify6.ps1`.

**Avant (même jour, commités sans passation)** : U9 `677211b` (Epic recherche les
catégories et propose des pages commerciales), `11e42b3` (listes dynamiques et références
`ps-` rendues en JS et Rust, `cases.json` régénéré), `6602b8d` (ouvrir les régions depuis
le catalogue Shopware, canal d’aperçu), `988e27e` (canal conservé au changement de langue) ;
U10 `615c5d6` (module PrestaShop 0.1.0 : catalogue, accueil, aperçu) et `53d7fd1`
(Paramètres → Boutique sur ordinateur et mobile, capture 42).

**Shopware : pause après échec (✅ 20 décembre, soir).** `RegionClient::send` : après un
échec (réseau, délai, 429, 5xx), plus aucun appel à ce serveur EpicCMS pendant
`RegionClient::PAUSE` (30 s) ; les dernières copies sont servies directement. Tout webhook
signé lève la pause (étiquette `epiccms-pause` dans `invalidationTags`). `shopPaths` garde
aussi une copie de secours (avant : liste vide en panne, donc régions des fiches perdues).
Commité `b9bcdec`, scénario de la liste des chemins ajouté ensuite. Vérifié dans des Dockware
jetables 6.7.2.2 et 6.6.10.0 (supprimés après la recette) avec les étapes de la CI sauf la
construction de l’administration : `tests/run.php`, routes, `epiccms:sync-pages`,
`storefront.php` et `cache.php` verts sur les deux versions. `cache.php` couvre : un seul
appel au Delivery en panne puis deux pages en ~0,2 s sans appel, reprise par webhook, et la
région de catégorie conservée pendant la panne grâce à la copie de la liste des chemins
(attente de 31 s : la liste vit au moins 30 s ; URL unique pour contourner le cache HTTP).
Contre-épreuves : l’ancien client échoue sur la pause, et sans copie de la liste la région de
catégorie disparaît. `cache.php` n’est rejouable qu’après `cache:pool:clear --all`.
**Shopware est terminé pour P3** ; la CI GitHub n’a pas encore tourné (rien n’est poussé).
**PrestaShop : pause et vidage ciblé (✅ 20 décembre, soir).** `src/Delivery.php` : pause de
30 s après un échec (fichier `pause`, levé par tout webhook) ; chaque entrée porte ses clés
(`id:`, `path:`, `pages`) et l’heure de début de son chargement ; `invalidate($id, $path)` pose
des marques `mark-<hash>` horodatées (une entrée plus ancienne qu’une de ses marques est
périmée, sans copie de secours) ; génération nouvelle seulement pour le thème global, un
événement sans chemin ou l’enregistrement des réglages. Les marques ne sont jamais purgées
(un petit fichier par chemin ou contenu publié) : à surveiller sur un gros catalogue.
Vérifié : `integrations/prestashop/epiccms/tests/run.php` 19/19 (faux Delivery `tests/fake-delivery.php`
sous `php -S` : cache, ciblage, absence, déplacement par identifiant, thème, pause, retrait),
`var/p3/ps-e2e.mjs` 9/9, `var/p3/ps-outage.mjs` 9/9 (première page en panne 2,2 s contre
4,2 s, puis 0,2 s pendant la pause), `test.mjs` OK. Non testé : la course entre un rendu en
cours et le webhook (couverte par conception, pas par un test). ZIP local reconstruit.

**README Shopware réécrit** (`integrations/shopware/EpicCms/README.md`, affiché sur le miroir) :
schémas Mermaid, configuration en 6 étapes avec captures, dépannage. Images dans
`EpicCms/docs/` (exclues du ZIP par `package.php`) ; captures de configuration refaites par
`var/p3/readme-shots.mjs` (préfixe du jeton masqué).

**Logo (20 décembre)** : E de blocs avec un bloc jaune en train d’être posé. Charte et fichiers
dans `docs/brand/` ; `node docs/brand/build.mjs` régénère SVG et PNG et les copie dans l’admin
(favicon, icône Apple), `plugin.png` Shopware (≤ 10 Ko pour le Store) et `logo.png` PrestaShop.
`BrandMark` (`crates/admin/src/ui.rs`) redessine la même grille : le tenir aligné. Non fait :
mascotte d’Epic à l’image du logo et animation du bloc qui se pose (proposées, à décider).

**Miroir PrestaShop** : dépôt privé `EpicPick/epiccms-prestashop`, `git subtree split` de
`integrations/prestashop/epiccms` (commandes dans le guide PrestaShop, section Distribution).
Les tests sont désormais dans le module (`epiccms/tests/`, refusés par `.htaccess`, CLI
seulement) ; `epiccms/package.php` produit le ZIP sans eux (10 fichiers vérifiés).

**Suite proposée pour les boutiques** : une vraie multiboutique PrestaShop, puis les autres plateformes (décision du
20 décembre : Shopware d’abord, PrestaShop ensuite, les autres plus tard).

**S1 à S6 implémentés ; S5 et S6 vérifiés sur Shopware 6.7.2.2.**
Le ZIP a passé le contrôle local de conformité. La publication sur le Store est hors périmètre.
[PrestaShop 9](docs/integration/prestashop.md) dispose d’un module pour le catalogue, l’accueil, les fiches,
les catégories, les campagnes et l’aperçu. Le [guide](docs/integration/shopware.md) décrit les réglages,
tests et limites.

- **S1 — pages synchronisées + SEO : ✅ commité `73868cf`.** `src/Sync/PagePlan.php` (pur,
  testé) et `PageSync.php` : chaque page EpicCMS publiée (type `page`, préfixe configurable)
  devient une landing page Shopware au **même chemin** (URL SEO modifiée et canonique via
  `SeoUrlPersister`), avec titre et description SEO ; retrait = désactivation. Déclenché par
  le webhook signé, `bin/console epiccms:sync-pages` et une tâche horaire. Route d'aperçu
  universelle `/epiccms/preview` (URL d'aperçu à déclarer dans EpicCMS). Recette :
  `var/p3/sync-e2e.mjs` (SEO, création, dépublication : 3/3 en 2 s).
- **S2 — régions fiches produit et catégories : ✅ commité `8e5cd9a`.** Contenus EpicCMS à
  `/shopware/products/{référence en slug}` et `/shopware/categories/{id}` injectés via le bloc
  Twig `page_content_blocks` (templates `page/content/product-detail.html.twig` et
  `index.html.twig`) ; liste des chemins `/shopware/` en cache ; l'aperçu redirige vers la
  vraie fiche. Mode « fondu » dans `region/build.mjs` : sans thème EpicCMS, la région prend
  police, couleurs et arrondis de la boutique (variables `--bs-*`). Recette :
  `var/p3/shop-regions.mjs`.
- **S3 — catalogue riche : ✅** `e2a4957`, `3be0b3e`, `ed60d42`, `8ecd659`.
  Kit de 60 composants, sélecteurs dans `CommercePicker`, bloc `category_products`,
  grilles et cartes du thème en aperçu (`POST /epiccms/boxes`), outil `search_products`
  testé via MCP. Recette locale `var/p3/catalog.mjs` puis `accept.mjs` et `accept.mjs admin`.
- **S4 — cache et distribution : ✅** `ec4d82e`, `fb4d675`. Cache par identifiant et
  chemin, événement `AddCacheTagEvent`, connexion et lien d’édition, matrice Dockware
  dans `.github/workflows/shopware.yml`. Les 5 tris et la purge ciblée sont testés
  sur 6.6.10.0 et 6.7.2.2. `tests/cache.php` remplace les réglages : conteneurs
  jetables uniquement. ZIP locaux `var/p3/EpicCms-0.2.0-sw6.6.zip` et `…-sw6.7.zip`.
  Captures 34 à 40 actualisées. Rust : 130 tests verts (`cargo test --workspace -j 2`).

**Banc local** : conteneur `epic-shopware` (`dockware/dev:6.7.2.2`, http://localhost:8888,
admin `admin`/`shopware` de l'image, plugin monté depuis le dépôt, config posée par
`system:config:set`, `syncPages` actif) ; EpicCMS P3 = `target/p3/release/epiccms.exe serve`
sur :8090 (base `epiccms_p3`, variables dans le lancement : voir commande dans ce fichier
plus bas / `var/p3/`), identifiants et scripts dans `var/p3/` (git-ignoré), URL d'aperçu de
l'espace `boutique` = `http://localhost:8888/epiccms/preview`. Après une modification du
plugin : `docker exec epic-shopware bash -c "cd /var/www/html && php bin/console cache:clear"`
(et `./bin/build-administration.sh` si le JS admin change). Docker Desktop stocke ses
données sur `E:\Docker`. Dossier parasite à supprimer à la main :
`E:\EpicPick%20Projects\` (4 PNG en double).

**Priorité décidée le 20 décembre : brancher EpicCMS sur les boutiques, Shopware d’abord**
puis PrestaShop. Voir [P3 dans la roadmap](ROADMAP.md#p3--boutiques-shopware)
et l’[ADR-010](docs/adr/ADR-010-commerce-regions.md).

**U1 — rendu HTML (✅).** `GET /delivery/v1/{space}/render?slug=` (`crates/delivery/src/lib.rs`,
`render_region`) ; moteur `crates/delivery/src/render.rs`, port exact de `render-core.js` et
`theme.js`. Références : `crates/delivery/tests/golden/generate.mjs` écrit `cases.json` depuis
le JS, `tests/golden.rs` compare (CI : `--check`). **Tout bloc ajouté au kit doit être rendu en
JS et en Rust, puis régénérer `cases.json`.** SDK : `packages/preview-bridge/region/`
(`epic-region.js`, `build.mjs` qui produit `dist/epic-region.css`, `render-core.js`, `theme.js`) ;
le pont cherche les blocs dans les racines fantômes (`regionRoots`, `innerTarget`).
Dockerfile : les fichiers du site démo sont copiés avant `npm run build:bridge`.

**U4 — produits (✅).** Type de champ `product` (domaine : `validate_product`,
`valid_product_id`, `PRODUCT_PROVIDERS`), blocs `products`/`product_item` du kit (59
composants), migration `0013_commerce.sql` (`spaces.commerce`), service
`crates/application/src/commerce.rs` (clé en écriture seule, SSRF comme les webhooks, audit,
Store API `/store-api/search` et `/store-api/product`), routes `…/commerce` et
`…/commerce/products`, admin : onglet Paramètres → Boutique
(`crates/admin/src/pages/settings/commerce.rs`) et `CommercePicker` dans l’inspecteur.
Tests : `crates/api/tests/commerce.rs` (Store API simulée), `tests/e2e/regions.spec.ts`
(CMS et boutique simulés par routes, sans serveur).

**U3 — plugin Shopware (✅, recette 6.7.2.2 le 20 décembre).** `integrations/shopware/EpicCms`
(6.6 et 6.7). Helpers purs `src/Region/Markup.php` et `src/Webhook/Signature.php` testés
par `tests/run.php` (image `php:8.4`) ; adaptateurs `RegionClient`, `EpicRegionExtension`,
`PreviewSubscriber`, `WebhookController`. Guide et captures 31 à 35 :
[docs/integration/shopware.md](docs/integration/shopware.md).
Banc local : conteneur `epic-shopware` (`dockware/dev:6.7.2.2`, :8888, plugin monté depuis
le dépôt), EpicCMS P3 sur :8090 (`target/p3/release`, base `epiccms_p3`, identifiants et
scripts dans `var/p3/`). Docker Desktop stocke désormais ses données sur `E:\Docker`.
Miroir privé du plugin : `EpicPick/epiccms-shopware`,
mis à jour par `git subtree split` (voir le guide Shopware).

Points ouverts : les types TypeScript générés des exemples (`examples/*/epiccms.ts`) ne
contiennent pas encore `EpicProduct` (`npm run types` sur un espace à jour) ; le binaire de
démo (`target/release`, port 8080) précède P3 : le reconstruire, puis `epiccms migrate` (0013).

**Avant P3 : l’usage d’Epic en agence.** Voir [P0 dans la roadmap](ROADMAP.md#p0--ia-dans-léditeur).
IA1 et IA2 sont terminés. CI verte sur `60a9d34` (run 50635186107) ; le run de `5e99763`
était en cours au moment de la passation, à confirmer avec `gh run list`.

**IA2 — fait le 20 décembre** ([recette](docs/recette/IA2.md)) : deux briefs avec Claude Code,
premiers aperçus à 43,6 et 46,8 s, aucune correction, grilles 16/16 et 19/19 après retouche.
Résultats locaux : `var/ia2-phase4/` (git-ignoré). Deux correctifs issus de la recette :
- `agent::preview_page` : une proposition qui ne touche que `/globals/theme` prévisualise
  désormais le nouveau thème appliqué à l’accueil existant (avant : ancien thème affiché),
  sans écraser une page déjà mise en scène. Test : `whole_site_revision_and_approval`
  (consigne scénarisée `theme-only:`).
- `examples/demo-site/theme.css` : `t-motion-none` immobilise le bandeau défilant et masque
  ses copies. Test : `examples.spec.ts` « Un thème sans animations immobilise le bandeau… ».

**Suite proposée** : 4.3 (Storyblok sur un espace réel) et la mesure mémoire longue durée
(voir « Stabilisation » de la roadmap). Pour Epic : refaire l’essai opencode avec un modèle
disponible.

**1. IA1 — fait et vérifié le 20 décembre** (commits `2e0d8b4` et suivant). Migration
`0009_assistant_consent.sql` ; `assistant::require_consent`, `check_quota`, `set_consent` ; routes
`PUT`/`DELETE …/assistant/consent` (OpenAPI à jour) ; carte d'accord et bouton « Désactiver Epic
pour cet espace » dans le panneau ; `seed-demo` active les espaces de démo ; quota
`EPICCMS_ASSISTANT_DAILY_LIMIT` (200/24 h, 429). Tests : `content_goes_to_the_model_only_with_consent`,
`assistant_requests_have_a_daily_quota`, `epic.spec.ts` (accord, retrait, éditrice sans droit),
`assistant`, `seo` et `translate.spec.ts`. Dockerfile corrigé et `--build-arg REVIEW_BROWSER=true`
(Chromium 156 vérifié dans l'image). Documenté dans `assistant.md`, le guide de déploiement et l'ADR-004.
Base de démo existante : `epiccms migrate`, puis activer `atelier` (panneau ou API).

**2. Dette** : migration directe vers `time` réalisée. `chrono` reste imposé par `object_store`
(RUSTSEC-2026-0543, voir le runbook de développement). Mesure sur dix brouillons dans le
rapport de recette ; reste à suivre la mémoire sur plusieurs heures.

**3. Exemples** : Next.js, Nuxt, Astro et Symfony lisent le thème publié de
`/globals/theme`. Voir la [recette des exemples](examples/README.md#appliquer-le-thème-du-site).

**C3b, E1 et E2** : [modèles de pages et d’espaces](docs/api/templates.md),
[ADR-006](docs/adr/ADR-006-templates.md). Tests : `crates/api/tests/templates.rs`,
`crates/api/tests/agent.rs` et `tests/e2e/templates.spec.ts` (crée un espace ;
utiliser une base de recette).

Limite : duplication synchrone via ZIP en mémoire, plusieurs transactions. En cas
d’erreur, vérifier l’espace cible. Les modèles invalides sont ignorés et leurs
clés figurent dans `space.duplicated`. Les anciens articles sans `sections`
conservent le corps riche du modèle `article-blog`.

Points d’entrée :
- `migrations/0007_templates.sql` : table `content_templates` (clé unique par espace) et colonne `spaces.is_template`.
- Domaine `crates/domain/src/templates.rs` : `instantiate` (nouveaux identifiants de blocs) et `key_from`/`valid_key`, avec des tests.
- Stockage `crates/persistence/src/templates.rs` : `list`, `find`, `insert`, `delete`, `set_space_template` et `count_for_insert`.
- Service `crates/application/src/templates.rs` : `list`, `create` (depuis un contenu `from`, ou depuis un `document`), `delete` et `insert_described` (pour les kits).
- `contents::create` accepte `template` (clé ou identifiant). Le type de contenu doit correspondre, le titre prend le nom de la nouvelle page, et `fields` surcharge le modèle.
- `agent::build_document` est factorisé (Epic et les modèles suivent les mêmes règles). `PageInput.template` existe : Epic peut partir d'un modèle.
- Le kit contient 7 modèles (`accueil`, `services`, `a-propos`, `contact`, `tarifs`, `campagne`, `article-blog`), installés par `kits::install` (`KitInstallResult.templates`). Le test unitaire `starter_templates_build_and_validate` passe.
- `exchange::export_zip_with(…, include_assets, include_contents)` permet d'exporter la structure seule. `rewrite_ids` est rendu `pub(crate)` pour réécrire les références des modèles après une duplication.
- Contrats : `TemplateDto`, `CreateTemplateRequest`, `TemplateSource`, `DuplicateSpaceRequest`, `DuplicateSpaceResult`, `SpaceDto.is_template` et `CreateContentRequest.template`.

- **Nouvel espace → Modèles EpicCMS** : site vitrine, offre commerciale ou blog. `crates/application/src/projects.rs` expose `catalog` et `start`. Tests : `crates/api/tests/starters.rs`. Les brouillons sont créés dans la langue par défaut.
- Aperçu des pages dans « Nouvel espace », « Nouveau contenu » et « Composants → Modèles de pages » : `crates/admin/template-preview.js` utilise `examples/demo-site/render-core.js`, `styles.css` et `blocks.css`. Le rendu est indicatif, même sans URL d’aperçu.
- Duplication d’un espace existant : `crates/application/src/projects.rs` et `exchange::import_archive` (mode `fresh`).
- Epic : `list_templates` et `propose_page` dans `crates/mcp/src/assistant.rs`.
- Admin : `crates/admin/src/templates.rs` et `crates/admin/src/projects.rs`.

### Acquis précédents

**Priorité décidée : IA en premier.** Voir la [roadmap](ROADMAP.md#p0--ia-dans-léditeur) et l’[ADR-003](docs/adr/ADR-003-editor-assistant.md).

1. **F1 — assistant de bloc (✅)** et **F0 — Epic, assistant conversationnel (✅)** : [documentation](docs/api/assistant.md), [ADR-003](docs/adr/ADR-003-editor-assistant.md), [ADR-004](docs/adr/ADR-004-epic-chat-cli.md).
   - Epic : bouton « Demander à Epic » dans toute l’admin (`crates/admin/src/epic.rs`, mascotte en blocs). Le modèle lit via `/assistant-mcp` (`crates/mcp/src/assistant.rs`) et ne fait que mettre en attente un plan (`crates/application/src/agent.rs`) ; la personne applique ou refuse. Fournisseurs dans `crates/application/src/agent_local.rs` : `simulated`, `claude-code` (`claude -p`, sans outil, MCP strict), `opencode` (expérimental).
   - Vérifié : tests d’intégration `crates/api/tests/agent.rs` (vrai client MCP, jeton révoqué après la requête, isolation, droits, conflit, composants, audit) et `assistant.rs`.
   - Recette : `assistant.spec.ts` et `epic.spec.ts` verts en `EPICCMS_ASSISTANT=simulated`.
   - **Reste** : (b) Claude Code : essai réel réussi (page, FAQ, version anglaise) avec `EPICCMS_ASSISTANT=claude-code` et `EPICCMS_ASSISTANT_COMMAND=C:\Users\33650\.local\bin\claude.exe` ; le serveur de démo tourne dans ce mode ; (c) opencode : lancement et connexion MCP vérifiés sur ce poste, mais aucun modèle n'a répondu (Ollama arrêté, quota ChatGPT atteint, clé Qwen absente de l'environnement ; voir « En cas de 503 » dans la doc). Refaire l'essai avec `EPICCMS_ASSISTANT=opencode`, `EPICCMS_ASSISTANT_COMMAND=<chemin de opencode.exe>` et un modèle disponible ; (d) lire les conditions d’utilisation de l’abonnement avant un usage client.
2. **Avant un usage client** : accord par espace sur les données envoyées au modèle, quotas, et déploiement du CLI dans le conteneur (ADR-004, points à surveiller).
3. Limites connues de F1 : richtext exclu ; une seule consigne à la fois, sans historique de conversation.
3b. **C3a — bibliothèque de composants (✅)** : [documentation](docs/api/library.md), [ADR-005](docs/adr/ADR-005-component-library.md). Kit `crates/application/kits/starter.json` (55 composants, 8 dossiers, 7 modèles), installation `crates/application/src/kits.rs`, migration 0006 (dossier, icône, mots-clés), sélecteur de blocs `crates/admin/src/editor/tree.rs`, dossiers `crates/admin/src/library.rs`, moteur de rendu commun `examples/demo-site/render-core.js` et `blocks.css`. Tests : `crates/api/tests/kits.rs`, `tests/e2e/library.spec.ts`.

**Reporté :** 4.4a–4.5. Pour reprendre la collaboration, partir de `crates/application/src/editorial.rs`, des événements `workflow.transitioned` et de `crates/admin/src/editor/workflow.rs`. Tests : `crates/api/tests/workflow.rs` et `tests/e2e/workflow.spec.ts`.

## Vérifications et stabilisation en parallèle

Pour la recette Storyblok réelle, utiliser un espace EpicCMS de test et un frontend autorisé. Vérifier le rendu, les liens, les médias et les traductions, puis modifier un brouillon local et confirmer sa protection au réimport.

1. CI : confirmée verte sur `60a9d34` ; vérifier les runs suivants.
2. Démarrer les tests de compatibilité des dates selon le [plan de remplacement de chrono](docs/runbooks/development.md#plan-de-remplacement-de-chrono-rustsec-2026-0543). La dépendance est aussi transitive via SQLx et `object_store`.
3. Sauvegarde : p95 de 54,85 ms sur 300 écritures, pic de 35,45 Mo en cinq minutes. Étendre la mesure sous concurrence et sur plusieurs heures. Poursuivre les tests clavier et les contrats OpenAPI au-delà de la création et de la sauvegarde.

## Pièges connus
- Windows : arrêter `epiccms.exe` avant `cargo build` (binaire verrouillé).
- Après `trunk build`, la CSP se met à jour en ≤ 30 s.
- Limite de connexion (10/min/IP) : `EPICCMS_RATE_LOGIN=120` dans `.env` pour la recette.
- MinIO indisponible publiquement → RustFS (ADR-002 §2.1) ; créer le bucket via `curl --aws-sigv4`.
- Admin hors workspace Cargo (`crates/admin`, cible wasm, son propre Cargo.lock).
- `seed-demo --output` réécrit aussi les configurations des exemples dans le répertoire courant. Pour un benchmark, lancer le seed depuis `var/` comme dans le rapport.
