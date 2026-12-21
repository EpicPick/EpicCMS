# ROADMAP EpicCMS

- [x] R1 — Campagnes sans date, publication immédiate et annulation groupée.
- [x] R3 — Navigation dans le site en aperçu de campagne.
- [x] R2 — Révisions et validations indépendantes dans l’éditeur (ADR-014).
- [x] R5 — Comparaison et confirmation des remplacements en cas de publication intermédiaire.
- [x] R4 — Lien de relecture révocable et avis par page de campagne.

Légende : ✅ fait et testé · 🟡 en cours · ⬜ à faire · ⏭️ reporté

**Priorité produit : [usage de l’IA avec Epic](#p0--ia-dans-léditeur)**. Viennent ensuite les modèles réutilisables, la duplication d’espaces et l’intégration frontend. Les identifiants historiques sont conservés.

Le MVP livré couvre les phases 0 à 3 de l'ADR-001. Chaque ligne n'est cochée qu'après
exécution réelle des tests correspondants.

## Phase 0 — Fondations

| # | Tâche | Statut |
|---|---|---|
| 0.1 | Lecture ADR, vérification des versions et compatibilités | ✅ |
| 0.2 | AGENTS.md, ROADMAP.md, ADR-002 (écarts et dépendances) | ✅ |
| 0.3 | Design system (tokens, composants, dark/light) | ✅ |
| 0.4 | 5 maquettes originales : accueil, arbre contenu, éditeur visuel, schema builder, médiathèque | ✅ |
| 0.5 | Workspace Rust (11 crates), lint, fmt, clippy, deny | ✅ |
| 0.6 | Docker Compose dev (PostgreSQL, RustFS, Redis) et prod (api, worker, Caddy) | ✅ |
| 0.7 | Migrations SQL initiales, seed démo, configuration, tracing, Problem Details | ✅ |
| 0.8 | Modèle de menaces (docs/security/threat-model.md) | ✅ |
| 0.9 | [CI GitHub Actions](https://github.com/EpicPick/EpicCMS/actions/runs/50635186107) (fmt, clippy, test, build WASM, audit, e2e) | ✅ |

## Phase 1 — Noyau headless

| # | Tâche | Statut |
|---|---|---|
| 1.1 | Comptes, sessions (cookie HttpOnly, CSRF), Argon2id, CLI create-admin | ✅ |
| 1.2 | Organisations, espaces, locales, memberships, RBAC | ✅ |
| 1.3 | Jetons API (delivery, management, mcp), scopes, révocation, expiration | ✅ |
| 1.4 | Dossiers (arborescence sans cycle) | ✅ |
| 1.5 | Composants versionnés, validation dynamique (18 types de champs) | ✅ |
| 1.6 | Contenus, révisions immuables, contrôle optimiste (409/412) | ✅ |
| 1.7 | Publication / dépublication / restauration, audit + outbox transactionnels | ✅ |
| 1.8 | Content Delivery API (slug, id, liste, curseur, fallback locale, relations, ETag/304) | ✅ |
| 1.9 | Médias : préparation, dépôt, vérification MIME/hash/dimensions, références | ✅ |
| 1.10 | Administration : shell, connexion, espaces, arbre contenu, formulaire | ✅ |
| 1.11 | Tests d'isolation inter-espaces, brouillon jamais exposé | ✅ |

## Phase 2 — Éditeur visuel

| # | Tâche | Statut |
|---|---|---|
| 2.1 | Protocole preview v1 (shared-contracts + bridge TS) | ✅ |
| 2.2 | Sessions de preview, Preview API, CORS dynamique | ✅ |
| 2.3 | Éditeur : arbre de blocs, iframe, inspecteur, viewports, panneaux redimensionnables | ✅ |
| 2.4 | Sélection bidirectionnelle, surbrillance, scroll | ✅ |
| 2.5 | Ajout, duplication, suppression confirmée, glisser-déposer et clavier | ✅ |
| 2.6 | Autosave temporisé, états, conflits | ✅ |
| 2.7 | Site démo (hero, texte, cards, FAQ, média) — rendu incrémental | ✅ |
| 2.8 | Second client (Node SSR) — fallback rechargement | ✅ |
| 2.9 | Rejet des messages d'origine non autorisée (test) | ✅ |
| 2.10 | Mise en forme visuelle des champs `richtext` avec ProseMirror | ✅ |
| 2.11 | Aperçu des composants avec exemples du site et maquette de secours | ✅ |

## Phase 3 — MCP et intégration agence

| # | Tâche | Statut |
|---|---|---|
| 3.1 | Serveur MCP Streamable HTTP, authentification par jeton, scopes | ✅ |
| 3.2 | Outils : espaces, schémas, contenus, blocs, médias, preview, diff, traduction | ✅ |
| 3.3 | Contrat de mutation (expected_revision, dry_run, idempotency_key) | ✅ |
| 3.4 | request_publication / approbation humaine liée au hash / publish_content | ✅ |
| 3.5 | Resources MCP (schemas, contents, guidelines) | ✅ |
| 3.6 | Multilingue (traductions, fallback), SEO, redirections, sitemap | ✅ |
| 3.7 | Webhooks signés HMAC, worker outbox SKIP LOCKED, retries, dead-letter, SSRF | ✅ |
| 3.8 | Export / import ZIP (dry-run, mapping d'ID) | ✅ |
| 3.9 | Observabilité : logs JSON, /metrics, liveness/readiness | ✅ |
| 3.10 | Cache Redis optionnel avec fallback base | ✅ |
| 3.11 | Migration explicite de schéma (classification, dry-run, idempotente) | ✅ |

## Recette

| # | Tâche | Statut |
|---|---|---|
| R.1 | Playwright : parcours E2E complet de l'ADR §13 + captures | ✅ |
| R.2 | MCP E2E avec client réel (rmcp) : refus de publication, dry-run, idempotence | ✅ |
| R.3 | Sécurité : IDOR, CSRF, XSS richtext, SSRF, fichiers interdits, jetons révoqués | ✅ |
| R.4 | Benchmark reproductible Delivery (profil ADR §10) | ✅ |
| R.5 | Résilience : Redis/S3 indisponibles, redémarrage worker, retry webhook | ✅ |
| R.6 | Rapport de recette `docs/recette/RAPPORT.md` | ✅ |
| R.7 | Sauvegarde Management : p95 et mémoire sur cinq minutes | ✅ |
| R.8 | OpenAPI : création et sauvegarde, simulation, conflits et validation | ✅ |
| R.9 | Navigation clavier du sélecteur de composants et des champs | ✅ |

## Phase 4 — Suite du produit (hors MVP)

| # | Tâche | Statut |
|---|---|---|
| 4.1 | [Publication programmée par langue et révision](docs/api/publication.md) | ✅ |
| 4.2 | [Dérivés médias WebP/AVIF](docs/api/images.md) | ✅ |
| 4.3 | [Import Storyblok V1](docs/api/storyblok.md) : JSON/ZIP local, simulation et création de brouillons | ✅ |
| 4.3a | [Storyblok V2](docs/api/storyblok.md) : connexion API et récupération des médias publics référencés | ✅ |
| 4.3b | [Storyblok V3](docs/api/storyblok.md) : synchronisation manuelle par traduction et adaptateur de rendu JS | ✅ |
| 4.4 | [Circuits éditoriaux par espace](docs/api/workflow.md) : étapes, transitions par rôle et validation avant publication | ✅ |

## P0 — IA dans l’éditeur

Prochain parcours agence proposé : partir d’un modèle ou d’une copie d’espace, fournir le brief d’un nouveau client à Epic, contrôler le rendu sur ordinateur et mobile, demander une retouche ciblée puis accepter les brouillons. Vérifier que les données du client d’origine ne figurent pas dans le résultat.

| ID | Travail à réaliser | Statut |
|---|---|---|
| IA1 | [Autorisation par espace et quota individuel](docs/api/assistant.md#accord-de-lespace-et-quota) : activation et retrait dans le panneau Epic et par l’API, refus 403 sans accord (Epic, réécriture, SEO, traduction), personne sans droit, quota 429 ; tests d’intégration et Playwright verts | ✅ |
| IA2 | [Recette agence](docs/recette/IA2.md) avec Claude Code : premiers aperçus à 43,6 et 46,8 s, aucune correction, grilles validées après retouche sur modèle et duplication | ✅ |
| F1 | [Assistant dans l’éditeur](docs/api/assistant.md) : contexte limité au bloc sélectionné, consignes du projet, réécriture, comparaison et confirmation. Fournisseurs simulé, Claude Code ou opencode ([ADR-003](docs/adr/ADR-003-editor-assistant.md)) ; tests d’intégration et Playwright verts | ✅ |
| F0 | [Epic, assistant conversationnel](docs/api/assistant.md) sur tout le CMS : plans de pages, blocs, traductions et composants, appliqués par la personne ; Claude Code ou opencode installés sur l’hôte ([ADR-004](docs/adr/ADR-004-epic-chat-cli.md)). Tests d’intégration et Playwright verts ; essai réel réussi avec Claude Code ; connecteur opencode expérimental | ✅ |
| F3 | [Créer un site vitrine avec Epic](docs/api/assistant.md) : brief, retouches, aperçu navigable, HTML autonome, 2 à 8 pages, navigation, pied de page, SEO et validation des brouillons. Direction artistique propre à chaque site (thème `/globals/theme`, 10 types de sections, bandeau défilant, animations CSS sans script, [ADR-008](docs/adr/ADR-008-site-art-direction.md)) ; trois sites réels générés avec Claude Code le 20 décembre. [Relecture visuelle](docs/api/assistant.md#epic-regarde-ce-quil-fait) : Epic capture ses propositions et les brouillons sur le vrai site, puis corrige ([ADR-009](docs/adr/ADR-009-epic-visual-review.md)) | ✅ |
| F2 | [Proposer une traduction](docs/api/assistant.md#traduire-une-page) qui conserve la structure, les médias et les liens par construction ; textes déjà traduits protégés ; création à la version source attendue. Tests d’intégration et Playwright verts | ✅ |
| F4 | [Suggérer le titre SEO et la métadescription](docs/api/assistant.md#suggérer-le-titre-seo-et-la-métadescription) depuis le texte de la page, comparaison et acceptation explicite (`set_seo`, autres réglages SEO conservés). Tests d’intégration et Playwright verts | ✅ |

Epic est intégré à l’administration. Le [serveur MCP](docs/adr/ADR-001-EpicCMS.md#7-serveur-mcp-natif) permet aussi à des agents externes d’agir sur les contenus. Aucun fournisseur imposé ni appel externe par défaut. Toute proposition doit respecter les droits, les schémas, le contrôle de version et le circuit de publication.

## P1 — Réutilisation des projets en agence

| ID | Travail à réaliser | Statut |
|---|---|---|
| C3a | [Bibliothèque de composants](docs/api/library.md) : kit de 59 composants (37 sections, produits compris) en 8 dossiers, installation idempotente, rangement (dossier, icône, mots-clés), sélecteur de blocs avec aperçu, moteur de rendu commun aux sites de démo ([ADR-005](docs/adr/ADR-005-component-library.md)) | ✅ |
| C3b | [Modèles de pages](docs/api/templates.md) : galerie, enregistrement depuis l’éditeur et propositions par Epic | ✅ |
| E1 | [Dupliquer un espace](docs/api/templates.md) en remappant les références, sans recopier de secrets, de comptes ou d’accès client | ✅ |
| E2 | [Créer un projet depuis un modèle d’espace](docs/api/templates.md) : site vitrine, offre commerciale, blog ou espace existant, aperçu des pages et personnalisation avec Epic | ✅ |

## P4 — Construction visuelle

| ID | Travail à réaliser | Statut |
|---|---|---|
| B1 | [Construire dans l’aperçu](docs/api/blocks.md#construire-dans-laperçu) : glisser-déposer depuis la bibliothèque et dans la page, barre d’outils du bloc, annuler et rétablir ([ADR-011](docs/adr/ADR-011-reusable-blocks.md)). Playwright vert | ✅ |
| B2 | [Mes blocs](docs/api/blocks.md#mes-blocs) : copies et gabarits (structure seule), depuis un bloc ou toute la page. Tests d’intégration et Playwright verts | ✅ |
| B3 | [Blocs synchronisés](docs/api/blocks.md#blocs-synchronisés) : une source publiée une fois pour toutes ses pages, résolue côté serveur, pages concernées affichées, détachement. Tests d’intégration et Playwright verts ; recette sur Shopware 6.7.2.2 et PrestaShop 9.0.2 | ✅ |
| B4 | Écrire les textes simples et le texte riche dans la page. Playwright vert | ✅ |
| B5 | Style par bloc : fond, espaces, alignement, largeur, masquage par écran ; rendu JS et Rust comparé en CI ([guide](docs/api/blocks.md#style-dun-bloc)) | ✅ |
| B6 | [Campagnes](docs/api/campaigns.md) : versions exactes en ligne ensemble, retour automatique, calendrier, aperçu ([ADR-012](docs/adr/ADR-012-campaigns-forms-reviews.md)). Tests d’intégration et Playwright verts | ✅ |
| B7 | [Formulaires](docs/api/forms.md) : envoi public vérifié, réponses, export et effacement. Tests d’intégration et Playwright verts ; recette sur Shopware 6.7.2.2 et PrestaShop 9.0.2 | ✅ |
| B8 | [Relecture client et contrôle avant publication](docs/api/reviews.md). Tests d’intégration et Playwright verts | ✅ |
| B9 | [Epic](docs/api/assistant.md) propose blocs réutilisables, style et campagnes, et contrôle une page ; il ne programme jamais. Test avec le client MCP | ✅ |

## Outils éditoriaux

| Fonctionnalité | Mise en œuvre |
|---|---|
| [Rôles sur mesure](docs/api/editorial-tools.md) | Permissions par espace et affectation aux membres |
| [Recherche globale](docs/api/editorial-tools.md) | Contenus, blocs, médias et composants accessibles par Ctrl/⌘ K |
| [Édition responsive](docs/api/blocks.md) | Styles communs et variantes bureau, tablette et mobile |
| [Cadrage des images](docs/api/images.md) | Point d’intérêt du média ou de l’emplacement et format, sans nouveau fichier ([ADR-015](docs/adr/ADR-015-image-framing.md)) |
| [Champs personnalisés](docs/api/custom-fields.md) | Valeur JSON éditée par une page du site dans l’inspecteur ([ADR-016](docs/adr/ADR-016-custom-fields.md)) |

## P6 — Versions groupées

Spécification et ordre de travail : [HANDOFF.md](HANDOFF.md#reprendre-ici).

| ID | Travail à réaliser | Statut |
|---|---|---|
| R1 | Version sans date, publiée et annulée d’un coup (extension des campagnes) | ✅ |
| R2 | Modifier une page dans une version sans toucher au brouillon courant | ✅ |
| R3 | Aperçu du site entier dans une version | ✅ |
| R4 | Relecture client de toute la version | ✅ |
| R5 | Alerte et comparaison si la page en ligne a changé | ✅ |

## P5 — Mesurer et améliorer

| ID | Travail à réaliser | Statut |
|---|---|---|
| T1 | [Tests A/B sur le contenu](docs/api/experiments.md) : variantes dans l’éditeur, répartition réglable en direct, comptage anonyme, gagnant annoncé seulement s’il est fiable ([ADR-013](docs/adr/ADR-013-content-experiments.md)). Tests d’intégration et Playwright verts ; recette sur Shopware 6.7.2.2 (cache en production) et PrestaShop 9.0.2 | ✅ |
| T2 | Epic propose les variantes, lit les résultats et propose lancement, répartition et gagnant | ✅ |
| T3 | Objectifs panier et chiffre d’affaires en boutique (le moteur compte déjà les montants) | ⏭️ |

## P3 — Boutiques (Shopware)

Contenu éditorial dans les boutiques, sans e-commerce dans EpicCMS ([ADR-010](docs/adr/ADR-010-commerce-regions.md)).

| ID | Travail à réaliser | Statut |
|---|---|---|
| U1 | [Rendu HTML des contenus publiés](docs/integration/site.md#rendu-html-prêt-à-insérer-régions) : `<epic-region>` à racine fantôme déclarative, thème, ETag ; rendu Rust identique à `render-core.js` (références générées en CI) ; `epic-region.js` pour l’aperçu incrémental dans la racine fantôme. Tests d’intégration et Playwright verts | ✅ |
| U4 | Produits : type de champ `product`, blocs `products` et `product_item` du kit, connexion d’une boutique Shopware par espace (clé en écriture seule, garde SSRF, audit), recherche via la Store API et sélecteur dans l’inspecteur. Tests d’intégration verts | ✅ |
| U3 | [Plugin Shopware](docs/integration/shopware.md) : Twig, Shopping Experiences, aperçu encadré, webhook signé et cache | ✅ |
| U5 | Pages synchronisées avec URL canonique et SEO, retrait, tâche horaire, régions des fiches et catégories, aperçu universel | ✅ |
| U6 | Sélecteurs produits et catégories, grille dynamique, vignettes du thème dans les brouillons, recherche catalogue par Epic | ✅ |
| U7 | Invalidation par contenu, test de connexion, lien d’édition, CI et ZIP distincts pour Shopware 6.6.10.0 et 6.7.2.2. Recette locale et captures 31 à 40 | ✅ |
| U8 | Shopware 6.7.2.2 : cache HTTP en production, deux canaux et langues, panne et reprise, contrôle local du ZIP | ✅ |
| U9 | Recherche de catégories par Epic, propositions de pages, nouveautés, promotions, meilleures ventes, accès depuis les fiches et choix du canal d’aperçu | ✅ |
| U10 | [PrestaShop 9](docs/integration/prestashop.md) : catalogue, accueil et aperçu avec les cartes du thème ; refonte de Paramètres → Boutique | ✅ |
| U11 | [PrestaShop 9, module 0.2.0](docs/integration/prestashop.md#fiches-catégories-et-campagnes) : régions des fiches et catégories, pages `/campagnes/` avec SEO, cache de secours, webhook signé, choix de la boutique dans l’aperçu. Recette locale sur 9.0.2 | ✅ |

## P2 — Intégration frontend

| ID | Travail à réaliser | Statut |
|---|---|---|
| F8 | [Compatibilité des blocs avec le site](docs/integration/site.md#déclarer-les-blocs-pris-en-charge) : déclaration des versions exactes par le SDK, détection depuis l’aperçu, blocage de la publication, filtrage pour Epic et l’éditeur, `epiccms check` en CI ([ADR-007](docs/adr/ADR-007-site-block-compatibility.md)) | ✅ |
| F5 | [Types TypeScript](docs/integration/site.md#types-typescript) générés depuis les schémas : champs, blocs, types de contenu et versions ; téléchargement dans Composants, `epiccms types` et `--check` en CI | ✅ |
| F6 | [Exemples Next.js, Nuxt, Astro et Symfony/Twig](examples/README.md) : Delivery, aperçu (incrémental ou rechargement), blocs et thème publié `/globals/theme` ; recette Playwright des quatre exemples | ✅ |
| F7 | [Explorateur d’API](docs/api/explorer.md) intégré à l’administration : contrat OpenAPI servi, paramètres encodés, droits affichés, écritures confirmées, Delivery API avec jeton non enregistré, commande curl | ✅ |

## Phase 4 — Collaboration et sécurité

| # | Tâche | Statut |
|---|---|---|
| 4.4a | [Collaboration](docs/api/workflow.md#discussion-et-notifications) : assignations, commentaires, demandes de correction, notifications et historique des décisions | ✅ |
| 4.4b | Vue Kanban des contenus par étape, avec navigation au clavier | ⏭️ |
| 4.4c | [SSO OIDC optionnel](docs/runbooks/federation.md#oidc) : code + PKCE, comptes préassociés, fournisseur simulé en recette | ✅ |
| 4.4d | [PostgreSQL RLS](docs/runbooks/federation.md#postgresql-rls) : rôle HTTP dédié, isolation des données éditoriales et réutilisation des connexions | ✅ |
| 4.5 | [OAuth 2.1 pour MCP](docs/runbooks/federation.md#oauth-21-pour-mcp) : serveur d’autorisation externe, introspection simulée en recette et droits locaux révocables | ✅ |

## Stabilisation en parallèle (état au 2026-12-20)

- 4.3 : valider la [migration Storyblok](docs/api/storyblok.md) sur un espace réel et son frontend, y compris les médias, les traductions et la protection des modifications locales.
- Migration directe vers `time` terminée ; suivre [la dépendance transitive de `object_store` à `chrono`](docs/runbooks/development.md#dates-et-suivi-de-chrono-rustsec-2026-0543).
- [Sauvegardes concurrentes](docs/recette/RAPPORT.md#écritures-concurrentes--20-décembre-2026) : 1 200 écritures, p95 de 62,70 ms. Reste à suivre la mémoire sur plusieurs heures sous charge et à vérifier les autres parcours clavier et contrats HTTP.
