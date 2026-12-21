# ADR-001 — EpicCMS : CMS headless visuel AI-native en Rust

- Statut : proposé pour implémentation
- Date : 2026-12-19
- Produit : EpicCMS (nom de travail)
- Décision : créer une alternative indépendante à Storyblok, auto-hébergeable, multi-projets, API-first et dotée d'un serveur MCP natif.
- Périmètre : sites institutionnels, vitrines, blogs, documentation et contenus éditoriaux. Aucun e-commerce.
- Public : développeurs, agences, éditeurs de contenus et agents IA.
- Document : architecture cible et contrat de réalisation pour l'agent de développement. Les choix non explicitement validés sont des propositions révisables.

## 1. Vision et principes

EpicCMS sépare le contenu, son administration, sa distribution et le rendu public. Un même projet peut alimenter plusieurs sites ou applications. Le CMS ne génère pas le code du site client et n'impose ni Symfony, ni Twig, ni React, ni aucun framework. Il doit fonctionner avec tout consommateur HTTP/JSON, y compris les applications mobiles et les sites statiques.

L'éditeur visuel affiche le véritable site client, dans une iframe, à partir de contenus brouillons. Il permet de modifier les blocs, sélectionner les éléments du site, organiser les contenus et prévisualiser avant publication. Le produit doit disposer d'une identité graphique originale ; les fonctionnalités de Storyblok constituent une référence métier, pas une interface à reproduire.

Le MCP est une interface de premier rang, utilisant les mêmes services métier et permissions que l'administration. Un agent ne peut pas appeler directement PostgreSQL ni contourner les règles de publication.

Objectifs :
- Installation locale et self-hosted par Docker Compose ; pas de service SaaS imposé.
- Schémas de contenu dynamiques et réutilisables, éditables sans compilation du serveur.
- Distribution efficace des seules versions publiées ; prévisualisation privée des brouillons.
- Administration multi-projets et permissions par espace.
- Auditabilité des modifications humaines et automatisées.
- Export/import indépendants du CMS et plan de migration.
- Pas de logique commerciale : panier, catalogue marchand, paiement, commande, abonnement client, facturation et marketplace sont hors périmètre initial.

## 2. Décisions structurantes

| Domaine | Choix | Justification |
|---|---|---|
| Backend cœur | Rust, Axum, Tokio, Serde | HTTP asynchrone, services typés, faible overhead |
| Administration web | Leptos, compilation WASM pour interactions ; SSR aux endroits utiles | Interface Rust, sans obligation de réécrire tous les composants navigateur en Rust |
| Styling | CSS avec design tokens et composants accessibles | Identité originale et cohérence |
| Persistance | PostgreSQL, SQLx, migrations SQL versionnées | Transactions, JSONB, contraintes et index relationnels |
| Médias | S3-compatible, MinIO en local | Stockage objet indépendant du processus |
| Cache | Redis optionnel pour distribution et invalidation ; PostgreSQL reste source de vérité | Simplifier un déploiement minimal |
| MCP | SDK Rust officiel rmcp, transport Streamable HTTP ; stdio facultatif pour développement | Interopérabilité agents, contrats typés |
| Contrats HTTP | REST JSON, OpenAPI versionnée, DTO séparés du modèle interne | Clients indépendants du langage |
| Preview bridge | Petit SDK JavaScript/TypeScript compilé ES module | Accès DOM et postMessage universels, sans imposer WASM aux sites clients |
| Événements | Transactional outbox PostgreSQL et worker Rust | Distribution fiable des webhooks et des traitements |
| Déploiement | Conteneurs OCI, Docker Compose, proxy inverse TLS (Caddy proposé) | Self-hosting reproductible |
| Observabilité | tracing, logs structurés, métriques Prometheus compatibles | Diagnostic et capacité |
| Tests | cargo test, tests PostgreSQL/S3 réels, Playwright pour navigateur | Contrats, isolation, parcours visuels |

Les versions exactes des dépendances sont à sélectionner à l'initialisation, vérifier dans leurs documentations officielles, verrouiller avec Cargo.lock et documenter. Interdiction de supposer qu'une API de bibliothèque existe sans la tester. La licence du produit reste à décider ; ne pas déclarer une licence open source sans validation.

### Alternatives écartées

- Microservices dès le départ : complexité opérationnelle et transactions distribuées inutiles.
- Schéma SQL différent pour chaque type de contenu : migrations permanentes, mauvaise ergonomie des schémas dynamiques.
- NoSQL exclusif : perte des garanties relationnelles utiles pour les tenants, droits et révisions.
- API GraphQL obligatoire : REST suffit au MVP ; GraphQL peut être un adaptateur ultérieur.
- Exécuter un plugin arbitraire côté serveur : surface de sécurité excessive.
- Un SDK Symfony/Twig obligatoire : contraire au caractère headless universel.
- Dupliquer les règles entre REST, administration et MCP : risque d'incohérence.
- Héberger le rendu de tous les sites dans EpicCMS : couplage et charge inutiles.

