<img src="docs/brand/epiccms-mark.svg" alt="Logo EpicCMS" width="88">

# EpicCMS

CMS headless visuel, auto-hébergé et « AI-native », écrit en Rust.

- **Headless universel** : contenus servis en JSON par une Content Delivery API ; aucun framework
  imposé aux sites (démos en HTML/JS natif et en Node.js SSR).
- **Epic, l’assistant** : sites complets avec leur propre direction artistique, pages, retouches,
  traductions et SEO, relus visuellement par l’IA et suivis en direct ; rien n’est écrit sans
  validation ([documentation](docs/api/assistant.md)).
- **Éditeur visuel** : le vrai site client dans une iframe, arbre de blocs, inspecteur
  contextuel, glisser-déposer et clavier, autosave avec contrôle de conflits, aperçu
  desktop/tablette/mobile, mode formulaire, historique et diff.
- **Schémas dynamiques versionnés** (18 types de champs), migrations explicites avec dry-run.
- **[Collaboration éditoriale](docs/api/workflow.md)** : attribution, commentaires, corrections, notifications et décisions par langue et révision.
- **[Sécurité optionnelle](docs/runbooks/federation.md)** : connexion OIDC, OAuth 2.1 pour MCP et politiques PostgreSQL RLS.
- **[Import Storyblok](docs/api/storyblok.md)** : Management API ou JSON/ZIP, correspondances, synchronisation des brouillons avec protection des modifications locales et [adaptateur de rendu](examples/storyblok-migration/adapter.mjs).
- **[Images](docs/api/images.md)** : cadrage par point d’intérêt et format, conversion WebP et AVIF des JPEG et PNG statiques, avec conservation du fichier original.
- **[Champs personnalisés](docs/api/custom-fields.md)** : une page de votre site édite la valeur dans l’inspecteur.
- **Révisions immuables**, publication immédiate ou [programmée](docs/api/publication.md) d'une révision exacte, restauration, multilingue avec
  repli explicite, SEO, redirections, sitemap.
- **Serveur MCP natif** (Streamable HTTP) adossé aux mêmes services que l'API REST : 26 outils,
  dry-run, idempotence, refus de publication par défaut, approbation humaine liée au hash.
- **Sécurité** : RBAC par espace, jetons à scopes hashés, CSRF, CSP stricte, isolation des
  espaces testée, médias vérifiés par signature binaire, webhooks HMAC avec garde SSRF, audit
  append-only, aucune télémétrie.

Architecture et décisions : [ADR-001](docs/adr/ADR-001-EpicCMS.md),
[ADR-002](docs/adr/ADR-002-implementation-decisions.md). Conventions : [AGENTS.md](AGENTS.md).
Avancement : [ROADMAP.md](ROADMAP.md). Recette : [docs/recette/RAPPORT.md](docs/recette/RAPPORT.md).

## Visite guidée

### Créer à la main

L’éditeur visuel affiche le vrai site du client : on choisit des blocs dans la bibliothèque,
on les remplit dans l’inspecteur et on voit le résultat immédiatement, sur ordinateur et
sur mobile.

![Éditeur visuel : arbre de blocs, aperçu du vrai site et inspecteur](docs/recette/captures/03-editeur-visuel.png)

<table>
<tr><td width="50%"><img src="docs/recette/captures/02-contenus.png" alt="Contenus de l’espace, par langue et par état"><br><sub>Contenus de l’espace, par langue et par état</sub></td><td width="50%"><img src="docs/recette/captures/03b-editeur-mobile.png" alt="Aperçu mobile dans l’éditeur"><br><sub>Aperçu mobile dans l’éditeur</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/19-selecteur-de-blocs.png" alt="Sélecteur de blocs avec aperçu"><br><sub>Sélecteur de blocs avec aperçu</sub></td><td width="50%"><img src="docs/recette/captures/18-bibliotheque-composants.png" alt="Bibliothèque : 57 composants rangés par dossier"><br><sub>Bibliothèque : 57 composants rangés par dossier</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/04-schema-builder.png" alt="Constructeur de schémas versionnés"><br><sub>Constructeur de schémas versionnés</sub></td><td width="50%"><img src="docs/recette/captures/03c-texte-riche.png" alt="Texte riche"><br><sub>Texte riche</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/29-nouvel-espace-modeles.png" alt="Nouvel espace à partir d’un modèle EpicCMS"><br><sub>Nouvel espace à partir d’un modèle EpicCMS</sub></td><td width="50%"><img src="docs/recette/captures/30-modeles-de-pages.png" alt="Modèles de pages réutilisables"><br><sub>Modèles de pages réutilisables</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/08-medias.png" alt="Médiathèque"><br><sub>Médiathèque</sub></td><td width="50%"><img src="docs/recette/captures/08b-formats.png" alt="Variantes WebP et AVIF"><br><sub>Variantes WebP et AVIF</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/05-historique-diff.png" alt="Historique et comparaison des révisions"><br><sub>Historique et comparaison des révisions</sub></td><td width="50%"><img src="docs/recette/captures/06-conflit.png" alt="Conflit d’édition détecté, rien n’est écrasé"><br><sub>Conflit d’édition détecté, rien n’est écrasé</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/03d-programmation.png" alt="Publication programmée"><br><sub>Publication programmée</sub></td><td width="50%"><img src="docs/recette/captures/14-circuit-validation.png" alt="Circuit de validation par langue"><br><sub>Circuit de validation par langue</sub></td></tr>
</table>

