# ADR-002 — Décisions d'implémentation et écarts vis-à-vis de l'ADR-001

- Statut : accepté (décisions mineures prises de manière autonome, révisables)
- Date : 2026-12-19
- Contexte : initialisation du MVP (phases 0 à 3 de l'ADR-001)

Ce document consigne les choix concrets et les écarts. Aucun écart ne modifie le périmètre
fonctionnel ; ceux qui touchent l'architecture sont marqués **[écart]**.

## 1. Environnement vérifié (2026-12-19)

| Outil | Version |
|---|---|
| rustc / cargo | 1.99.1 (stable, MSVC sous Windows ; images Linux en conteneur) |
| Node.js / npm | 24.18 / 11.16 (build admin, bridge, démos, Playwright) |
| Docker | 29.6 (Docker Desktop) |
| PostgreSQL | image `postgres:17-alpine` |
| Stockage objet | image `rustfs/rustfs` (compatible S3) |
| Redis | image `redis:7-alpine` (optionnel) |

## 2. Écarts

### 2.1 RustFS à la place de MinIO en local **[écart]**
Les images officielles MinIO ne sont plus téléchargeables publiquement (`minio/minio` :
« repository does not exist », `quay.io/minio/minio` : 401). L'ADR-001 exige un stockage
*S3-compatible* : nous utilisons **RustFS** (S3-compatible, écrit en Rust) dans
`infra/compose*.yaml`. Le code ne dépend que du protocole S3 (`object_store`), donc MinIO,
Garage, SeaweedFS, AWS S3 ou Scaleway restent utilisables par configuration.

### 2.2 Dépôt des médias via l'API plutôt qu'URL S3 présignée **[écart mineur]**
`POST /assets/uploads` prépare un asset en quarantaine et renvoie un ticket de dépôt à usage
unique ; le binaire est envoyé par `PUT /api/v1/spaces/{space}/assets/{id}/content`
(taille bornée, flux vers S3), puis `POST /assets/{id}/complete` vérifie le type MIME réel
(signatures binaires), la taille, les dimensions et le hash SHA-256. Raison : éviter de
dépendre de la configuration CORS du stockage et garantir la vérification avant
finalisation. Les URL présignées restent une évolution (le trait de stockage le permet).

### 2.3 Application dépendant directement de la persistance
Les services d'application utilisent concrètement `persistence` (PostgreSQL est la seule
implémentation et les transactions traversent plusieurs agrégats). Le domaine reste pur.
Un trait n'existe que pour le stockage objet (S3 / système de fichiers) et le cache
(Redis / aucun), qui ont chacun deux implémentations réelles.

### 2.4 OpenAPI écrite à la main, testée
La spécification `docs/api/openapi.yaml` (OpenAPI 3.1) est rédigée à la main et servie à
`/api/v1/openapi.yaml`. Un test vérifie que chaque route du routeur y figure. Raison :
éviter d'annoter chaque handler avec une macro dont l'API évolue rapidement, tout en
garantissant la synchronisation.

### 2.5 Richtext : AST JSON + saisie structurée
Le richtext est stocké sous forme d'AST (`docs/api/richtext.md`) : `doc` → blocs
`paragraph | heading(level 2-4) | bullet_list | ordered_list | quote` → inlines
`text` (marques `bold`, `italic`, `code`) et `link` (http(s), mailto, ou référence de
contenu). L’administration utilise ProseMirror pour éditer visuellement cet AST.
Le composant navigateur convertit les paragraphes des éléments de liste et les marques
de lien vers les nœuds du domaine. Le serveur revalide chaque document. Le contenu
reste en JSON ; aucun HTML brut n’est injecté. Le bridge et les sites restent indépendants.

