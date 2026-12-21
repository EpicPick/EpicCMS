# Recette EpicCMS — 19 décembre 2026

Périmètre : MVP, [ADR-001 §10 et §13](../adr/ADR-001-EpicCMS.md). Les mesures sont locales.

## Vérifications

| Scénario | Résultat et preuve |
|---|---|
| Rust et PostgreSQL | 64 tests réussis (`cargo test --workspace`, PostgreSQL et Redis configurés). `cargo fmt --all --check` et `cargo clippy --workspace --all-targets -- -D warnings` réussis. |
| Contenu et isolation | `content_lifecycle` et `isolation` : cycle de vie, brouillon, publication multilingue, migration de schéma et séparation des espaces. |
| API et MCP | `every_route_is_documented` vérifie les chemins Management et trois chemins de référence. `openapi.spec.ts` valide les schémas de création de contenu et de sauvegarde contre le YAML servi, les codes 200/201/400/409/412/422, les types MIME, `ETag` et `X-Request-Id`. Les autres opérations restent à couvrir. Client rmcp : politique de publication, brouillon d’agent et approbation humaine. |
| Sécurité | Tests Rust réussis : RBAC, CSRF, jetons, XSS, fichiers, références, SSRF, CORS et preview. Pas d’audit exhaustif. |
| Playwright Chromium | 18/18 en 1,1 min sur une base dédiée avec stockage local et admin release (ports 8097, 4007, 4107). Création de schéma, blocs, média, publication, restauration, conflit, formulaire, permissions, messages forgés, SSR, import et validation. Édition → iframe : 99 ms sur une observation, Playwright inclus. |
| [Circuit de validation](captures/14-circuit-validation.png) | Configuration, étapes par rôle, refus de saut, isolation des langues et espaces, nouvelle révision et contrôle à l’exécution des programmations. |
| Synchronisation Storyblok | Modification par langue, traduction ajoutée, réimport sans révision superflue, refus d’une confirmation périmée, préservation des brouillons locaux et de la version publiée. Deux tests Node réussis sur l’adaptateur JS avec données synthétiques. |
| Connexion Storyblok | Serveur HTTP simulé pour pagination, détail, authentification et lecture anonyme d’un média. Contrôles de droits et d’erreurs sur l’API EpicCMS. Réponses simulées dans Playwright pour vérifier le formulaire, la confirmation et l’effacement du jeton. |
| [Import Storyblok](captures/13-import-storyblok.png) | Données synthétiques : simulation sans création, modification de clé, confirmation, réimport, ZIP avec média, traduction anglaise, liens circulaires, texte riche et confidentialité des brouillons. Rejet de chemins dangereux, de liens invalides et d’une confirmation pour un autre fichier. Aucun espace Storyblok réel testé. |
| [Formats d’image](captures/08b-formats.png) | JPEG et PNG, ratio conservé, pas d’agrandissement. Deux traitements concurrents, accès signé et public, ETag et `304`, conservation de l’original, décodage WebP et AVIF dans Chromium. Sur la démo locale, `atelier-hero.png` : 680 931 octets, WebP 888 874, AVIF 11 140. Chromium a chargé l’AVIF (1 600 × 900). Résultat propre à cette image. |
| [Publication programmée](captures/03d-programmation.png) | Chromium : saisie en heure locale, conservation après rechargement et annulation. PostgreSQL : échéance avancée en base, deux workers concurrents, un seul événement, révision 2 publiée malgré un brouillon 3, contrôle du nom public, révocation des droits et isolation des espaces. |
| Export et import | `export_import_roundtrip` réussi. |
| Dépendances | `cargo deny check` réussi sans dérogation après migration directe vers `time`. `chrono` non maintenu (RUSTSEC-2026-0543) reste transitif via `object_store` côté serveur, absent du graphe WASM. |
| Édition visuelle | [Texte riche](captures/03c-texte-riche.png) : saisie, gras, italique, rendu dans l’iframe, sauvegarde et retour sur le bloc. Tests complémentaires pour les listes, les liens, l’annulation, la lecture seule et le collage filtré. |
| Composants | [Aperçu de carte](captures/04b-apercu-carte.png) : depuis le filtre, navigation par Tab, sélection par Entrée, activation d’un champ et passage à Hero par Espace. Vérification du focus, de l’état `aria-pressed`, du rendu et de la maquette de secours. |
| Expérience | [21 captures](captures/), dont [éditeur](captures/03-editeur-visuel.png), [mobile](captures/03b-editeur-mobile.png), [historique](captures/05-historique-diff.png), [conflit](captures/06-conflit.png) et [SSR](captures/07-second-client-ssr.png). Accessibilité complète, zoom, champs longs et très grands arbres à vérifier. |