### Créer avec Epic, l’assistant

Décrivez l’activité : Epic propose un site complet avec **sa propre direction artistique**
(couleurs, typographies, effets animés), le **regarde** sur ordinateur et sur mobile, corrige,
puis vous laisse tout relire avant de créer des brouillons. Vous suivez son travail **en direct**,
panneau agrandi.

![Epic en direct : journal des étapes et pages qu’il regarde pour vérifier son travail](docs/recette/captures/20-epic-direct.png)

<table>
<tr><td width="50%"><img src="docs/recette/captures/21-epic-plan-site.png" alt="La proposition, son plan et l’aperçu navigable"><br><sub>La proposition, son plan et l’aperçu navigable</sub></td><td width="50%"><img src="docs/recette/captures/22-epic-visionneuse.png" alt="Visionneuse plein écran des captures d’Epic"><br><sub>Visionneuse plein écran des captures d’Epic</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/28-epic-relecture-vrai-site-mobile.png" alt="Epic relit une page sur le vrai site, en mobile"><br><sub>Epic relit une page sur le vrai site, en mobile</sub></td><td width="50%"><img src="docs/recette/captures/16-epic-plan.png" alt="Une page proposée : plan détaillé avant application"><br><sub>Une page proposée : plan détaillé avant application</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/17-epic-applique.png" alt="Plan appliqué : tout reste en brouillon"><br><sub>Plan appliqué : tout reste en brouillon</sub></td><td width="50%"><img src="docs/recette/captures/15-assistant-proposition.png" alt="Réécriture d’un bloc dans l’éditeur, comparée avant acceptation"><br><sub>Réécriture d’un bloc dans l’éditeur, comparée avant acceptation</sub></td></tr>
</table>

Trois briefs, trois sites générés avec Claude Code, sans retouche :

<table>
<tr><td width="50%"><img src="docs/recette/captures/23-site-jazz.png" alt="Club de jazz à Marseille : sombre, Didone italique, faisceau lumineux"><br><sub>Club de jazz à Marseille : sombre, Didone italique, faisceau lumineux</sub></td><td width="50%"><img src="docs/recette/captures/24-site-paysagistes.png" alt="Paysagistes à Annecy : éditorial, sobre, angles vifs"><br><sub>Paysagistes à Annecy : éditorial, sobre, angles vifs</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/25-site-boulangerie.png" alt="Boulangerie punk à Lille : fluo, capitales serrées, rayures animées"><br><sub>Boulangerie punk à Lille : fluo, capitales serrées, rayures animées</sub></td><td width="50%"><img src="docs/recette/captures/26-site-boulangerie-sections.png" alt="Sections variées et ornements aux couleurs du thème"><br><sub>Sections variées et ornements aux couleurs du thème</sub></td></tr>
</table>

<p align="center"><img src="docs/recette/captures/27-site-jazz-mobile.png" width="300" alt="Le site du club de jazz sur mobile"><br><sub>Le même site sur mobile</sub></p>

### Dans une boutique Shopware

Le plugin Shopware 6.6 et 6.7 synchronise les pages et leur SEO, ajoute des contenus aux
fiches produits et aux catégories et affiche les cartes du thème dès l’aperçu
([guide](docs/integration/shopware.md), [ADR-010](docs/adr/ADR-010-commerce-regions.md)).

