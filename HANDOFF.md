# Passation — état au 2026-12-19

## Ce qui marche (vérifié)
- Backend complet (domaine, persistance, S3, application, REST, Delivery, Preview, MCP, worker) : `cargo test --workspace` vert, clippy propre.
- Admin Leptos + éditeur visuel : `npx playwright test -c tests/e2e/playwright.config.ts` → 12/12 (scénario ADR §13, conflits, sécurité postMessage, second client SSR, permissions). Latence édition→iframe mesurée ≈ 50 ms.
- Démarrage : voir README « Démarrage rapide ». Identifiants de démo : `var/demo-credentials.json` (git-ignoré, générés par `seed-demo`).

## Reprendre ici
1. `cargo test -p epiccms-api --test openapi` (nouveau, non exécuté).
2. Benchmark : `target/release/epiccms serve` (env `.env`), puis `node tests/bench/seed.mjs` et `node tests/bench/load.mjs 30 100 0.7` ; refaire sans `EPICCMS_REDIS_URL` pour « sans cache ». Consigner les chiffres réels.
3. Résilience : arrêter RustFS → `/health/ready` doit passer 503, Delivery JSON continuer ; redémarrage worker ; exercice backup/restore (`docs/runbooks/backup-restore.md`).
4. Rédiger `docs/recette/RAPPORT.md` (statut réel par scénario, captures `docs/recette/captures/`, bugs restants).
5. Exécuter la CI, ajouter `deny.toml`, construire `infra/Dockerfile` et tester `infra/compose.yaml`.

## Pièges connus
- Windows : arrêter `epiccms.exe` avant `cargo build` (binaire verrouillé).
- Après `trunk build`, la CSP se met à jour en ≤ 30 s.
- Limite de connexion (10/min/IP) : `EPICCMS_RATE_LOGIN=120` dans `.env` pour la recette.
- MinIO indisponible publiquement → RustFS (ADR-002 §2.1) ; créer le bucket via `curl --aws-sigv4`.
- Admin hors workspace Cargo (`crates/admin`, cible wasm, son propre Cargo.lock).
