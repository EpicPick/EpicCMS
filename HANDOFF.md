# Passation — état au 2026-12-20

## Ce qui marche (vérifié)
- **F3 terminé : sites vitrines originaux et animés.** Epic choisit une direction artistique par site
  (global `site_theme` à `/globals/theme` : ambiance, 4 couleurs, typographies, formes, hero, effet,
  texture, cartes, animations, titres) et compose les pages avec 10 types de sections, dont le nouveau
  bloc `marquee`. Rendu partagé : `examples/demo-site/theme.js` (valide puis produit variables et
  classes) et `theme.css` (règles et animations CSS pur, `prefers-reduced-motion` respecté). Aperçu et
  export HTML de l'admin : `crates/admin/template-preview.js`. Compilateur : `crates/application/src/agent/site.rs`
  (dont `simulate_kit` pour les espaces au kit ancien). Un site branché garde son design : thème proposé
  seulement s'il déclare `site_theme` dans `siteBlocks` (`theme_applies`). `atelier` (URL d'aperçu, sans
  déclaration enregistrée) n'en reçoit donc pas. Décision : [ADR-008](docs/adr/ADR-008-site-art-direction.md).
- Essai réel Claude Code (20 décembre) : trois briefs (club de jazz, paysagistes, boulangerie), sites
  générés en moins d'une minute chacun, thèmes distincts, aucun chiffre ni témoignage inventé.
  Rendus locaux dans `var/epic-sites/` (git-ignoré).
- Démo : migration 0007 appliquée, sept modèles installés dans `atelier`, serveur relancé en `EPICCMS_ASSISTANT=claude-code`, `/health/ready` vérifié. Le parcours Epic avec modèle a été testé via le client MCP scénarisé.
- Image Docker construite, test [Compose local](docs/runbooks/deployment.md) réussi via Caddy en HTTPS. Projet de test démonté après vérification.
- F2, F4, F5, F6, F7 et F8 terminés (voir la [roadmap](ROADMAP.md)).
- [4.4 — Circuits de validation](docs/api/workflow.md) terminée.
- [Import Storyblok V3](docs/api/storyblok.md) : tester avec `tests/fixtures/storyblok.json` ; à valider sur un espace réel.
- [Images WebP et AVIF](docs/api/images.md), [publication programmée](docs/api/publication.md) : migrations 0002–0003 et worker requis.
- Benchmark Delivery : 149 465 requêtes sans erreur. Détail : [rapport de recette](docs/recette/RAPPORT.md).
- Démarrage : voir README « Démarrage rapide ». Identifiants de démo : `var/demo-credentials.json` (git-ignoré, générés par `seed-demo`).
  Le binaire ne lit pas `.env` : `set -a; . ./.env; set +a` avant `epiccms serve`.

- **Relecture visuelle (ADR-009).** `EPICCMS_REVIEW_BROWSER` (Chrome, Edge, Chromium) active
  `review_proposal` et `review_page` : `crates/application/src/agent/review.rs` (tickets, lancement,
  recadrage, refus des pages blanches), page `/assistant-review` (`crates/api/src/lib.rs`) et script
  `crates/admin/review.js` (copié tel quel dans `dist/`). Vérifié le 20 décembre avec Claude Code et
  Chrome : Epic a corrigé un hero vide sur une proposition et relu l'accueil réel d'`atelier` sur
  ordinateur et mobile. Le site de démo doit tourner (`node examples/demo-site/server.mjs`).

- **Epic en direct.** Flux SSE `GET …/assistant/streams/{id}` (`crates/application/src/agent/live.rs`,
  route dans `crates/management/src/lib.rs`) ; le panneau (`crates/admin/src/epic.rs`) affiche
  journal (étapes avec début et fin, car le modèle appelle ses outils en parallèle), site proposé et
  captures en direct, visionneuse plein écran, mode agrandi mémorisé et séparation déplaçable.
  Vérifié avec Claude Code (`var/live-check.cjs`, captures dans `var/live/`).
- **Pages, images, retouches.** Une page proposée, modifiée ou traduite a son aperçu (`plan.preview`,
  onglet « Aperçu », `review_proposal` avec `/chemin` ou `/chemin?langue`). `propose_site` accepte les
  images de la médiathèque (hero, cartes, texte avec image, galerie ; URL signées une heure dans
  `SitePreview.assets`) ; le kit est complété dès qu'un bloc manque (`Site::blocks`). `revise_site`
  applique une retouche partielle à la proposition en attente.
- **README illustré** : visite guidée de 35 captures dans `docs/recette/captures` (20 à 30 ajoutées le
  20 décembre ; sites rendus par `var/readme-shots.cjs`).

## Reprendre ici

**Priorité : l’usage d’Epic en agence.** Voir [P0 dans la roadmap](ROADMAP.md#p0--ia-dans-léditeur).
Les modèles, la duplication et les outils frontend existent déjà. Après IA1, le scénario
IA2 proposé les réunit : partir du brief d’un autre client, adapter les pages, contrôler
le rendu et mesurer les retouches nécessaires. Utiliser des données fictives et un espace
isolé. Résultat de la CI à vérifier avec `gh run list`.

**1. IA1 — fait et vérifié le 20 décembre** (commits `2e0d8b4` et suivant). Migration
`0009_assistant_consent.sql` ; `assistant::require_consent`, `check_quota`, `set_consent` ; routes
`PUT`/`DELETE …/assistant/consent` (OpenAPI à jour) ; carte d'accord et bouton « Désactiver Epic
pour cet espace » dans le panneau ; `seed-demo` active les espaces de démo ; quota
`EPICCMS_ASSISTANT_DAILY_LIMIT` (200/24 h, 429). Tests : `content_goes_to_the_model_only_with_consent`,
`assistant_requests_have_a_daily_quota`, `epic.spec.ts` (accord, retrait, éditrice sans droit),
`assistant`, `seo` et `translate.spec.ts`. Dockerfile corrigé et `--build-arg REVIEW_BROWSER=true`
(Chromium 156 vérifié dans l'image). Documenté dans `assistant.md`, le guide de déploiement et l'ADR-004.
Base de démo existante : `epiccms migrate`, puis activer `atelier` (panneau ou API).

**Suite : IA2, en cours.** Script de recette `tests/recette/ia2.mjs` (scénario A sur modèle
« Site vitrine », B sur espace dupliqué ; grille objective, mesures via le flux SSE). Premier essai
le 20 décembre : A a produit un plan de 4 `update_content` (Epic a adapté les pages du modèle par
`propose_changes`, pas `propose_site`) ; B a échoué sur « Quota Claude Code atteint ». Aucune mesure
publiée. À faire : adapter la grille au cas `plan.preview` (pages modifiées) en plus de `plan.site`,
relancer après réinitialisation du quota, puis rédiger `docs/recette/IA2.md` avec les seules
valeurs mesurées et passer IA2 à ✅ si la grille est satisfaite.

**2. Dette** : remplacement de `chrono` (RUSTSEC-2026-0543, voir le runbook de développement) et
mesures de sauvegarde sous charge.

**3. Ensuite** : faire lire `/globals/theme` aux exemples Next.js, Nuxt, Astro et Symfony (non
prioritaire selon la personne).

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