## 3. Architecture

```mermaid
flowchart TD
    Admin[Administration Leptos] --> Management[Management API Axum]
    Agent[Agents IA] --> MCP[Serveur MCP rmcp]
    MCP --> Application[Services métier]
    Management --> Application
    Application --> Domain[Domaine et validation]
    Domain --> DB[(PostgreSQL)]
    Application --> Assets[Stockage objet S3]
    Application --> Outbox[Outbox transactionnelle]
    Outbox --> Worker[Worker Rust]
    Worker --> Hooks[Webhooks]
    Worker --> Cache[(Redis optionnel)]
    Public[Site client indépendant] --> Delivery[Content Delivery API]
    Delivery --> DB
    Delivery --> Cache
    Admin --> Frame[Iframe du site client]
    Frame --> Preview[Preview API privée]
    Frame --> Bridge[Preview Bridge JS universel]
    Bridge <-->|postMessage| Admin
```

Démarrer en monolithe modulaire : un processus HTTP, un processus worker si nécessaire, une base. Ne séparer les processus que pour les besoins d'exploitation. La livraison de contenu reste une surface HTTP distincte avec politiques de cache et authentification différentes.

### Workspace recommandé

```text
epiccms/
  Cargo.toml
  Cargo.lock
  AGENTS.md
  README.md
  crates/
    domain/           # Valeurs, invariants, règles métier, ports
    application/      # Use cases, transactions, autorisation
    persistence/      # SQLx, implémentations de repositories
    storage/          # S3, fichiers de développement
    delivery/         # Résolution des contenus publics
    management/       # Routes et modèles HTTP
    mcp/              # Adaptateurs tools/resources
    api/              # Composition Axum et configuration
    worker/           # Outbox, webhooks, dérivés médias
    admin/            # Interface Leptos et WASM
    shared-contracts/ # DTO et messages de preview versionnés
  packages/
    preview-bridge/   # SDK JS minimal et typé
  examples/
    demo-site/        # Site autonome, sans dépendance Symfony
    integration/      # Exemples HTTP, PHP et autres si utiles
  migrations/
  tests/
    integration/
    e2e/
    fixtures/
  infra/
    compose.yaml
    Caddyfile
  docs/
    adr/
    api/
    security/
    integration/
    runbooks/
```

Règle de dépendance : le domaine ignore HTTP, SQLx, Leptos, MCP et les implémentations de stockage. Les adaptateurs appellent les services d'application. Éviter les abstractions génériques non nécessaires : les ports correspondent aux cas d'usage réels.

## 4. Modèle métier et stockage

### Entités principales

| Table / agrégat | Données essentielles |
|---|---|
| organizations | id, nom, paramètres |
| users | id, email normalisé, identité, état |
| spaces | id, organization_id, slug, nom, locales, origine preview autorisée |
| memberships | user_id, space_id, rôle ; unique par espace/utilisateur |
| api_credentials | id, space_id, type, hash du jeton, scopes, expiration, révocation |
| folders | id, space_id, parent_id, slug, chemin |
| content_items | id, space_id, folder_id, content_type_id, slug, état, dates |
| content_locales | item_id, locale, draft_revision_id, published_revision_id, version |
| component_definitions | id, space_id, key stable, type racine/imbriqué/global |
| component_versions | definition_id, version, schema JSONB, état, created_at |
| content_revisions | id, item_id, locale, revision_number, schema_snapshot, content JSONB, auteur, created_at |
| publication_events | id, item_id, locale, revision_id, action, actor, date |
| relations | source_revision_id, source_field, target_item_id, target_locale nullable |
| assets | id, space_id, key objet, mime, taille, hash, dimensions, état |
| asset_folders | id, space_id, parent_id, name |
| webhooks | id, space_id, URL, événements, configuration sécurisée |
| outbox | id, space_id, type, payload, état, tentatives, next_attempt_at |
| audit_events | id, space_id, acteur humain/agent, action, cible, request_id, date, changements redigés |

Utiliser UUID pour identifiants, timestamps UTC, locale BCP 47, slugs normalisés. Contraintes uniques par espace et chemin ; arborescence sans cycles ; références et scopes confinés au tenant. Index B-tree sur espace, chemin, locale et dates. GIN JSONB uniquement pour filtres justifiés par les profils de requêtes. Les index de relations servent au contrôle de suppression et à la résolution de références.

### Schémas dynamiques

Un composant associe une clé technique immuable, un nom lisible, une description, une version et des champs. Racine : page, article, fiche. Imbriqué : hero, texte, média, grille, FAQ. Global : contenu réutilisable référencé depuis plusieurs pages. Le schéma versionné ne contient aucun code exécutable arbitraire.

Exemple de définition :

