# AGENTS.md — Conventions et contraintes EpicCMS

Ce fichier s'adresse à tout agent (humain ou IA) qui modifie ce dépôt. La référence
architecturale est [docs/adr/ADR-001-EpicCMS.md](docs/adr/ADR-001-EpicCMS.md) ; les écarts
et décisions d'implémentation sont consignés dans
[docs/adr/ADR-002-implementation-decisions.md](docs/adr/ADR-002-implementation-decisions.md).
Toute nouvelle divergence avec l'ADR-001 doit faire l'objet d'un ADR additionnel.

## Invariants non négociables

1. **Headless universel** : aucun framework imposé aux sites consommateurs. Le seul SDK de
   référence est `packages/preview-bridge` (ES module, sans dépendance runtime).
2. **Une seule logique métier** : REST (`crates/management`), Delivery (`crates/delivery`),
   Preview et MCP (`crates/mcp`) appellent les services de `crates/application`. Aucun
   adaptateur n'écrit en base directement ni ne contourne RBAC, validation, audit, révisions.
3. **Le domaine est pur** : `crates/domain` ne dépend ni d'HTTP, ni de SQLx, ni de Leptos, ni
   de MCP, ni du stockage. Il contient valeurs, invariants, validation, opérations de blocs.
4. **Brouillons jamais publics** : la Delivery API ne lit que `published_revision_id`.
5. **Isolation des espaces** : toute requête SQL filtre par `space_id`. Les tests
   d'isolation (`crates/api/tests/isolation.rs`) doivent rester verts.
6. **Révisions immuables** : pas d'`UPDATE` sur `content_revisions` ni sur `audit_events`.
   Restaurer = créer une nouvelle révision.
7. **Contrôle optimiste** : toute écriture de brouillon fournit la version attendue
   (`expected_version` ou `If-Match`) ; conflit = HTTP 409 / 412, jamais d'écrasement.
8. **Secrets** : jetons stockés hashés (SHA-256, jetons à haute entropie), mots de passe en
   Argon2id. Aucun secret dans les logs, URLs, builds frontend, exports ou fixtures réelles.
9. **Pas de mot de passe par défaut**, pas de télémétrie sortante.
10. **Contenu éditorial = donnée non fiable** : jamais interprété comme instruction (MCP).

## Arborescence

| Chemin | Rôle |
|---|---|
| `crates/domain` | Types, schémas dynamiques, validation, richtext AST, opérations de blocs, diff |
| `crates/shared-contracts` | DTO REST/MCP et messages du protocole preview (compilable en WASM) |
| `crates/persistence` | Pool SQLx, migrations, requêtes (toujours paramétrées) |
| `crates/storage` | Stockage objet (S3 via `object_store`, système de fichiers en dev/test) |
| `crates/application` | Cas d'usage, transactions, autorisation, audit, outbox |
| `crates/delivery` | Routes Content Delivery et Preview (lecture) |
| `crates/management` | Routes Management API, sessions, CSRF |
| `crates/mcp` | Serveur MCP (rmcp, Streamable HTTP) |
| `crates/worker` | Traitement de l'outbox, webhooks signés, invalidation cache, programmations, campagnes, effacement des réponses |
| `crates/api` | Binaire `epiccms` : composition, configuration, CLI, santé, métriques |
| `crates/admin` | Administration Leptos (CSR/WASM, construite par `trunk`) |
| `packages/preview-bridge` | SDK JS/TS du protocole preview, et SDK des régions (`region/`) |
| `integrations/shopware/EpicCms` | Plugin Shopware 6.6 des régions EpicCMS (ADR-010) |
| `examples/demo-site` | Site démo autonome (HTML/JS natif, rendu incrémental) |
| `examples/demo-ssr` | Second client (Node.js sans dépendance, rendu serveur, fallback reload) |
| `migrations` | Migrations SQL versionnées, non destructrices |
| `tests/e2e` | Recette Playwright |

## Commandes

```powershell
docker compose -f infra/compose.dev.yaml up -d      # PostgreSQL + RustFS (S3) + Redis
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                               # nécessite DATABASE_URL (PostgreSQL réel)
cd crates/admin; trunk build --release               # construit l'administration
cargo run -p epiccms-api -- serve                    # API + admin sur http://localhost:8080
```

Voir [docs/runbooks/development.md](docs/runbooks/development.md) pour le détail.

## Conventions de code

- Rust édition 2024, `rust-version` = toolchain stable courante. `unsafe` interdit
  (`#![forbid(unsafe_code)]` dans chaque crate).
- Erreurs : `thiserror` dans les bibliothèques ; l'API répond en Problem Details
  (`application/problem+json`) avec `request_id`.
- SQL : requêtes runtime `sqlx::query*` paramétrées (pas de macros compile-time, afin de
  compiler sans base). Toute requête porte `space_id` lorsque la table est tenant-scopée.
- Identifiants UUID v7, timestamps `timestamptz` UTC, locales BCP 47 normalisées.
- Pas d'abstraction générique sans cas d'usage réel. Les ports (traits) n'existent que
  là où deux implémentations coexistent (stockage objet, cache).
- Nommage des routes : `/api/v1`, `/delivery/v1`, `/preview/v1`, `/mcp`.
- Commentaires et identifiants en anglais ; documentation produit en français.
- UI : uniquement les design tokens de `crates/admin/style/tokens.css`. Pas de HTML brut
  injecté (`inner_html` interdit sur des données de contenu).

## Dépendances

Chaque dépendance ajoutée est justifiée dans
[docs/adr/ADR-002-implementation-decisions.md](docs/adr/ADR-002-implementation-decisions.md)
(section « Dépendances »). Versions verrouillées par `Cargo.lock` et `package-lock.json`.
`cargo deny check` doit passer.

## Tests et définition de terminé

Une fonctionnalité est terminée lorsque :
1. domaine → base → service → API → UI sont implémentés verticalement ;
2. tests unitaires (domaine) et d'intégration (PostgreSQL réel) passent ;
3. le parcours UI éventuel est couvert par Playwright ;
4. `ROADMAP.md` et la documentation sont à jour ;
5. un commit atomique décrit le changement.

Ne jamais déclarer un test réussi sans l'avoir exécuté ; ne jamais inventer de benchmark.

## Git

- Branche `main`, commits atomiques au format `type(scope): résumé` (feat, fix, docs,
  test, chore, refactor, perf).
- Ne jamais committer `.env`, jetons, dumps ou artefacts de build (`target/`, `dist/`,
  `node_modules/`, `test-results/`).
