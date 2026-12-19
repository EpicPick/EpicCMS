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