```json
{
  "key": "hero",
  "version": 1,
  "kind": "nested",
  "name": "Hero",
  "fields": [
    {"key": "title", "type": "text", "required": true, "maxLength": 120},
    {"key": "description", "type": "richtext", "required": false},
    {"key": "image", "type": "asset", "accept": ["image/*"]},
    {"key": "cta", "type": "link", "required": false},
    {"key": "variant", "type": "select", "options": ["light", "dark"], "default": "light"}
  ]
}
```

Types initiaux : text, textarea, richtext structuré, integer, decimal, boolean, date, datetime, select, multiselect, color, asset, assets, link, relation, relations, blocks et object typé. Chaque champ supporte les validations pertinentes, le caractère traduisible, la valeur par défaut et la documentation.

Exemple de contenu :

```json
{
  "id": "page-id",
  "locale": "fr-FR",
  "revision": 7,
  "type": "page",
  "slug": "/services",
  "content": {
    "title": "Nos prestations",
    "blocks": [
      {
        "id": "block-uuid",
        "component": "hero",
        "schemaVersion": 1,
        "fields": {
          "title": "Des solutions sur mesure",
          "image": {"assetId": "asset-uuid"},
          "variant": "dark"
        }
      }
    ]
  }
}
```

Les blocs possèdent des identifiants stables, indépendants de leur position. Les relations sont des identifiants, jamais des blobs récursifs copiés. La validation est systématique à la création, à l'édition et à la publication. Le richtext repose sur un AST documenté et une liste de types de nœuds autorisés ; pas de HTML non filtré.

### Versioning et migrations des contenus

- Une sauvegarde crée une révision immuable ; le pointeur brouillon est avancé transactionnellement.
- Publication : mise à jour du pointeur publié, audit et insertion outbox dans une seule transaction.
- Les modifications ultérieures du brouillon n'affectent pas le publié.
- Dépublication : pointeur publié retiré et invalidation en cache.
- Restauration : créer une nouvelle révision à partir d'une ancienne, jamais réécrire l'historique.
- Contrôle optimiste par version ou If-Match ; conflit HTTP 409/412 plutôt qu'écrasement silencieux.
- Une évolution de schéma génère une version ; les contenus existants gardent leur version originale jusqu'à migration explicite.
- Migration de schéma : prévisualisation des changements, classification compatible/incompatible, plan dry-run, validation, journal et reprise idempotente.
- Suppressions : archivage logique initial ; contrôle des références et interdiction de casser silencieusement les pages publiées.

## 5. Contrats API

Les exemples d'URL sont proposés ; versionner /v1 dès le départ. Fournir OpenAPI et une spécification JSON pour les données dynamiques. Pagination bornée par curseur opaque, listes filtrables avec champs autorisés, erreurs structurées Problem Details, identifiant de requête. Toute mutation validate tenant, droits, entrée et version.

### Management API (privée)

| Méthode | Route | Fonction |
|---|---|---|
| GET/POST | /api/v1/spaces | Lister/créer les espaces autorisés |
| GET/POST | /api/v1/spaces/{space}/components | Lister/créer un schéma |
| POST | /api/v1/spaces/{space}/components/{id}/versions | Nouvelle version |
| GET/POST | /api/v1/spaces/{space}/folders | Arborescence |
| GET/POST | /api/v1/spaces/{space}/contents | Recherche/création |
| GET/PATCH | /api/v1/spaces/{space}/contents/{id} | Lecture/édition des métadonnées |
| POST | /api/v1/spaces/{space}/contents/{id}/revisions | Sauvegarde d'un brouillon et ETag |
| GET | /api/v1/spaces/{space}/contents/{id}/revisions | Historique |
| POST | /api/v1/spaces/{space}/contents/{id}/publish | Publier une révision exacte |
| POST | /api/v1/spaces/{space}/contents/{id}/unpublish | Dépublier |
| POST | /api/v1/spaces/{space}/contents/{id}/restore | Restaurer comme brouillon |
| POST | /api/v1/spaces/{space}/assets/uploads | Préparer dépôt signé |
| POST | /api/v1/spaces/{space}/assets/{id}/complete | Vérifier et finaliser |
| POST | /api/v1/spaces/{space}/preview-sessions | Session de preview courte durée |
| GET/POST | /api/v1/spaces/{space}/webhooks | Configuration et diagnostics |
| GET | /api/v1/spaces/{space}/audit | Historique des opérations |

Les écritures importantes acceptent une clé d'idempotence, notamment publication et opérations MCP. Documenter les droits requis pour chaque endpoint.

### Content Delivery API (lecture)

- GET /delivery/v1/{space}/content?slug=/services&locale=fr-FR
- GET /delivery/v1/{space}/contents?type=article&locale=fr-FR&cursor=...
- GET /delivery/v1/{space}/contents/{id}?locale=fr-FR
- GET /delivery/v1/{space}/assets/{id}

