# Passation — état au 2026-12-19

## Ce qui marche (vérifié)
- Image Docker construite, test [Compose local](docs/runbooks/deployment.md) réussi via Caddy en HTTPS. Projet de test démonté après vérification.
- `cargo test --workspace` : 78 tests réussis, dont circuits éditoriaux et publication programmée. Formatage, Clippy workspace et WASM, `cargo deny check` et admin release validés.
- [4.4 — Circuits de validation](docs/api/workflow.md) terminée. Migration 0005 appliquée sur la démo, serveur relancé et `/health/ready` vérifié. Paramètres → Validation : circuit facultatif par espace, de 2 à 8 étapes. Une nouvelle révision réinitialise la validation de la langue concernée.
- [Import Storyblok V3](docs/api/storyblok.md) : migration 0004 requise. Paramètres → Import Storyblok. Fichier local ou connexion Management API, synchronisation facultative par traduction. Tester avec `tests/fixtures/storyblok.json`. Connexion vérifiée sur serveur simulé ; à valider sur un espace réel. Les écritures sont transactionnelles par opération, pas sur l’ensemble de l’import. Adaptateur JS : `node --test examples/storyblok-migration/adapter.test.mjs` (2 tests réussis).
- [Images WebP et AVIF](docs/api/images.md) : migration 0003 et worker requis. Conversion des JPEG et PNG statiques existants et nouveaux, liens dans la médiathèque et sélection par taille sur le site de démo.
- [Publication programmée](docs/api/publication.md) : migration 0002 et worker requis. Le nom public vient du titre publié ou, à défaut, du chemin. Purger les éventuels caches HTTP externes de l’ancienne version.
- Playwright : 21/21 (serveur en `EPICCMS_ASSISTANT=simulated`), dont la bibliothèque de composants, l’assistant de bloc et Epic en mode simulé (serveur lancé avec `EPICCMS_ASSISTANT=simulated`) ; 18/18 auparavant sur une base dédiée, dont le parcours configuration → validation → publication → nouvelle révision. Exécuter `npm ci` avant Trunk. Voir le [runbook](docs/runbooks/development.md).
- Benchmark Delivery : 149 465 requêtes sans erreur ; restauration, indisponibilité S3 et redémarrage du worker vérifiés. Détail et protocole : [rapport de recette](docs/recette/RAPPORT.md).
- Démarrage : voir README « Démarrage rapide ». Identifiants de démo : `var/demo-credentials.json` (git-ignoré, générés par `seed-demo`).

## Reprendre ici

**Priorité décidée : IA en premier.** Voir la [roadmap](ROADMAP.md#p0--ia-dans-léditeur) et l’[ADR-003](docs/adr/ADR-003-editor-assistant.md).

1. **F1 — assistant de bloc (✅)** et **F0 — Epic, assistant conversationnel (✅)** : [documentation](docs/api/assistant.md), [ADR-003](docs/adr/ADR-003-editor-assistant.md), [ADR-004](docs/adr/ADR-004-epic-chat-cli.md).
   - Epic : bouton « Demander à Epic » dans toute l’admin (`crates/admin/src/epic.rs`, mascotte en blocs). Le modèle lit via `/assistant-mcp` (`crates/mcp/src/assistant.rs`) et ne fait que mettre en attente un plan (`crates/application/src/agent.rs`) ; la personne applique ou refuse. Fournisseurs dans `crates/application/src/agent_local.rs` : `simulated`, `claude-code` (`claude -p`, sans outil, MCP strict), `opencode` (expérimental).
   - Vérifié : tests d’intégration `crates/api/tests/agent.rs` (vrai client MCP, jeton révoqué après la requête, isolation, droits, conflit, composants, audit) et `assistant.rs`.
   - Recette : `assistant.spec.ts` et `epic.spec.ts` verts ; le serveur de démo tourne en `EPICCMS_ASSISTANT=simulated`.
   - **Reste** : (b) Claude Code : essai réel réussi (page, FAQ, version anglaise) avec `EPICCMS_ASSISTANT=claude-code` et `EPICCMS_ASSISTANT_COMMAND=C:\Users\33650\.local\bin\claude.exe` ; le serveur de démo tourne dans ce mode ; (c) opencode : lancement et connexion MCP vérifiés sur ce poste, mais aucun modèle n'a répondu (Ollama arrêté, quota ChatGPT atteint, clé Qwen absente de l'environnement ; voir « En cas de 503 » dans la doc). Refaire l'essai avec `EPICCMS_ASSISTANT=opencode`, `EPICCMS_ASSISTANT_COMMAND=<chemin de opencode.exe>` et un modèle disponible ; (d) lire les conditions d’utilisation de l’abonnement avant un usage client.
2. **Avant un usage client** : accord par espace sur les données envoyées au modèle, quotas, et déploiement du CLI dans le conteneur (ADR-004, points à surveiller).
3. Limites connues de F1 : richtext exclu ; une seule consigne à la fois, sans historique de conversation.
3b. **C3a — bibliothèque de composants (✅)** : [documentation](docs/api/library.md), [ADR-005](docs/adr/ADR-005-component-library.md). Kit `crates/application/kits/starter.json` (55 composants, 8 dossiers), installation `crates/application/kits.rs`, migration 0006 (dossier, icône, mots-clés), sélecteur de blocs `crates/admin/src/editor/tree.rs`, dossiers `crates/admin/src/library.rs`, moteur de rendu commun `examples/demo-site/render-core.js` et `blocks.css`. Tests : `crates/api/tests/kits.rs`, `tests/e2e/library.spec.ts`. Suite : modèles de pages (C3b).
4. Ensuite : génération de sections et pages (F3), traduction (F2), SEO (F4), modèles réutilisables et duplication d’espaces (C3, E1, E2), puis outils frontend (F5–F7).

**Reporté :** 4.4a–4.5. Pour reprendre la collaboration, partir de `crates/application/src/editorial.rs`, des événements `workflow.transitioned` et de `crates/admin/src/editor/workflow.rs`. Tests : `crates/api/tests/workflow.rs` et `tests/e2e/workflow.spec.ts`.

## Vérifications et stabilisation en parallèle

Pour la recette Storyblok réelle, utiliser un espace EpicCMS de test et un frontend autorisé. Vérifier le rendu, les liens, les médias et les traductions, puis modifier un brouillon local et confirmer sa protection au réimport.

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
