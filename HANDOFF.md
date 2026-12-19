# Passation — état au 2026-12-19

## Ce qui marche (vérifié)
- Image Docker construite, test [Compose local](docs/runbooks/deployment.md) réussi via Caddy en HTTPS. Projet de test démonté après vérification.
- `cargo test --workspace` : 52 tests réussis, dont OpenAPI et panne S3. Formatage, Clippy, `cargo deny check`, bridge et admin release validés.
- Playwright : 14/14 sur une base dédiée, avec éditeur visuel de texte riche et aperçu des composants. Exécuter `npm ci` avant Trunk. Les exemples de rendu du site sont décrits dans le [runbook](docs/runbooks/development.md).
- Benchmark Delivery : 149 465 requêtes sans erreur ; restauration, indisponibilité S3 et redémarrage du worker vérifiés. Détail et protocole : [rapport de recette](docs/recette/RAPPORT.md).
- Démarrage : voir README « Démarrage rapide ». Identifiants de démo : `var/demo-credentials.json` (git-ignoré, générés par `seed-demo`).

## Reprendre ici
1. Après publication des commits, confirmer GitHub Actions : le run de `d786a41` a échoué sur le formatage du test OpenAPI, corrigé localement.
2. Planifier le remplacement de `chrono`, non maintenu (exception ciblée dans `deny.toml`).
3. Mesurer le p95 de sauvegarde et la mémoire sur la durée, compléter les tests d’accessibilité et de conformité OpenAPI (corps et codes HTTP).

## Pièges connus
- Windows : arrêter `epiccms.exe` avant `cargo build` (binaire verrouillé).
- Après `trunk build`, la CSP se met à jour en ≤ 30 s.
- Limite de connexion (10/min/IP) : `EPICCMS_RATE_LOGIN=120` dans `.env` pour la recette.
- MinIO indisponible publiquement → RustFS (ADR-002 §2.1) ; créer le bucket via `curl --aws-sigv4`.
- Admin hors workspace Cargo (`crates/admin`, cible wasm, son propre Cargo.lock).
- `seed-demo --output` réécrit aussi les configurations des exemples dans le répertoire courant. Pour un benchmark, lancer le seed depuis `var/` comme dans le rapport.