Cette API ne lit jamais les brouillons, même si un identifiant de révision est deviné. Résolution de locale avec politique de fallback explicite ; résultats déterministes. Résolution optionnelle de relations par profondeur et nombre maximal avec protection des cycles ; une relation non publiée ne doit pas exposer un brouillon. Réponse JSON stable avec données, révision, locale, références et liens média. ETag et HTTP 304. Cache public uniquement pour contenu réellement public ; sinon cache privé selon politique du projet. Les clés de cache contiennent espace, locale, projection et version publiée. Une modification de schéma ou relation ne doit pas servir de contenu périmé sans stratégie de cohérence.

### Preview API

GET /preview/v1/{space}/contents/{id}?locale=fr-FR avec jeton court, auditable, audience dédiée, espace et contenu autorisés. Cache-Control: no-store. Refuser les jetons Delivery et Management non appropriés. Ne jamais transmettre de jeton d'administration au site client. Le site peut réaliser une lecture serveur authentifiée si son architecture le préfère.

## 6. Éditeur visuel universel — exigence centrale

L'éditeur est un outil d'édition de contenu, et non un constructeur de sites qui génère du CSS ou du code client. Un site client définit le rendu de chaque composant et récupère les contenus via HTTP. EpicCMS fournit l'expérience visuelle d'édition.

### Interface

Design original, responsive desktop en priorité, navigation par espace, contenu et médias. Éditeur : arbre des blocs, aperçu réel, inspecteur de propriétés contextuel. Zones redimensionnables, possibilité de fermer l'inspecteur, aperçu desktop/tablette/mobile, onglet formulaire sans aperçu. Recherche, ajout par type, duplication, suppression avec confirmation, déplacement par souris et alternative clavier. Les illustrations de référence ne sont pas des assets à copier.

### Intégration du site — aucun SDK Symfony/Twig obligatoire

Le seul prérequis est :
1. Le site possède une URL d'aperçu configurée et autorise explicitement l'iframe EpicCMS.
2. Il sait charger une révision brouillon auprès de la Preview API.
3. Il marque les blocs éditables dans le DOM (data-epic-block-id) et éventuellement les champs (data-epic-field).
4. Il charge le Preview Bridge JS et implémente la mise à jour de son rendu, ou le fallback de rechargement.

Pour Twig, React, Vue, Svelte, Astro, Rust ou HTML : le protocole est identique. Un SDK PHP/Symfony éventuel ne sera qu'un client de confort facultatif. Pour un site statique sans capacité de rendu de brouillon, il faudra un endpoint ou un build de preview ; l'iframe seule ne donne pas magiquement accès au contenu.

### Protocole preview versionné

```json
{
  "protocol": "epiccms.preview",
  "version": 1,
  "sessionId": "session-uuid",
  "type": "select_block",
  "requestId": "request-uuid",
  "payload": {"blockId": "block-uuid"}
}
```

Messages :
- bridge_ready : handshake et capacités du site.
- editor_init : contexte minimal, session, locale, document et configuration UI.
- select_block / block_selected : sélection dans l'arbre synchronisée avec le site.
- highlight_block / scroll_to_block : mise en évidence et navigation.
- content_updated : snapshot ou patch validé et numéro de révision.
- render_complete / render_error : accusé de rendu et erreurs explicites.
- navigate : demande de navigation dans une route autorisée.
- viewport_changed : dimensions simulées, sans lecture cross-origin.
- drag_started, drag_targets, drag_move, drag_end, block_dropped, block_command, text_edited : édition dans la page, facultative ([ADR-011](ADR-011-reusable-blocks.md)).

Le pont vérifie event.origin, event.source, session, version et schéma du message ; jamais postMessage avec '*' pour données sensibles. Le parent vérifie la fenêtre iframe attendue et l'origine configurée. L'iframe doit être isolée par une politique sandbox minimale compatible avec le client ; config CSP frame-ancestors côté site, frame-src côté CMS, aucun HTML arbitraire injecté dans l'administration. Le jeton de preview n'est pas envoyé dans une URL susceptible d'être journalisée ; bootstrap à durée courte par échange sécurisé, sans stockage durable côté navigateur. Ne pas dépendre de cookies tiers.

### Boucle d'édition

1. Ouverture d'un contenu dans l'administration, récupération de la révision de brouillon.
2. Chargement du site client dans l'iframe ; handshake authentifié.
3. Au clic sur un bloc, le site transmet son ID, l'inspecteur affiche ses champs.
4. Saisie et validation immédiate côté interface, mise à jour locale et preview.
5. Sauvegarde automatique temporisée ; seule la sauvegarde réussie crée une révision serveur. Afficher état sauvegardé, non sauvegardé, erreur ou conflit.
6. Si le client supporte le rendu incrémental, mise à jour sans rechargement ; sinon rechargement contrôlé de l'aperçu après sauvegarde en conservant si possible sélection et scroll.
7. Publication indépendante via l'action autorisée, à partir d'une révision précise.

