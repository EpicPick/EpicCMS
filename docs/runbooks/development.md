# Développement local

1. `docker compose -f infra/compose.dev.yaml up -d` — PostgreSQL 17 (5432), RustFS S3 (9000), Redis (6379), liés à 127.0.0.1.
2. Créer le bucket : `curl --aws-sigv4 "aws:amz:us-east-1:s3" --user epiccms-dev:epiccms-dev-secret -X PUT http://127.0.0.1:9000/epiccms`.
3. `cp .env.example .env` et générer `EPICCMS_SECRET_KEY` (`node -e "console.log(require('crypto').randomBytes(36).toString('base64url'))"`).
4. Bash : `set -a; source .env; set +a`. PowerShell : définir les variables (`Get-Content .env | % { if ($_ -match '^(\w+)=(.*)$') { Set-Item "env:$($matches[1])" $matches[2] } }`).
5. `npm ci && npm run build:bridge` puis `cd crates/admin && trunk build` (ou `trunk watch`).
6. `cargo run -p epiccms-api -- migrate`, `seed-demo`, `serve`.

Le binaire `epiccms` expose : `serve` (HTTP + worker intégré si `EPICCMS_EMBEDDED_WORKER=true`), `worker`,
`migrate`, `create-admin --email`, `seed-demo [--output]`.

Les tests d'intégration créent une base PostgreSQL par test (`#[sqlx::test]`) : il suffit que `DATABASE_URL`
pointe vers un serveur où l'utilisateur peut créer des bases. Le test Redis est ignoré si
`EPICCMS_REDIS_URL` n'est pas défini.

Pour la recette Playwright, démarrer `serve` avec `EPICCMS_ASSISTANT=simulated` :
`assistant.spec.ts` et `epic.spec.ts` vérifient l'[assistant IA](../api/assistant.md) avec le
fournisseur local, sans réseau. Pour essayer Claude Code sur votre poste :
`EPICCMS_ASSISTANT=claude-code` (le `claude` installé doit être connecté).

Après une reconstruction de l'admin (`trunk build`), l'empreinte CSP du script inline est recalculée
automatiquement (cache de 30 s).

### Édition et exemples de composants

Exécuter `npm ci` à la racine avant Trunk : le hook `pre_build` assemble les scripts
de l’éditeur de texte riche et de l’aperçu. Ces scripts sont propres à l’administration.

Dans **Composants**, la sélection affiche un exemple sous les champs. Pour fournir le
rendu de son site, héberger `/epic-components.html` sur l’origine de prévisualisation
autorisée, distincte de l’administration. La page reçoit `{type: "epic:example", key}`
par `postMessage`. Vérifier `event.source === parent` et l’origine exacte de l’admin.
Rendre un exemple local puis répondre à cette même origine avec
`{type: "epic:example-ready", key, height}` (hauteur en pixels). Voir
[`epic-components.js`](../../examples/demo-site/epic-components.js).

Seule la clé est envoyée. L’exemple utilise les styles et des données de démonstration
du site ; il ne reflète pas les valeurs d’un brouillon. Sans exemple, l’administration
affiche une maquette basée sur les champs. Aucune intégration n’est obligatoire.

### Contrats de sauvegarde

`npx playwright test -c tests/e2e/playwright.config.ts openapi.spec.ts` lit la spécification
servie par `/api/v1/openapi.yaml` et crée une page de test dans l’espace de démonstration
`atelier`. Utiliser une base de recette. Après modification du YAML, reconstruire et
redémarrer l’API : la spécification est intégrée à la compilation par `include_str!`.
Le test contrôle le statut, le type MIME, le schéma JSON et la cohérence des en-têtes
`ETag` ou `X-Request-Id`. Les variantes de chaque opération de bloc restent validées
par le domaine.

### Dates et suivi de chrono (RUSTSEC-2026-0543)

Le domaine, les contrats, SQLx et l’admin utilisent `time`. Pour les instants,
utiliser `OffsetDateTime` et `#[serde(with = "time::serde::rfc3339")]` (variante
`::option` avec `default` pour un champ facultatif). Dans `json!`, formater
explicitement en RFC 3339. PostgreSQL conserve les colonnes `timestamptz` et
leur précision à la microseconde ; aucune réécriture des révisions.

Au 20 décembre, `cargo tree -i chrono --depth 2` montre encore `object_store`
0.14.3, qui exige `chrono` sans option de désactivation. L’admin en est exempt :
`cargo tree --manifest-path crates/admin/Cargo.toml --target wasm32-unknown-unknown -i chrono`
ne trouve aucun paquet correspondant. `cargo deny check` passe sans dérogation :
son contrôle des dépendances non maintenues est limité par défaut aux dépendances
directes du workspace. Vérifier les deux graphes à chaque mise à jour du stockage.