<table>
<tr><td width="50%"><img src="docs/recette/captures/31-shopware-region-boutique.png" alt="Page de campagne Shopware rendue par EpicCMS, vignettes du thème"><br><sub>Page de campagne Shopware rendue par EpicCMS, vignettes du thème</sub></td><td width="50%"><img src="docs/recette/captures/32-shopware-apercu-editeur.png" alt="Aperçu en direct de la vraie page Shopware dans l’éditeur"><br><sub>Aperçu en direct de la vraie page Shopware dans l’éditeur</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/34-epiccms-selecteur-produits.png" alt="Choix d’un produit de la boutique"><br><sub>Choix d’un produit de la boutique</sub></td><td width="50%"><img src="docs/recette/captures/35-shopware-shopping-experiences.png" alt="Élément « Région EpicCMS » dans les Shopping Experiences"><br><sub>Élément « Région EpicCMS » dans les Shopping Experiences</sub></td></tr>
<tr><td><img src="docs/recette/captures/36-shopware-landing.png" alt="Page synchronisée"><br><sub>Page synchronisée avec les produits d’une catégorie</sub></td><td><img src="docs/recette/captures/39-shopware-apercu-categorie.png" alt="Aperçu de la catégorie"><br><sub>Cartes du thème dans l’éditeur</sub></td></tr>
<tr><td><img src="docs/recette/captures/37-shopware-fiche.png" alt="Fiche produit"><br><sub>Guide d’entretien sur la fiche</sub></td><td><img src="docs/recette/captures/38-shopware-categorie.png" alt="Page catégorie"><br><sub>Bandeau éditorial sur la catégorie</sub></td></tr>
</table>

### Dans une boutique PrestaShop 9

Avec le [module PrestaShop](docs/integration/prestashop.md), composez l’accueil dans
EpicCMS à partir du catalogue. L’aperçu affiche les cartes du thème Classic.
Après publication, PrestaShop continue de calculer les prix et les remises.

<table>
<tr><td width="50%"><img src="docs/recette/captures/41-prestashop-apercu.png" alt="Éditeur EpicCMS avec les nouveautés PrestaShop dans l’aperçu"><br><sub>Sélection de saison dans l’éditeur</sub></td><td width="50%"><img src="docs/recette/captures/43-prestashop-accueil.png" alt="Accueil PrestaShop avec quatre nouveautés et deux vêtements à prix réduit"><br><sub>La même sélection publiée sur l’accueil PrestaShop</sub></td></tr>
</table>

### Construire dans la page et réutiliser ses blocs

Glissez les blocs dans la page, écrivez les titres sur place, puis gardez une section comme
copie, gabarit ou bloc synchronisé ([guide](docs/api/blocks.md)).

<table>
<tr><td width="50%"><img src="docs/recette/captures/44-glisser-depuis-la-bibliotheque.png" alt="Bloc Hero glissé depuis la bibliothèque vers la page"><br><sub>Glisser un bloc depuis la bibliothèque</sub></td><td width="50%"><img src="docs/recette/captures/45-ecrire-dans-la-page.png" alt="Titre écrit directement dans la page"><br><sub>Écrire dans la page</sub></td></tr>
<tr><td><img src="docs/recette/captures/46-enregistrer-un-bloc.png" alt="Choix entre copie, gabarit et bloc synchronisé"><br><sub>Copie, gabarit ou bloc synchronisé</sub></td><td><img src="docs/recette/captures/48-bloc-synchronise.png" alt="Source d’un bloc synchronisé et pages concernées"><br><sub>Modifier une fois pour toutes les pages</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/51-texte-riche-dans-la-page.png" alt="Texte riche écrit dans la page avec sa barre de mise en forme"><br><sub>Mettre en forme sur place</sub></td><td width="50%"><img src="docs/recette/captures/52-style-de-bloc.png" alt="Panneau Style d’une section"><br><sub>Régler le style d’une section</sub></td></tr>
</table>

### Campagnes, formulaires et relecture client