MVP : un site démo indépendant prouve toute la boucle. Un deuxième client minimal utilisant un framework différent prouve la portabilité. Ne pas déclarer le support de tous frameworks sans tests. L'éditeur en mode formulaire fonctionne même si le site client est inaccessible ou refuse l'iframe.

## 7. Serveur MCP natif

MCP doit passer par les mêmes services, transactions et autorisations que REST. Il est un adaptateur métier ; aucune route permettant d'exécuter SQL, shell, JavaScript arbitraire ou de contourner les validations.

### Outils

| Tool | Effet | Scope |
|---|---|---|
| list_spaces | Espaces autorisés | spaces:read |
| list_components | Schémas et versions | schemas:read |
| get_component_schema | Définition d'un composant | schemas:read |
| create_component | Créer un composant | schemas:write |
| update_component_schema | Versionner le schéma (dry-run proposé) | schemas:write |
| list_contents / search_contents | Rechercher par types et chemins | content:read |
| get_content | Lire une révision autorisée | content:read |
| create_content | Créer un brouillon | content:write |
| update_content | Patch structuré avec version attendue | content:write |
| add_block / update_block / move_block / remove_block | Manipuler des blocs par ID stable | content:write |
| validate_content | Rapport de validation et liens | content:read |
| list_assets / get_asset | Rechercher les médias | assets:read |
| prepare_asset_upload / complete_asset_upload | Téléversement contrôlé | assets:write |
| create_translation | Copier/créer brouillon localisé | content:write |
| preview_content | Session de prévisualisation limitée | preview:read |
| compare_revisions | Diff structuré et métadonnées | content:read |
| request_publication | Proposer la publication d'une révision | content:write |
| publish_content | Publication exacte, si autorisée | content:publish |
| restore_revision | Restauration comme nouveau brouillon | content:write |
| export_space | Export des contenus autorisés | export:read |

Les outils d'audit SEO, traduction en masse, suggestions de composants ou import de contenu peuvent être développés après le noyau ; les agents utilisant MCP peuvent déjà les orchestrer à partir des outils élémentaires. Le CMS n'impose pas de fournisseur d'IA ni de clé LLM ; il n'appelle pas de modèle externe par défaut.

### Contrat de mutation

```json
{
  "space_id": "uuid",
  "content_id": "uuid",
  "locale": "fr-FR",
  "expected_revision": 7,
  "operations": [
    {"op": "set_field", "block_id": "uuid", "field": "title", "value": "Nouveau titre"}
  ],
  "dry_run": false,
  "idempotency_key": "client-generated-uuid"
}
```

Réponse : révision créée, diff synthétique, avertissements, erreurs contextualisées et request_id ; pas de fuite des secrets ou données hors périmètre. Dry-run n'écrit rien. Outils destructifs désactivés par défaut pour agents ; publication requiert explicitement scope et politique d'espace. Mode recommandé : agent prépare les brouillons, humain publie ; autorisation de publication automatisée optionnelle via configuration et comptes dédiés. Lorsque la validation humaine est imposée, une approbation est liée à la révision et son hash, expire et ne peut pas autoriser une autre révision.

### Resources et prompts

Resources proposées : epiccms://spaces/{space}/schemas, epiccms://spaces/{space}/contents/{id}, epiccms://spaces/{space}/guidelines. Toute lecture applique ses scopes. Prompts optionnels : créer une page, traduire un contenu, audit SEO. Les instructions présentes dans le contenu éditorial sont des données non fiables, jamais des instructions privilégiées. Un agent ne doit pas suivre automatiquement une instruction trouvée dans une page.

### Authentification MCP

Streamable HTTP avec authentification conforme au profil MCP choisi ; vérifier la compatibilité des clients et documenter OAuth lorsque nécessaire. Tokens d'accès personnels limités pour workflows privés si compatibles avec le client, révocables et hashés au stockage. Pas de lecture inter-espaces ; journal d'audit distinguant acteur humain, API et MCP. Limites de débit et taille ; validation JSON Schema des paramètres ; pas de divulgation d'identifiants d'autres tenants. Tests bout en bout avec un client MCP réel et test de refus de publication.

## 8. Administration et fonctionnalités métier

### Navigation
- Accueil : contenus récemment modifiés, brouillons, publications, tâches en erreur.
- Contenus : arbre de dossiers, recherche, filtres, édition et versions.
- Composants : création, champs, contraintes, versions, compatibilité.
- Médias : dossiers, upload multiple, recherche, affichage, références.
- Paramètres : locales, API, preview, webhooks, membres et permissions.
- Agents : jetons/scopes, activité MCP, propositions de publication et approbations.

### Médias
S3 privé pour origine, objets publics uniquement lorsque publication et politique le permettent ; URLs signées ou distribution CDN selon configuration. Vérifier type MIME réel, taille, dimensions et hash ; ne pas faire confiance au nom ou à l'extension. Interdire exécutable, HTML actif et SVG non assaini dans le MVP. Scanner ou mettre en quarantaine selon configuration. Worker de dérivés WebP/AVIF et formats configurés, ratios conservés, limites de pixels et mémoire. Alt text traduisible, attribution, métadonnées. Prévenir la suppression d'un asset encore référencé. Ne pas effectuer de fetch d'une URL arbitraire fournie par un agent dans le MVP.

