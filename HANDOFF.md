# Passation — état au 2026-12-19

## Ce qui marche (vérifié)
- Démo : migration 0007 appliquée, sept modèles installés dans `atelier`, serveur relancé en `EPICCMS_ASSISTANT=claude-code`, `/health/ready` vérifié. Le parcours Epic avec modèle a été testé via le client MCP scénarisé.
- Image Docker construite, test [Compose local](docs/runbooks/deployment.md) réussi via Caddy en HTTPS. Projet de test démonté après vérification.
- `cargo test --workspace` : 87 tests réussis. Formatage, Clippy workspace et WASM, `cargo deny check` et admin release validés.
- F3 : `crates/application/src/agent/site.rs` compile `propose_site` en brouillons. Retouche via `previousSite` et `get_site`, aperçu et téléchargement HTML dans `crates/admin/template-preview.js`. Le test MCP scénarisé couvre la retouche, l’isolation et les conflits. Claude Code a rejoint le serveur MCP mais son quota a empêché la génération réelle le 19 décembre.
- [4.4 — Circuits de validation](docs/api/workflow.md) terminée. Migration 0005 appliquée sur la démo, serveur relancé et `/health/ready` vérifié. Paramètres → Validation : circuit facultatif par espace, de 2 à 8 étapes. Une nouvelle révision réinitialise la validation de la langue concernée.
- [Import Storyblok V3](docs/api/storyblok.md) : migration 0004 requise. Paramètres → Import Storyblok. Fichier local ou connexion Management API, synchronisation facultative par traduction. Tester avec `tests/fixtures/storyblok.json`. Connexion vérifiée sur serveur simulé ; à valider sur un espace réel. Les écritures sont transactionnelles par opération, pas sur l’ensemble de l’import. Adaptateur JS : `node --test examples/storyblok-migration/adapter.test.mjs` (2 tests réussis).
- [Images WebP et AVIF](docs/api/images.md) : migration 0003 et worker requis. Conversion des JPEG et PNG statiques existants et nouveaux, liens dans la médiathèque et sélection par taille sur le site de démo.
- [Publication programmée](docs/api/publication.md) : migration 0002 et worker requis. Le nom public vient du titre publié ou, à défaut, du chemin. Purger les éventuels caches HTTP externes de l’ancienne version.
- Playwright : six tests (`epic.spec.ts`, `templates.spec.ts`, `openapi.spec.ts`) vérifiés sur une copie de la base de démo en `EPICCMS_ASSISTANT=simulated`. Exécuter `npm ci` avant Trunk. Voir le [runbook](docs/runbooks/development.md).
- Benchmark Delivery : 149 465 requêtes sans erreur ; restauration, indisponibilité S3 et redémarrage du worker vérifiés. Détail et protocole : [rapport de recette](docs/recette/RAPPORT.md).
- Démarrage : voir README « Démarrage rapide ». Identifiants de démo : `var/demo-credentials.json` (git-ignoré, générés par `seed-demo`).

## Reprendre ici

**Suite proposée : F3, évaluer la qualité d’un site et de ses retouches avec Claude Code**, puis F2 et F4. Voir la
[roadmap](ROADMAP.md). F6 inclut désormais l’exemple Symfony/Twig demandé.

**C3b, E1 et E2** : [modèles de pages et d’espaces](docs/api/templates.md),
[ADR-006](docs/adr/ADR-006-templates.md). Tests : `crates/api/tests/templates.rs`,
`crates/api/tests/agent.rs` et `tests/e2e/templates.spec.ts` (crée un espace ;
utiliser une base de recette).

Limite : duplication synchrone via ZIP en mémoire, plusieurs transactions. En cas
d’erreur, vérifier l’espace cible. Les modèles invalides sont ignorés et leurs
clés figurent dans `space.duplicated`. Les anciens articles sans `sections`
conservent le corps riche du modèle `article-blog`.

Points d’entrée :
- `migrations/0007_templates.sql` : table `content_templates` (clé unique par espace) et colonne `spaces.is_template`.
- Domaine `crates/domain/src/templates.rs` : `instantiate` (nouveaux identifiants de blocs) et `key_from`/`valid_key`, avec des tests.
- Stockage `crates/persistence/src/templates.rs` : `list`, `find`, `insert`, `delete`, `set_space_template` et `count_for_insert`.
- Service `crates/application/src/templates.rs` : `list`, `create` (depuis un contenu `from`, ou depuis un `document`), `delete` et `insert_described` (pour les kits).
- `contents::create` accepte `template` (clé ou identifiant). Le type de contenu doit correspondre, le titre prend le nom de la nouvelle page, et `fields` surcharge le modèle.
- `agent::build_document` est factorisé (Epic et les modèles suivent les mêmes règles). `PageInput.template` existe : Epic peut partir d'un modèle.
- Le kit contient 7 modèles (`accueil`, `services`, `a-propos`, `contact`, `tarifs`, `campagne`, `article-blog`), installés par `kits::install` (`KitInstallResult.templates`). Le test unitaire `starter_templates_build_and_validate` passe.
- `exchange::export_zip_with(…, include_assets, include_contents)` permet d'exporter la structure seule. `rewrite_ids` est rendu `pub(crate)` pour réécrire les références des modèles après une duplication.
- Contrats : `TemplateDto`, `CreateTemplateRequest`, `TemplateSource`, `DuplicateSpaceRequest`, `DuplicateSpaceResult`, `SpaceDto.is_template` et `CreateContentRequest.template`.