<table>
<tr><td width="50%"><img src="docs/recette/captures/50-campagnes-calendrier.png" alt="Calendrier des campagnes"><br><sub>[Campagnes](docs/api/campaigns.md) : début, fin et retour automatique</sub></td><td width="50%"><img src="docs/recette/captures/57-controle.png" alt="Rapport avant publication"><br><sub>[Contrôle](docs/api/reviews.md#contrôle) avant publication</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/53-formulaire.png" alt="Formulaire sur le site"><br><sub>[Formulaire](docs/api/forms.md) sur le site</sub></td><td width="50%"><img src="docs/recette/captures/55-relecture-client.png" alt="Page de relecture ouverte par un client"><br><sub>[Relecture](docs/api/reviews.md) par le client, sans compte</sub></td></tr>
</table>

### Tester deux versions d’une section

[Tests A/B](docs/api/experiments.md) sur n’importe quel contenu : choisissez le pourcentage de
visiteurs, gardez la meilleure version. Epic propose les variantes et lit les résultats.

<p><img src="docs/recette/captures/58-tests-ab.png" alt="Résultats d’un test A/B et curseur de répartition des visiteurs"></p>

### Et aussi

<table>
<tr><td width="50%"><img src="docs/recette/captures/07-second-client-ssr.png" alt="Second client indépendant, rendu serveur"><br><sub>Second client indépendant, rendu serveur</sub></td><td width="50%"><img src="docs/recette/captures/13-import-storyblok.png" alt="Import depuis Storyblok"><br><sub>Import depuis Storyblok</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/09-parametres.png" alt="Paramètres de l’espace"><br><sub>Paramètres de l’espace</sub></td><td width="50%"><img src="docs/recette/captures/09b-jetons.png" alt="Jetons à portées, stockés hachés"><br><sub>Jetons à portées, stockés hachés</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/10-agents.png" alt="Agents MCP et politique de publication"><br><sub>Agents MCP et politique de publication</sub></td><td width="50%"><img src="docs/recette/captures/11-journal.png" alt="Journal d’audit en ajout seul"><br><sub>Journal d’audit en ajout seul</sub></td></tr>
<tr><td width="50%"><img src="docs/recette/captures/01-accueil.png" alt="Accueil"><br><sub>Accueil</sub></td><td width="50%"><img src="docs/recette/captures/12-accueil-sombre.png" alt="Thème sombre de l’administration"><br><sub>Thème sombre de l’administration</sub></td></tr>
</table>


## Démarrage rapide (développement)

Prérequis : Rust stable (≥ 1.88), cible `wasm32-unknown-unknown`, `trunk`, Node.js ≥ 20, Docker.

```powershell
docker compose -f infra/compose.dev.yaml up -d
curl.exe --aws-sigv4 "aws:amz:us-east-1:s3" --user "epiccms-dev:epiccms-dev-secret" -X PUT http://127.0.0.1:9000/epiccms
copy .env.example .env   # puis renseigner EPICCMS_SECRET_KEY (≥ 32 caractères aléatoires)
npm ci; npm run build:bridge
cd crates/admin; trunk build; cd ../..
cargo run -p epiccms-api -- migrate
cargo run -p epiccms-api -- seed-demo     # identifiants générés dans var/demo-credentials.json
cargo run -p epiccms-api -- serve         # http://localhost:8080
node examples/demo-site/server.mjs        # site démo, http://localhost:4000
node examples/demo-ssr/server.mjs         # second client SSR, http://localhost:4100
```

Sans données de démonstration, créer le premier administrateur (aucun mot de passe par défaut) :

```powershell
$env:EPICCMS_ADMIN_PASSWORD = "<mot de passe fort>"; cargo run -p epiccms-api -- create-admin --email admin@exemple.com
```

## Tests

```powershell
cargo test --workspace                                   # unitaires + intégration (PostgreSQL réel)
npx playwright test -c tests/e2e/playwright.config.ts    # recette navigateur (stack démarrée + seed)
# Benchmark Delivery sur base dédiée : voir docs/recette/RAPPORT.md (limites, Redis et peuplement).
```

## Documentation

| Sujet | Document |
|---|---|
| Installation, variables, production Docker Compose | [docs/runbooks/deployment.md](docs/runbooks/deployment.md) |
| Développement local | [docs/runbooks/development.md](docs/runbooks/development.md) |
| Sauvegarde et restauration | [docs/runbooks/backup-restore.md](docs/runbooks/backup-restore.md) |
| Intégrer un site (Delivery, Preview Bridge) | [docs/integration/site.md](docs/integration/site.md) |
| Configurer un agent MCP | [docs/integration/mcp.md](docs/integration/mcp.md) |
| API (OpenAPI 3.1) | [docs/api/openapi.yaml](docs/api/openapi.yaml), servie sur `/api/v1/openapi.yaml` |
| Tests A/B, résultats et cache des sites | [docs/api/experiments.md](docs/api/experiments.md) |
| Richtext (AST) | [docs/api/richtext.md](docs/api/richtext.md) |
| Modèles de pages et duplication d’espaces | [docs/api/templates.md](docs/api/templates.md) |
| Modèle de menaces | [docs/security/threat-model.md](docs/security/threat-model.md) |
| Design system et maquettes | [docs/design/design-system.md](docs/design/design-system.md) |
| Client HTTP indépendant | [examples/integration/fetch-content.sh](examples/integration/fetch-content.sh) |

## Licence

Non déterminée (voir ADR-001 §2) : aucun droit de réutilisation n'est accordé à ce stade.