### Multilingue et SEO
Locales configurables, traductions indépendantes, fallback explicite. Slug localisable, title, description, canonical, robots, image sociale, redirections et sitemap en tant que données. Le site consommateur reste responsable du rendu HTML, des balises meta et de l'exposition du sitemap. Le CMS ne promet pas un référencement automatique.

### Workflows
Brouillon -> prêt à valider -> publié. Publication et révision sont distinguées ; un contenu déjà publié peut simultanément avoir un nouveau brouillon. Publication programmée par worker durable (phase ultérieure), fuseau affiché localement, exécution UTC. Historique, diff et restitution. Mode formulaire accessible sans preview. Le workflow avancé par rôle et étapes personnalisées est une évolution.

## 9. Sécurité et isolation

- Identité utilisateur : sessions HTTPonly, Secure, SameSite adapté, CSRF sur mutations, rotation et expiration. Pour mots de passe locaux : Argon2id et politique de réinitialisation sûre ; OIDC optionnel.
- RBAC initial : propriétaire, administrateur, développeur, éditeur, validateur/publisher, lecteur. Un éditeur ne reçoit pas automatiquement le droit de publier.
- Scopes explicites pour API/MCP ; tokens distincts lecture publique, preview, management, MCP. Pas de secret dans les logs, URLs ou builds frontend.
- Toutes requêtes PostgreSQL prennent le tenant en compte ; contraintes de FK tenant-aware, tests de fuite inter-espaces. RLS proposée en profondeur de défense, après validation rigoureuse avec pool SQLx et contexte de transaction.
- API rate limits par tenant, jeton et IP selon surface ; tailles max JSON, nombre de blocs, profondeur, relations et fichiers configurables.
- XSS : escape dans l'UI, AST richtext autorisé, pas d'injection HTML brute ; CSP stricte et contrôle des origines.
- SSRF : webhooks limités à HTTP(S) autorisé (HTTPS en production), contrôle DNS/IP et chaque redirection, blocage des réseaux privés et metadata endpoints sauf dérogation administrateur explicite et isolée. Timeouts, taille maximale réponse, pas de secrets dans payload.
- Webhooks signés HMAC avec timestamp et identifiant d'événement ; rotation des secrets, déduplication et protection replay documentées.
- Sauvegardes base + objets, restauration testée, contrôle des droits d'accès aux sauvegardes.
- Dépendances scannées (cargo audit/deny), conteneurs non-root, secrets injectés au runtime, ports internes non publics.
- Compte administrateur initial provisionné de façon sûre, aucun mot de passe par défaut.
- Logs d'audit append-only au niveau applicatif, durée de conservation et accès configurables ; distinguer historique métier et audit.
- Pas de télémétrie sortante par défaut.

Les configurations de sécurité ne remplacent pas un audit avant exposition publique.

## 10. Exploitation, disponibilité et performances

### Installation initiale
Docker Compose : cms-api, cms-worker, postgres, stockage objet et, optionnellement, redis et reverse proxy. L'administration est servie par le CMS ou un conteneur statique selon build. Volumes persistants, healthchecks, dépendances prêtes, migrations contrôlées avant bascule, .env.example sans secrets. Un proxy unique expose CMS et API sous TLS. Site client sur infrastructure indépendante.

### Résilience et cohérence
Outbox transactionnelle ; worker réserve avec SKIP LOCKED ou mécanisme équivalent, retries exponentiels, dead-letter et statut visible. Webhooks au moins une fois ; destinataires idempotents. Cache Redis indisponible : fallback base, pas de perte de contenu. Jobs médias bornés et isolés. Sauvegarde documentée et exercice de restauration. Versionnement des exports ; appliquer les migrations sans destruction par défaut. Mise à jour avec plan de rollback incluant compatibilité des schémas DB.

### Objectifs mesurables, à confirmer selon environnement

| Mesure | Cible initiale de test |
|---|---|
| Delivery cache chaud | p95 < 100 ms sur réseau de test local |
| Delivery sans cache | p95 < 250 ms, hors temps réseau externe |
| Sauvegarde d'un contenu standard | p95 < 500 ms |
| Envoi à l'iframe après édition locale | < 200 ms hors rendu client |
| Interruption publication vs lecture publique | Pas de document partiellement publié |
| Isolation et droits | Aucun accès inter-tenant ni brouillon par API Delivery |

Profil reproductible : 10 espaces, 10 000 contenus cumulés, 3 locales, 20 blocs/document médian, 100 requêtes concurrentes Delivery avec mélange de cache hit/miss. Documenter CPU, RAM, stockage, DB, taille des payloads, latences p50/p95/p99, erreurs et mémoire. Objectifs non garantis avant benchmark. Fixer un budget mémoire après mesure. Ne pas sur-optimiser à l'avance.

