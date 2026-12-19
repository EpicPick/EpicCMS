# Passation — état au 2026-12-19

## Ce qui marche (vérifié)
- Image Docker construite, test [Compose local](docs/runbooks/deployment.md) réussi via Caddy en HTTPS. Projet de test démonté après vérification.
- `cargo test --workspace` : 61 tests réussis, dont OpenAPI, panne S3, publication programmée, conversion d’images et import Storyblok. Formatage, Clippy, `cargo deny check`, bridge et admin release validés.
- [Import Storyblok V3](docs/api/storyblok.md) : migration 0004 requise. Paramètres → Import Storyblok. Fichier local ou connexion Management API, synchronisation facultative par traduction. Tester avec `tests/fixtures/storyblok.json`. Connexion vérifiée sur serveur simulé ; à valider sur un espace réel. Les écritures sont transactionnelles par opération, pas sur l’ensemble de l’import. Adaptateur JS : `node --test examples/storyblok-migration/adapter.test.mjs` (2 tests réussis).
- [Images WebP et AVIF](docs/api/images.md) : migration 0003 et worker requis. Conversion des JPEG et PNG statiques existants et nouveaux, liens dans la médiathèque et sélection par taille sur le site de démo.
- [Publication programmée](docs/api/publication.md) : migration 0002 et worker requis. Le nom public vient du titre publié ou, à défaut, du chemin. Purger les éventuels caches HTTP externes de l’ancienne version.
- Playwright : 17/17 sur une base dédiée, avec texte riche, navigation clavier dans les composants, aperçu, import Storyblok et contrat OpenAPI de sauvegarde. Exécuter `npm ci` avant Trunk. Les exemples de rendu du site sont décrits dans le [runbook](docs/runbooks/development.md).
- Benchmark Delivery : 149 465 requêtes sans erreur ; restauration, indisponibilité S3 et redémarrage du worker vérifiés. Détail et protocole : [rapport de recette](docs/recette/RAPPORT.md).
- Démarrage : voir README « Démarrage rapide ». Identifiants de démo : `var/demo-credentials.json` (git-ignoré, générés par `seed-demo`).

## Reprendre ici

**Prochaine fonctionnalité proposée : [4.4 — workflows éditoriaux](ROADMAP.md#phase-4--suite-du-produit-hors-mvp).** Développement non commencé.

1. Examiner le circuit actuel dans `crates/application/src/contents.rs`, les droits dans `crates/domain/src/auth.rs` et les règles de [publication programmée](docs/api/publication.md). Conserver le fonctionnement actuel pour les espaces sans workflow personnalisé.
2. Définir les étapes et transitions autorisées par rôle. Exemple à valider : brouillon → relecture → validation client → prêt à publier. Distinguer l’état du brouillon de la révision déjà publique.
3. Vérifier qu’une validation concerne la bonne langue et la bonne révision, y compris lors d’une publication programmée. Couvrir les refus, les modifications après validation et l’isolation des espaces par des tests PostgreSQL et Playwright.
4. Prévoir ensuite la collaboration et le Kanban (4.4a–b), puis OIDC, RLS et OAuth 2.1 pour MCP (4.4c–4.5).

## Vérifications et stabilisation en parallèle

La migration 0004 est appliquée sur la démo locale. Pour la recette Storyblok réelle, utiliser un espace EpicCMS de test et un frontend autorisé. Vérifier le rendu, les liens, les médias et les traductions, puis modifier un brouillon local et confirmer sa protection au réimport.

1. Après publication des commits, confirmer GitHub Actions : le run de `d786a41` a échoué sur le formatage du test OpenAPI, corrigé localement.
2. Démarrer les tests de compatibilité des dates selon le [plan de remplacement de chrono](docs/runbooks/development.md#plan-de-remplacement-de-chrono-rustsec-2026-0543). La dépendance est aussi transitive via SQLx et `object_store`.
3. Sauvegarde : p95 de 54,85 ms sur 300 écritures, pic de 35,45 Mo en cinq minutes. Étendre la mesure sous concurrence et sur plusieurs heures. Poursuivre les tests clavier et les contrats OpenAPI au-delà de la création et de la sauvegarde.

## Pièges connus
- Windows : arrêter `epiccms.exe` avant `cargo build` (binaire verrouillé).
- Après `trunk build`, la CSP se met à jour en ≤ 30 s.
- Limite de connexion (10/min/IP) : `EPICCMS_RATE_LOGIN=120` dans `.env` pour la recette.
- MinIO indisponible publiquement → RustFS (ADR-002 §2.1) ; créer le bucket via `curl --aws-sigv4`.
- Admin hors workspace Cargo (`crates/admin`, cible wasm, son propre Cargo.lock).
- `seed-demo --output` réécrit aussi les configurations des exemples dans le répertoire courant. Pour un benchmark, lancer le seed depuis `var/` comme dans le rapport.