- **Nouvel espace → Modèles EpicCMS** : site vitrine, offre commerciale ou blog. `crates/application/src/projects.rs` expose `catalog` et `start`. Tests : `crates/api/tests/starters.rs`. Les brouillons sont créés dans la langue par défaut.
- Aperçu des pages dans « Nouvel espace », « Nouveau contenu » et « Composants → Modèles de pages » : `crates/admin/template-preview.js` utilise `examples/demo-site/render-core.js`, `styles.css` et `blocks.css`. Le rendu est indicatif, même sans URL d’aperçu.
- Duplication d’un espace existant : `crates/application/src/projects.rs` et `exchange::import_archive` (mode `fresh`).
- Epic : `list_templates` et `propose_page` dans `crates/mcp/src/assistant.rs`.
- Admin : `crates/admin/src/templates.rs` et `crates/admin/src/projects.rs`.

### Acquis précédents

**Priorité décidée : IA en premier.** Voir la [roadmap](ROADMAP.md#p0--ia-dans-léditeur) et l’[ADR-003](docs/adr/ADR-003-editor-assistant.md).

1. **F1 — assistant de bloc (✅)** et **F0 — Epic, assistant conversationnel (✅)** : [documentation](docs/api/assistant.md), [ADR-003](docs/adr/ADR-003-editor-assistant.md), [ADR-004](docs/adr/ADR-004-epic-chat-cli.md).
   - Epic : bouton « Demander à Epic » dans toute l’admin (`crates/admin/src/epic.rs`, mascotte en blocs). Le modèle lit via `/assistant-mcp` (`crates/mcp/src/assistant.rs`) et ne fait que mettre en attente un plan (`crates/application/src/agent.rs`) ; la personne applique ou refuse. Fournisseurs dans `crates/application/src/agent_local.rs` : `simulated`, `claude-code` (`claude -p`, sans outil, MCP strict), `opencode` (expérimental).
   - Vérifié : tests d’intégration `crates/api/tests/agent.rs` (vrai client MCP, jeton révoqué après la requête, isolation, droits, conflit, composants, audit) et `assistant.rs`.
   - Recette : `assistant.spec.ts` et `epic.spec.ts` verts en `EPICCMS_ASSISTANT=simulated`.
   - **Reste** : (b) Claude Code : essai réel réussi (page, FAQ, version anglaise) avec `EPICCMS_ASSISTANT=claude-code` et `EPICCMS_ASSISTANT_COMMAND=C:\Users\33650\.local\bin\claude.exe` ; le serveur de démo tourne dans ce mode ; (c) opencode : lancement et connexion MCP vérifiés sur ce poste, mais aucun modèle n'a répondu (Ollama arrêté, quota ChatGPT atteint, clé Qwen absente de l'environnement ; voir « En cas de 503 » dans la doc). Refaire l'essai avec `EPICCMS_ASSISTANT=opencode`, `EPICCMS_ASSISTANT_COMMAND=<chemin de opencode.exe>` et un modèle disponible ; (d) lire les conditions d’utilisation de l’abonnement avant un usage client.
2. **Avant un usage client** : accord par espace sur les données envoyées au modèle, quotas, et déploiement du CLI dans le conteneur (ADR-004, points à surveiller).
3. Limites connues de F1 : richtext exclu ; une seule consigne à la fois, sans historique de conversation.
3b. **C3a — bibliothèque de composants (✅)** : [documentation](docs/api/library.md), [ADR-005](docs/adr/ADR-005-component-library.md). Kit `crates/application/kits/starter.json` (55 composants, 8 dossiers, 7 modèles), installation `crates/application/src/kits.rs`, migration 0006 (dossier, icône, mots-clés), sélecteur de blocs `crates/admin/src/editor/tree.rs`, dossiers `crates/admin/src/library.rs`, moteur de rendu commun `examples/demo-site/render-core.js` et `blocks.css`. Tests : `crates/api/tests/kits.rs`, `tests/e2e/library.spec.ts`.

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