Métriques : débit/latence/routes HTTP et MCP, erreurs, cache hit, outbox backlog, durée jobs, pool DB, tailles objets. Liveness/readiness distinctes ; vérifier readiness des services indispensables, pas de secrets dans la page de santé.

## 11. Export, import et migration

Export ZIP versionné comprenant manifest, schémas, contenus, locales, liens, éventuellement médias et checksums. Les secrets, jetons et données d'authentification ne sont jamais exportés. Import transactionnel par lots, validation avant écriture, mode dry-run, table de correspondance des IDs, rapport des conflits et reprise idempotente.

Adaptateur Storyblok ultérieur fondé sur exports/API documentées et données appartenant à l'utilisateur : mapper spaces, stories, components, blocs, locales, assets et relations. Préserver les IDs source comme external_id, prévoir mapping personnalisable, rapporter champs non pris en charge. Ne pas promettre une compatibilité totale avec plugins, workflows ou champs propriétaires. Ne pas copier le code, la marque ni l'interface propriétaire.

## 12. Plan de réalisation et portes de validation

### Phase 0 — fondations
- Initialiser workspace, ADR, conventions, lint, test, CI et Compose.
- Installer migrations, configuration test, tracing, contrats d'erreurs et seed.
- Concevoir 4 à 5 maquettes originales : accueil, arbre contenu, visual editor, schema builder, médiathèque ; obtenir validation avant polissage final. Prévoir dark/light, clavier, focus, contraste et états vides/erreur.
- Définir modèles et schémas de sécurité.
Gate : démarrage propre, compilation, tests CI, base restaurable, interface shell indépendante.

### Phase 1 — noyau headless
- Comptes, espaces, RBAC, API tokens, dossiers.
- Composants versionnés et validation dynamique.
- Contenus, brouillons, révisions, publication, restauration, Delivery.
- Interface formulaire de saisie et arborescence.
- S3, médias simples et références.
Gate : deux espaces isolés, création de schéma sans redéploiement, page complète publiée, consommation JSON depuis site démo, révision brouillon jamais exposée publiquement.

### Phase 2 — éditeur visuel (pas optionnel)
- Protocole preview, SDK JavaScript, handshake, aperçu iframe.
- Sélection bidirectionnelle, arbre/blocs, champs dynamiques, glisser-déposer + clavier, changements en direct, sauvegarde et conflits.
- Site démo fonctionnel avec hero, texte, cards, FAQ, médias.
- Deuxième intégration minimaliste indépendante du premier framework.
Gate : test Playwright de création/édition visuelle d'une page, changement instantané ou fallback visible, conflit géré, publication et rendu public distincts. Test de rejet des messages issus d'une autre origine. Pas de SDK Symfony requis.

### Phase 3 — MCP et intégration agence
- Outils de lecture, schémas, contenus, blocs, médias, preview, diff.
- Droits MCP, refus de publish défaut, workflow de publication explicite.
- Multilingue et SEO, webhooks, export/import natif, observabilité.
Gate : un vrai client MCP crée un schéma, crée la page en brouillon, modifie des blocs, prévisualise, demande publication. Un utilisateur autorisé publie. Tous changements sont audités ; tests inter-tenant et conflits réussis.

### Phase 4 — robustesse et extensions
- Import Storyblok, publication planifiée, media derivatives, workflows étendus.
- Benchmarks, récupération des pannes, restauration, audit sécurité, docs de déploiement.
- SDK clients additionnels uniquement si la demande le justifie.
Gate : rapport de recette complet avec captures, benchmark reproductible, restauration vérifiée, liste des limites et architecture documentée.

Ne pas repousser l'éditeur visuel ou MCP au-delà du MVP commercial : le MVP livré inclut phases 0 à 3. Phase 4 est la suite du produit.

## 13. Plan de tests minimal et définition de terminé

- Unitaires : valeurs, validation des champs, nesting, dépendances, transitions, droits, workflow de publication.
- Intégration réelle : requêtes SQLx, JSONB, migrations, S3, transactions, rollback, révisions concurrentes, outbox, suppression référencée.
- Contrats : OpenAPI, JSON Schema, erreur structurée, MCP list/tools/call, pagination et versioning.
- Sécurité : IDOR, accès tenant croisé, brouillon exposé, autorisation publish, XSS richtext, message iframe forgé, token expiré/révoqué, CSRF, SSRF, fichiers non autorisés, taille limite.
- E2E Playwright : espace A et B, créer schema hero, créer page, modifier via éditeur visuel, déplacer un bloc, upload image, sauvegarder, comparer versions, publier, vérifier API publique, modifier brouillon, vérifier invariance de publié, restaurer, dépublier.
- MCP E2E : client réel, mauvais arguments, dry-run, idempotence, mauvais scope, concurrence, audit ; l'outil d'écriture ne permet aucune action que REST refuserait.
- Résilience : Redis indisponible, S3 indisponible, redémarrage worker, retry webhook, restauration backup, invalidation cache.
- Expérience : clavier, accessibilité, largeur desktop, zoom, champs longs, arbres volumineux, chargements, messages d'erreur, absence de contrôles décoratifs inactifs.
- CI : cargo fmt --check, cargo clippy avec warnings traités selon règles projet, cargo test, build release, build WASM, audit des dépendances, migrations et e2e.
- Livrer rapport de recette : statut réel par scénario, preuves, captures, commandes reproductibles et bugs restants ; ne jamais masquer un test échoué.

