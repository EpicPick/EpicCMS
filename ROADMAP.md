# ROADMAP EpicCMS

Légende : ✅ fait et testé · 🟡 en cours · ⬜ à faire · ⏭️ reporté (phase 4)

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
| 0.9 | CI GitHub Actions (fmt, clippy, test, build WASM, audit, e2e) | 🟡 |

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
| 4.4a | Collaboration : assignations, commentaires, demandes de correction, notifications et historique des décisions | ⏭️ |
| 4.4b | Vue Kanban des contenus par étape, avec navigation au clavier | ⏭️ |
| 4.4c | Authentification unique (SSO) avec OIDC optionnel | ⏭️ |
| 4.4d | Isolation des espaces par politiques PostgreSQL RLS | ⏭️ |
| 4.5 | OAuth 2.1 pour MCP : autorisations limitées et révocables | ⏭️ |

## Reste à faire (état au 2026-12-19)

- 0.9 : confirmer la CI GitHub après publication des correctifs (formatage OpenAPI, audit bloquant, ajout de Playwright).
- 4.3 : valider la [migration Storyblok](docs/api/storyblok.md) sur un espace réel et son frontend, y compris les médias, les traductions et la protection des modifications locales.
- Remplacer `chrono` (dérogation RUSTSEC-2026-0543 dans `deny.toml`).
- Étendre les tests de mémoire sur plusieurs heures et sous concurrence, vérifier les autres parcours clavier et contrats HTTP. Voir le [rapport de recette](docs/recette/RAPPORT.md).