### 2.6 Jetons
Format `ecms_<kind>_<43 caractères base64url>` (256 bits). Stockage : SHA-256 (l'entropie
rend Argon2 inutile pour des jetons machine). Types : `delivery` (lecture publiée d'un
espace), `management` (scopes), `mcp` (scopes, interdit sur l'API REST et inversement),
`preview` (session courte, 15 min, liée à un espace et un contenu). Les scopes d'un jeton
doivent être inclus dans ceux de son créateur au moment de la création.

### 2.7 RBAC
| Rôle | Scopes |
|---|---|
| owner | tous |
| admin | tous sauf transfert de propriété |
| developer | lecture, `schemas:write`, `content:write`, `assets:write`, `settings:write`, `export:read`, `preview:read` |
| publisher | lecture, `content:write`, `content:publish`, `assets:write`, `preview:read` |
| editor | lecture, `content:write`, `assets:write`, `preview:read` |
| viewer | lecture (`spaces:read`, `schemas:read`, `content:read`, `assets:read`) |

Un éditeur ne publie pas. Un administrateur d'instance (`users.is_instance_admin`) peut
créer organisations et espaces ; il devient propriétaire des espaces qu'il crée.

### 2.8 Publication par agent
Politique d'espace `agent_publish_policy` : `forbidden` (défaut), `approval_required`,
`allowed`. `publish_content` (MCP) exige le scope `content:publish` **et** une politique
autre que `forbidden` ; avec `approval_required`, une approbation humaine liée à la
révision exacte et à son hash SHA-256, non expirée, est requise. Les outils destructifs
(`remove_block`) sont désactivés pour les jetons MCP sans scope explicite
`content:destructive`.

### 2.9 Preview
- Le jeton de preview n'apparaît jamais dans une URL : l'iframe est chargée avec
  `?epic_preview=<session_id>` (identifiant non secret) ; le jeton est transmis par
  `postMessage` (message `editor_init`) à l'origine configurée de l'espace uniquement.
- La Preview API applique un CORS dynamique : seules les origines preview de l'espace sont
  autorisées. `Cache-Control: no-store`.
- Second client : `examples/demo-ssr` (Node.js natif, rendu serveur) démontre le fallback
  « rechargement contrôlé » : sur `content_updated`, il re-rend la page via un `POST`
  authentifié par le jeton (en-tête) vers son propre serveur, sans cookie tiers.

### 2.10 Cache de distribution
Cache Redis optionnel. Clé : `epiccms:d:{space}:{generation}:{route}:{locale}:{projection}`.
La génération d'espace est incrémentée par le worker à chaque publication / dépublication
/ changement de schéma (événement outbox) et directement dans la transaction en base
(`spaces.delivery_generation`), ce qui garantit l'absence de contenu périmé même si Redis
est indisponible (fallback base). ETag fort = hash des données renvoyées ; `304` géré.

### 2.11 Authentification MCP
Streamable HTTP en mode sans session (`legacy_session_mode = false`, réponses JSON),
jeton `ecms_mcp_*` en `Authorization: Bearer` ou [OAuth 2.1](../runbooks/federation.md).
EpicCMS agit comme serveur de ressources. Le serveur d’autorisation externe gère
les clients, le consentement, PKCE et les jetons. L’introspection par requête et
l’autorisation locale révocable limitent les droits à leur intersection.

### 2.12 Hors MVP (phase 4, conformément à l'ADR-001)
La [publication programmée](../api/publication.md) est implémentée avec une tâche
PostgreSQL par traduction. Le worker verrouille la traduction et la tâche avec
`FOR UPDATE SKIP LOCKED` et partage la transaction métier de publication immédiate.
La suppression de la tâche, les pointeurs de publication, l’audit et l’outbox sont
validés ensemble. Le worker réévalue les droits du compte humain à l’échéance.

Les [variantes WebP et AVIF](../api/images.md) sont calculées dans une boucle du
worker indépendante des publications et des webhooks. Une réservation SQL de dix
minutes identifiée par UUID évite de garder une transaction ouverte pendant
l’encodage. Seul le détenteur de la réservation peut valider les métadonnées.
Les fichiers sont nommés par empreinte et restent soumis aux droits de l’original.

L’[import Storyblok local](../api/storyblok.md) partage la lecture ZIP bornée et la
réécriture des références avec l’import natif. La conversion du contenu et des
schémas est pure. L’application simule les écritures et recalcule le rapport lors de
la confirmation. Les contenus existants identifiés par `storyblok:<uuid>` sont ignorés.
Les nouvelles pages sont créées avant la résolution des liens, pour traiter les
références circulaires. Aucun accès réseau à la source ni publication implicite.

La V2 propose aussi une lecture explicite via la Management API Storyblok. Le jeton
personnel est transmis dans le corps de la requête à EpicCMS puis dans l’en-tête
Authorization des seules requêtes de gestion. Les hôtes régionaux et CDN sont
prédéfinis, les redirections interdites et le volume cumulé borné. À la confirmation,
les données sont relues et leur empreinte vérifiée, médias compris.

La V3 conserve la révision de référence par traduction dans `content_locales`
(migration 0004). Le service d’écriture la fixe sous verrou dans la transaction
de sauvegarde. Un message de révision ne prouve jamais l’origine d’une modification.
La synchronisation reste manuelle et facultative. L’adaptateur JS est un exemple
à copier dans le site ; le Preview Bridge reste le seul SDK de référence.

Les [circuits de validation](../api/workflow.md) sont linéaires et facultatifs.
Leur version est contrôlée à chaque transition, avec la révision de la traduction.
La publication immédiate et le worker vérifient la même condition sous verrou.

La [discussion](../api/workflow.md) conserve les événements par traduction et révision.
OIDC associe explicitement un sujet de l’émetteur de confiance à un compte existant.
La [RLS](../runbooks/federation.md) utilise un rôle HTTP distinct, avec sélection de
l’espace à chaque acquisition de connexion SQLx. Le worker reste transversal.

## 3. Dépendances et justification

| Crate / paquet | Usage |
|---|---|
| axum, tokio, tower, tower-http | Serveur HTTP, middlewares (trace, request-id, limites, compression) |
| tokio (persistance) | Contexte d’espace local à la tâche, isolé entre requêtes concurrentes. |
| jsonwebtoken, reqwest (`form`) | Vérification RS256 des ID tokens avec AWS-LC, échange de code et introspection en formulaire HTTPS. `aws-lc-rs` est aussi utilisé en test pour générer une clé éphémère. |
| serde, serde_json | Sérialisation DTO / JSONB |
| sqlx (postgres, uuid, time, json, migrate) | Accès PostgreSQL, migrations versionnées |
| uuid (v7), time | Identifiants et instants UTC. `time` remplace les usages directs de `chrono` (RUSTSEC-2026-0543), prend en charge `timestamptz`, les dates civiles, la sérialisation explicite RFC 3339 et l’horloge WASM via `wasm-bindgen`. |
| thiserror, anyhow (binaires uniquement) | Erreurs |
| argon2, rand, sha2, hmac, base64, subtle | Mots de passe, jetons, signatures webhook, comparaison constante |
| object_store (aws) | Stockage S3-compatible et système de fichiers |
| infer, imagesize | Détection MIME par signature, dimensions d'image sans décodage complet |
| image (jpeg, png, webp, avif) | Décodage avec limites, orientation, redimensionnement, WebP sans perte et AVIF via ravif en Rust. Pas de binaire externe. Exceptions de licence limitées à rav1e, av1-grain, v_frame (BSD-2-Clause) et libfuzzer-sys (NCSA) dans le graphe verrouillé. |
| redis (tokio) | Cache optionnel |
| reqwest (rustls) | Webhooks sortants (worker), lecture HTTPS de la Management API et des médias Storyblok (application), tests |
| rmcp | SDK MCP officiel (serveur Streamable HTTP ; client pour les tests E2E) |
| schemars | Schémas JSON des paramètres d'outils MCP |
| zip | Export/import ZIP et construction en mémoire des archives Storyblok de test dans `crates/api` |
| tracing, tracing-subscriber | Logs structurés JSON |
| metrics, metrics-exporter-prometheus | Métriques Prometheus |
| governor | Limitation de débit par jeton / IP |
| clap | CLI du binaire (`serve`, `migrate`, `create-admin`, `seed-demo`, `worker`) |
| leptos, leptos_router, gloo-net, web-sys, wasm-bindgen | Administration WASM |
| typescript (dev) | Compilation du preview bridge |
| @playwright/test (dev) | Recette navigateur |
| yaml | Lire le contrat OpenAPI servi : explorateur d’API de l’administration (assemblé par esbuild) et recette |
| ajv, ajv-formats (dev) | Vérifier les corps JSON, UUID et dates des échanges HTTP pendant la recette |
| prosemirror-model, prosemirror-state, prosemirror-view | Schéma restreint, transactions et édition visuelle dans l’administration uniquement |
| prosemirror-commands, prosemirror-keymap, prosemirror-history, prosemirror-schema-list | Mise en forme, raccourcis, annulation et listes |
| esbuild (dev) | Assemblage local des scripts de l’administration avant Trunk, sans CDN |
| next, react, react-dom (`examples/next`) | Exemple d’intégration Next.js, hors produit |
| nuxt, vue (`examples/nuxt`) | Exemple d’intégration Nuxt, hors produit |
| astro, @astrojs/node (`examples/astro`) | Exemple d’intégration Astro en rendu serveur, hors produit. 5 alertes `npm audit` modérées (chaîne `svgo` → `css-select` utilisée au build), sans correctif compatible au 2026-12-19 |
| symfony/framework-bundle, twig-bundle, http-client (`examples/symfony`) | Exemple d’intégration Symfony/Twig (PHP 8.4), hors produit |
| typescript, @types/*, vue-tsc, @astrojs/check (dev, exemples) | Vérification des types générés dans les exemples |

Les exemples ont chacun leur fichier de verrouillage (`package-lock.json`, `composer.lock`) et
ne font pas partie du workspace npm racine : ils n’alourdissent ni le build ni la CI du CMS.

Les versions exactes sont verrouillées dans `Cargo.lock` et `package-lock.json`.
