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

### Plan de remplacement de chrono (RUSTSEC-2026-0543)

Inventaire du 19 décembre : 24 fichiers Rust utilisent `chrono::`. Les dépendances
directes concernent le domaine, les contrats, la persistance, l’application, Management,
le worker, l’API et l’admin. `cargo tree -i chrono --depth 1` signale aussi SQLx et
`object_store` ; la suppression des imports seuls laisserait la dépendance transitive.

1. Figer les cas limites avant migration : RFC 3339 en UTC avec fractions et décalages,
   aller-retour PostgreSQL `timestamptz` à la microseconde, dates sans heure, expiration
   de jetons, délais du worker et conversion locale du navigateur. Vérifier les exports
   et les contrats REST/MCP sur des données de test existantes.
2. Évaluer `time` (déjà transitif côté serveur) avec SQLx et WASM. Exiger une
   sérialisation RFC 3339 explicite pour les instants, préserver le format des dates
   civiles et valider sur les deux cibles avant de décider de la dépendance.
3. Migrer ensemble les DTO et leurs conversions SQLx, puis les calculs applicatifs
   et l’admin. Ne pas modifier les colonnes PostgreSQL ni réécrire les révisions.
4. Réexaminer les fonctionnalités Cargo et versions de `object_store` et SQLx.
   Vérifier les deux verrous par `cargo tree -i chrono` et
   `cargo tree --manifest-path crates/admin/Cargo.toml --target wasm32-unknown-unknown -i chrono`.
   Retirer la dérogation quand les deux graphes sont exempts de `chrono`, puis relancer
   `cargo deny check`, les tests PostgreSQL, la compilation WASM et Playwright.