### Intégration continue

La [CI GitHub Actions de 60a9d34](https://github.com/EpicPick/EpicCMS/actions/runs/50635186107)
a réussi le 20 décembre 2026, y compris les quatre builds frontend et la recette
Chromium. La [recette agence IA2](IA2.md) avec Claude Code a été exécutée séparément
sur Windows ; la CI utilise un assistant simulé.

### Déploiement Docker

Image Linux construite avec `infra/Dockerfile`. [Essai Compose local](../runbooks/deployment.md) réussi sur un projet isolé : migration et initialisation du bucket terminées avec le code 0, API saine, worker démarré, PostgreSQL, Redis et RustFS disponibles. Via Caddy sur `https://localhost:18443`, `/health/ready` indique `ready` avec les trois dépendances à `true` ; `/login` et `/sdk/preview-bridge.js` répondent 200 avec les types HTML et JavaScript attendus. Certificat local accepté pour le test ; émission ACME publique non testée.

## Résilience

- **Restauration réussie** : `pg_dump -Fc` de la base de démo, `pg_restore -e` dans une base neuve. Copie des trois objets référencés vers un RustFS vide via requêtes signées, vérification SHA-256 avant et après. Avec Redis désactivé, `/delivery/v1/atelier/content?slug=/` renvoie HTTP 200 et la révision 2, comme à la source. Voir le [runbook](../runbooks/backup-restore.md). Cet exercice ne mesure pas le délai de reprise en production.
- **Arrêt de RustFS** sur la copie : Delivery reste à 200, révision 2. `/health/ready` répond 503 (`storage=false`, `database=true`) après 25,2 s avant correction. Les trois sondes sont désormais concurrentes et limitées à 2 s chacune. Le test `stalled_storage_degrades_readiness_but_not_delivery` vérifie le 503 sous 3 s et Delivery à 200 avec un serveur muet.
- **Worker séparé** : arrêt forcé, création et publication pendant l’arrêt, puis redémarrage. L’outbox passe de 65 événements traités et 2 en attente à 67 traités et 0 en attente. L’interruption au milieu d’un envoi HTTP reste à tester.
- **Redis et webhooks** : tests réussis pour le démarrage sans Redis joignable, l’invalidation à la publication, la signature, les nouvelles tentatives et la mise en échec définitive des webhooks.

## Boutique Shopware 6.7 — 20 décembre 2026

Recette du [plugin Shopware](../integration/shopware.md) (ADR-010) sur `dockware/dev:6.7.2.2`
et EpicCMS construit depuis l’arbre de travail, base `epiccms_p3` isolée :

- plugin installé et activé, administration construite (Vite), élément « Région EpicCMS »
  et ses réglages dans les Shopping Experiences ;
- recherche de produits dans la vraie Store API depuis EpicCMS, page publiée avec trois
  produits, landing page Shopware rendue avec les vignettes du thème (prix, ajout au panier) ;
- webhook signé : refusé tant que le secret manquait (401), accepté ensuite (204) ; page à
  jour environ 5 s après publication alors que le cache dure 300 s ;
- aperçu : pont incrémental connecté à la vraie page, sélection du hero et frappe
  redessinée dans la racine fantôme (12 à 19 ms affichés par l’éditeur).

Écarts corrigés pendant la recette : langue du domaine lue dans `_locale`
(`SalesChannelRequest::ATTRIBUTE_DOMAIN_LOCALE`), étiquettes HTTP par `CacheTagCollector`
en 6.7, réglage « URL publique » pour un CMS joint par une adresse interne, état de
chargement du sélecteur de produits.

Sur un second banc 6.7.2.2 en mode production, le webhook a renouvelé la page
ciblée sur les deux canaux (anglais et allemand). L’autre page est restée en
cache. La dernière copie du fragment a été servie pendant la panne simulée de
Delivery. Playwright a vérifié que changer de traduction conserve le canal
sélectionné et renouvelle la session. Le ZIP a passé le contrôle local de conformité.

## PrestaShop 9.0.2 — 20 décembre 2026

Avec le [module EpicCMS](../integration/prestashop.md) et le thème Classic,
la recherche authentifiée renvoie produits et catégories. Sans clé, elle répond
HTTP 403. La sélection de saison affiche neuf cartes dans [l’aperçu](captures/41-prestashop-apercu.png)
et sur [l’accueil publié](captures/43-prestashop-accueil.png). La boutique de
démonstration n’avait aucune meilleure vente à afficher.

## Thème des quatre exemples et import Storyblok — 20 décembre 2026

Sept tests Playwright réussis sur une base PostgreSQL isolée : pages publiées,
404, aperçu et sélection dans Next.js, Nuxt, Astro et Symfony/Twig ; thème absent
tant que le global est en brouillon, puis couleur, typographie et forme contrôlées
après publication, avec la classe de mouvement dans l’aperçu ; deux parcours
Storyblok (API simulée et fichier local avec réimport).

Les trois tests PostgreSQL de `cargo test -p epiccms-api --test storyblok`
passent également, dont le ZIP avec médias et traductions et la protection des
modifications locales. Aucun export de projet réel n’était disponible.

## Sauvegarde Management

300 sauvegardes du même brouillon en 299,05 s, **p95 de 54,85 ms** (objectif < 500 ms),
p50 de 38,13 ms, p99 de 117,05 ms et maximum de 297,2 ms. Aucun échec. La page
commence à la version 1, reçoit 20 blocs lors d’une écriture de préparation puis atteint
la version 302. Chaque envoi modifie le titre du Hero et transmet le document complet
(9 358 octets à la fin) avec la version attendue. La mesure inclut la sérialisation,
le POST local, la lecture de la réponse JSON et la vérification de la nouvelle version.
Elle exclut le délai de sauvegarde automatique de l’interface.

Même poste que pour Delivery, API release avec worker intégré, stockage mémoire,
PostgreSQL sur une base dédiée, sans Redis. Un seul client, une écriture par seconde.
Des compilations et tests ont eu lieu sur la même machine. Le jeu résident Windows du
processus API, relevé toutes les 5 s via `WorkingSet64`, passe de 14,89 Mo au démarrage
à 18,44, 18,89, 18,91 et 18,71 Mo aux minutes 1 à 4, puis 19,44 Mo à 295 s.
Pic du processus (`PeakWorkingSet64`) : 35,45 Mo. Cinq minutes ne suffisent pas à
conclure sur le comportement en continu ou sous forte concurrence.

### Écritures concurrentes — 20 décembre 2026

`node tests/bench/save.mjs 120 500 10` : 10 boucles concurrentes avec une même
session administrateur, chacune sur sa page de 20 blocs, dans un espace commun.
Après une écriture de préparation par page, chaque boucle vise une sauvegarde
toutes les 500 ms. Les requêtes d’une même page sont séquentielles.

| Écritures mesurées | Durée | p50 | p95 | p99 | Maximum |
|---:|---:|---:|---:|---:|---:|
| 1 200 | 59,56 s | 51,03 ms | 62,70 ms | 73,53 ms | 88,85 ms |

Les dix pages atteignent la version 122 sans erreur. Premier document final :
9 360 octets. Binaire release local du 19 décembre (avant migration des dates),
worker intégré, stockage mémoire, PostgreSQL sur une base dédiée, sans Redis.
Le p95 reste inférieur à 500 ms pour cette charge. Ce test court ne couvre ni
la concurrence sur une même version ni l’évolution de la mémoire sur plusieurs heures.

Pour reproduire, définir `DATABASE_URL` vers une base jetable vide et `EPICCMS_SECRET_KEY`,
puis depuis la racine :

```bash
mkdir -p var
export EPICCMS_BIND=127.0.0.1:8098 CMS=http://127.0.0.1:8098
export EPICCMS_STORAGE=memory EPICCMS_EMBEDDED_WORKER=true BENCH_CREDENTIALS=var/save-login.json
unset EPICCMS_REDIS_URL
(cd var && ../target/release/epiccms seed-demo --output ./save-login.json)
target/release/epiccms serve &
api=$!
curl -fsS --retry 10 --retry-connrefused "$CMS/health/ready"
node tests/bench/save.mjs 300 1000
kill "$api"
```

Le script crée un espace et une page par boucle sans publication. Il s'arrête à la première
erreur HTTP ou version inattendue.

### Suivi mémoire sous Windows

Construire `cargo build --release -p epiccms-api` et définir `DATABASE_URL` vers le
PostgreSQL local. Créer une base vide réservée à la mesure, avec un nom unique :

```powershell
docker exec epiccms-dev-postgres-1 createdb -U epiccms epiccms_soak_01
./tests/bench/soak.ps1 -Database epiccms_soak_01 -Minutes 120 -Editors 10 -IntervalMs 1000
```

Le script remplace le nom de la base dans `DATABASE_URL`, démarre sa propre API
sur `127.0.0.1:18088` (`-Port` pour le modifier) et relève toutes les dix secondes
la mémoire résidente, les octets privés et le pic résident du processus API.
Consulter `var/epiccms_soak_01/memory.csv` et `result.json`. Les fichiers restent
locaux. Vérifier le total et les versions avant d’interpréter les mesures. La base
de mesure peut ensuite être supprimée avec `dropdb`.

## Delivery — résultats

30 secondes par passe, 100 requêtes concurrentes, 9,4 Kio en moyenne par réponse. Le débit inclut le temps de terminer les requêtes en vol.

| Profil | Requêtes | Req/s | Erreurs | Hits | p50 ms | p95 ms | p99 ms | Pic API (Mo) | Δ RSS Node (Mo) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Redis, mixte | 54 649 | 1 820 | 0 | 85 % | 51,4 | 80,8 | 100,3 | 53,6 | +226 |
| Redis, chaud | 60 644 | 2 020 | 0 | 100 % | 47,9 | 66,1 | 77,6 | 53,6 | +235 |
| Sans Redis, mixte | 34 172 | 1 137 | 0 | 0 % | 85,2 | 106,9 | 125,1 | 55,8 | +166 |

Les p95 respectent les objectifs de l’ADR (100 ms à chaud et 250 ms sans cache).
`PeakWorkingSet64` mesure le pic du processus API, commun aux deux premières passes.
Budget proposé pour une prochaine recette Delivery seule : 128 Mio par processus API,
à confirmer sur une exécution longue et avec des médias. La mémoire du client inclut
les échantillons de latence.

## Delivery — protocole

Windows, Ryzen 9 3900X (24 processeurs logiques), 32 Go de RAM, SSD, Docker Desktop (15,6 Gio), PostgreSQL 17.12 Alpine (base de 153 Mio), Redis 7, Node 24.18.0. API native release, 20 connexions PostgreSQL, HTTP sur boucle locale, sans proxy. Le client et le serveur partagent la machine avec les compilations : une passe par profil, sans garantie de capacité en production.

Sur une **base jetable neuve** avec `DATABASE_URL` et `EPICCMS_SECRET_KEY` définis, depuis la racine :

```bash
export EPICCMS_BIND=127.0.0.1:8091 CMS=http://127.0.0.1:8091
export EPICCMS_RATE_MANAGEMENT=100000 EPICCMS_RATE_DELIVERY=100000
export EPICCMS_STORAGE=memory BENCH_CREDENTIALS=var/bench-login.json
export EPICCMS_REDIS_URL=redis://127.0.0.1:6379/11
# Le répertoire isolé évite de réécrire les configurations des deux sites de démo.
mkdir -p var
(cd var && ../target/release/epiccms seed-demo --output ./bench-login.json)
export EPICCMS_EMBEDDED_WORKER=false
target/release/epiccms serve &
api=$!
curl -fsS --retry 10 --retry-connrefused "$CMS/health/ready"
node tests/bench/seed.mjs
node tests/bench/load.mjs 30 100 0.7
node tests/bench/load.mjs 30 100 1
kill "$api"
unset EPICCMS_REDIS_URL
target/release/epiccms serve &
api=$!
curl -fsS --retry 10 --retry-connrefused "$CMS/health/ready"
node tests/bench/load.mjs 30 100 0.7
kill "$api"
```

Le peuplement a pris 360 s avec le worker intégré actif. Pour les mesures, le worker est arrêté et aucune écriture n’est effectuée. Les limites relevées sont réservées au test local. Garder les fichiers de jetons sous `var/` privés.

Les dix espaces mesurés contiennent chacun 1 000 pages publiées en trois locales et 20 blocs racine par page. Chaque URL utilise une locale déterminée par l’indice de la page. Pour le profil mixte, 70 % des tirages ciblent les 20 premières pages de chaque espace et 30 % l’ensemble. Le taux de succès du cache est celui de `X-Epic-Cache`, mesuré sur les réponses 200. Le profil chaud réutilise les 200 pages fréquentes après la passe mixte.

## Tests A/B et cache de boutique — 21 décembre 2026

Poste de développement, conteneurs locaux. Médianes de 7 requêtes, Shopware 6.7.2.2 avec
`APP_ENV=prod` ; « recalculée » : même page avec un paramètre inconnu du cache.

| Page | Recalculée | Cache |
|---|---|---|
| Page avec un test en cours | 94 ms | 15 ms |
| Page catégorie | 179 ms | 15 ms |

Après un changement de répartition : page du test recalculée une fois (163 ms) puis en cache
(17 ms) ; page catégorie toujours en cache (29 ms). Parcours visiteur et webhook : 10 contrôles
sur 10 pour Shopware et pour PrestaShop 9.0.2. Non mesurés : CDN externe, sites statiques.
