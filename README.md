# EpicCMS

CMS headless visuel, auto-hébergé et « AI-native », écrit en Rust.

- **Headless universel** : contenus servis en JSON par une Content Delivery API ; aucun framework
  imposé aux sites (démos en HTML/JS natif et en Node.js SSR).
- **Éditeur visuel** : le vrai site client dans une iframe, arbre de blocs, inspecteur
  contextuel, glisser-déposer et clavier, autosave avec contrôle de conflits, aperçu
  desktop/tablette/mobile, mode formulaire, historique et diff.
- **Schémas dynamiques versionnés** (18 types de champs), migrations explicites avec dry-run.
- **[Import Storyblok](docs/api/storyblok.md)** : Management API ou JSON/ZIP, correspondances, synchronisation des brouillons avec protection des modifications locales et [adaptateur de rendu](examples/storyblok-migration/adapter.mjs).
- **[Images WebP et AVIF](docs/api/images.md)** : conversion automatique des JPEG et PNG statiques, avec conservation du fichier original.
- **Révisions immuables**, publication immédiate ou [programmée](docs/api/publication.md) d'une révision exacte, restauration, multilingue avec
  repli explicite, SEO, redirections, sitemap.
- **Serveur MCP natif** (Streamable HTTP) adossé aux mêmes services que l'API REST : 26 outils,
  dry-run, idempotence, refus de publication par défaut, approbation humaine liée au hash.
- **Sécurité** : RBAC par espace, jetons à scopes hashés, CSRF, CSP stricte, isolation des
  espaces testée, médias vérifiés par signature binaire, webhooks HMAC avec garde SSRF, audit
  append-only, aucune télémétrie.

Architecture et décisions : [ADR-001](docs/adr/ADR-001-EpicCMS.md),
[ADR-002](docs/adr/ADR-002-implementation-decisions.md). Conventions : [AGENTS.md](AGENTS.md).
Avancement : [ROADMAP.md](ROADMAP.md). Recette : [docs/recette/RAPPORT.md](docs/recette/RAPPORT.md).

## Démarrage rapide (développement)

Prérequis : Rust stable (≥ 1.88), cible `wasm32-unknown-unknown`, `trunk`, Node.js ≥ 20, Docker.

```powershell
docker compose -f infra/compose.dev.yaml up -d
curl.exe --aws-sigv4 "aws:amz:us-east-1:s3" --user "epiccms-dev:epiccms-dev-secret" -X PUT http://127.0.0.1:9000/epiccms
copy .env.example .env   # puis renseigner EPICCMS_SECRET_KEY (≥ 32 caractères aléatoires)
npm ci; npm run build:bridge
cd crates/admin; trunk build; cd ../..
cargo run -p epiccms-api -- migrate
cargo run -p epiccms-api -- seed-demo     # identifiants générés dans var/demo-credentials.json
cargo run -p epiccms-api -- serve         # http://localhost:8080
node examples/demo-site/server.mjs        # site démo, http://localhost:4000
node examples/demo-ssr/server.mjs         # second client SSR, http://localhost:4100
```

Sans données de démonstration, créer le premier administrateur (aucun mot de passe par défaut) :

```powershell
$env:EPICCMS_ADMIN_PASSWORD = "<mot de passe fort>"; cargo run -p epiccms-api -- create-admin --email admin@exemple.com
```

## Tests

```powershell
cargo test --workspace                                   # unitaires + intégration (PostgreSQL réel)
npx playwright test -c tests/e2e/playwright.config.ts    # recette navigateur (stack démarrée + seed)
# Benchmark Delivery sur base dédiée : voir docs/recette/RAPPORT.md (limites, Redis et peuplement).
```

## Documentation

| Sujet | Document |
|---|---|
| Installation, variables, production Docker Compose | [docs/runbooks/deployment.md](docs/runbooks/deployment.md) |
| Développement local | [docs/runbooks/development.md](docs/runbooks/development.md) |
| Sauvegarde et restauration | [docs/runbooks/backup-restore.md](docs/runbooks/backup-restore.md) |
| Intégrer un site (Delivery, Preview Bridge) | [docs/integration/site.md](docs/integration/site.md) |
| Configurer un agent MCP | [docs/integration/mcp.md](docs/integration/mcp.md) |
| API (OpenAPI 3.1) | [docs/api/openapi.yaml](docs/api/openapi.yaml), servie sur `/api/v1/openapi.yaml` |
| Richtext (AST) | [docs/api/richtext.md](docs/api/richtext.md) |
| Modèles de pages et duplication d’espaces | [docs/api/templates.md](docs/api/templates.md) |
| Modèle de menaces | [docs/security/threat-model.md](docs/security/threat-model.md) |
| Design system et maquettes | [docs/design/design-system.md](docs/design/design-system.md) |
| Client HTTP indépendant | [examples/integration/fetch-content.sh](examples/integration/fetch-content.sh) |

## Licence

Non déterminée (voir ADR-001 §2) : aucun droit de réutilisation n'est accordé à ce stade.