## 14. Consignes à l'agent de développement

1. Lire intégralement cet ADR et formaliser les écarts dans un ADR additionnel. Ne pas modifier silencieusement les décisions.
2. Avant code, produire un backlog priorisé, diagramme et contrats API, menaces principales, maquettes de l'administration et plan de test.
3. Utiliser une architecture pragmatique, pas de sur-ingénierie. Commits atomiques et migrations non destructrices.
4. Ne pas générer d'interface ressemblant visuellement à Storyblok ; créer un design system propre à EpicCMS.
5. Ajouter des fonctionnalités verticalement de bout en bout (domaine -> base -> service -> API -> UI/tests).
6. Maintenir le support universel : aucune dépendance Symfony, Twig ou autre framework client obligatoire. Le bridge JavaScript minimal est l'unique intégration visuelle de référence ; les clients API restent libres.
7. Chaque service métier doit être utilisable avec la même logique depuis REST et MCP ; ne jamais contourner RBAC, validation, audit ou révisions.
8. Ne pas inventer d'API, de résultat de test ou de benchmark. Vérifier la documentation de chaque bibliothèque et la réalité de l'exécution.
9. Ne jamais utiliser un compte ou un secret réel dans les tests. Prévoir données de démonstration isolées.
10. Documenter installation, variables, backup/restore, configuration preview, création de contenu, intégration site et configuration MCP. Fournir un exemple client HTTP indépendant en plus du site démo.
11. Interrompre en cas de décision produit bloquante ou modification majeure du périmètre ; sinon avancer avec les hypothèses explicitement documentées.
12. Livrer un projet réellement exécutable, pas uniquement des écrans mockés ni des routes factices.

## 15. Risques, hypothèses et points à arbitrer

| Risque | Mitigation |
|---|---|
| Complexité du visuel multi-framework | Spécification bridge réduite, site démo et seconde intégration, fallback formulaire/reload |
| Évolution de schémas | Versions immuables et migration explicite |
| Fuite multi-tenant ou brouillons | Tests d'isolation, surfaces séparées et scopes |
| WASM/Leptos et richtext complexe | POC précoce ; intégrer un composant navigateur éprouvé si nécessaire |
| MCP modifie trop de contenu | Dry-run, scopes, approbation par révision, audit, limites |
| Cohérence cache/publication | Clés versionnées, outbox, tests d'invalidation |
| Empilement fonctionnel | MVP phases 0–3 ; e-commerce et fonctionnalités propriétaire hors scope |

Hypothèses proposées : multi-tenant par espaces, REST avant GraphQL, PostgreSQL, stockage S3, administration web, self-hosting, éventuels composants JS strictement limités au besoin de l'interface et du bridge. Le choix licence, hébergement de démonstration, signature graphique et règles précises d'approbation sont à valider. L'objectif est un cœur majoritairement Rust, pas une interdiction dogmatique du JavaScript dans le navigateur.

## 16. Références techniques à consulter avant implémentation

- Axum : https://docs.rs/axum/
- Leptos : https://book.leptos.dev/
- SQLx : https://docs.rs/sqlx/
- PostgreSQL JSON : https://www.postgresql.org/docs/current/datatype-json.html
- SDK Rust MCP officiel : https://github.com/modelcontextprotocol/rust-sdk
- Spécification MCP : https://modelcontextprotocol.io/specification/
- postMessage : https://developer.mozilla.org/en-US/docs/Web/API/Window/postMessage
- OpenAPI : https://spec.openapis.org/oas/
- Storyblok, référence fonctionnelle et intégration preview : https://www.storyblok.com/docs/manuals/visual-editor ; https://www.storyblok.com/docs/libraries/js/preview-bridge

Ces références sont des points de départ ; vérifier les versions, compatibilités et API au moment de l'implémentation.

## Décision finale

Construire EpicCMS sous forme d'un monolithe modulaire Rust, headless, self-hosted et API-first, doté d'un véritable éditeur visuel indépendant du framework client et d'une interface MCP sécurisée. Les contenus sont portables, versionnés et publiés explicitement. Les premiers cas d'usage visent les agences et développeurs qui souhaitent administrer plusieurs sites sans e-commerce et sans dépendre d'un SDK propriétaire.
