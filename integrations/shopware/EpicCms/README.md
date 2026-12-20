<img src="src/Resources/config/plugin.png" alt="Logo EpicCMS" width="88">

# EpicCMS pour Shopware 6

**Des contenus éditoriaux gérés dans [EpicCMS](https://github.com/EpicPick/EpicCMS),
affichés dans votre boutique Shopware, avec les vraies cartes produits du thème.**

| Version du plugin | Shopware | PHP |
|---|---|---|
| 0.2.0 | 6.6 (testé sur 6.6.10.0) et 6.7 (testé sur 6.7.2.2) | 8.2 ou plus |

![Bloc EpicCMS sur l’accueil d’une boutique Shopware : bandeau de campagne et trois produits du catalogue](docs/boutique-accueil.png)

L’équipe éditoriale écrit dans EpicCMS : campagnes, guides, bandeaux, FAQ, sélections de
produits. Le plugin affiche ces contenus dans la boutique, rendus côté serveur et donc
indexables. Les produits choisis dans EpicCMS sont affichés avec les vignettes du thème
Shopware : prix, disponibilité et bouton d’achat restent ceux de la boutique.
**EpicCMS ne gère ni panier, ni prix, ni stock.**

> Ce dépôt est un miroir en lecture seule du dossier `integrations/shopware/EpicCms` du
> dépôt EpicCMS, où se font les modifications et les tests.

## Sommaire

1. [Ce que fait le plugin](#ce-que-fait-le-plugin)
2. [Comment ça marche](#comment-ça-marche)
3. [Installation](#installation)
4. [Configuration en 6 étapes](#configuration-en-6-étapes)
5. [Afficher des contenus dans la boutique](#afficher-des-contenus-dans-la-boutique)
6. [Choisir des produits dans EpicCMS](#choisir-des-produits-dans-epiccms)
7. [Aperçu en direct dans l’éditeur](#aperçu-en-direct-dans-léditeur)
8. [Cache et publication](#cache-et-publication)
9. [Dépannage](#dépannage)
10. [Distribution et tests](#distribution-et-tests)

## Ce que fait le plugin

| Fonction | Où | Comment |
|---|---|---|
| Bloc dans les Shopping Experiences | n’importe quelle page CMS | bloc « Région EpicCMS » + chemin du contenu |
| Landing pages synchronisées | une page Shopware par page EpicCMS | même chemin, titre et description SEO |
| Contenu sous une fiche produit | fiche du produit | publier à `/shopware/products/{référence}` |
| Contenu sur une catégorie | page de la catégorie | publier à `/shopware/categories/{id}` |
| Fonction Twig | templates du thème | `{{ epic_region('/chemin') }}` |
| Produits du catalogue | dans les contenus | cartes du thème, listes automatiques |
| Aperçu en direct | éditeur EpicCMS | la vraie page Shopware, mise à jour à chaque frappe |
| Cache et webhook | serveur | mise à jour immédiate à la publication, copie de secours en panne |

## Comment ça marche

```mermaid
flowchart LR
    V["Visiteur"] --> P["Page de la boutique"]
    subgraph Shopware
        P -->|"1. fragment en cache ?"| C[("Cache")]
        P -->|"3. cartes produits"| T["Thème Shopware"]
        W["/epiccms/webhook"] -->|"vide le cache ciblé"| C
    end
    subgraph EpicCMS
        E["Éditeur"] -->|publie| D[("API Delivery")]
        D -->|"webhook signé"| W
    end
    P -->|"2. sinon, rendu HTML"| D
```

1. Le visiteur ouvre une page qui contient une région EpicCMS.
2. Le plugin sert le fragment HTML depuis son cache, ou le demande à l’API Delivery
   d’EpicCMS (contenu **publié** uniquement, jamais de brouillon).
3. Il place dans le fragment les cartes produits du thème, calculées pour le canal et le
   client de la requête.
4. À chaque publication, EpicCMS envoie un webhook signé. Le plugin vide le cache des
   seules pages concernées.

Le contenu est inséré dans une racine fantôme (`<epic-region>`) : les styles d’EpicCMS et
ceux de la boutique ne se mélangent pas. Sans thème EpicCMS, la région reprend la police,
les couleurs et les arrondis de la boutique.

## Installation

### Depuis un ZIP (recommandé)

Prendre le ZIP de **votre** branche Shopware (`EpicCms-0.2.0-sw6.6.zip` ou
`…-sw6.7.zip`) : l’administration compilée diffère entre 6.6 et 6.7. Dans Shopware :
**Extensions → Mes extensions → Charger une extension**, puis **Installer** et **Activer**.

### Depuis les sources

```powershell
# depuis la racine de l'installation Shopware
git clone https://github.com/EpicPick/epiccms-shopware custom/plugins/EpicCms
bin/console plugin:refresh
bin/console plugin:install --activate EpicCms
bin/build-administration.sh
bin/console cache:clear
```

## Configuration en 6 étapes

Il faut un espace EpicCMS et un compte qui peut en gérer les paramètres. Toutes les
étapes EpicCMS se font dans **Paramètres** de l’espace.

### 1. EpicCMS : créer un jeton de distribution

**Jetons API → Nouveau jeton**, type *delivery*, droit « lecture publiée »
(`content:read`). Copier le jeton : il n’est affiché qu’une fois.

![Jeton de distribution dans EpicCMS](docs/epiccms-jeton.png)

### 2. EpicCMS : créer le webhook

**Webhooks** : nom `Shopware`, URL `https://votre-boutique/epiccms/webhook`, événements
`content.published`, `content.unpublished` et `content.archived`. Copier le secret
affiché à la création.

![Webhook vers la boutique dans EpicCMS](docs/epiccms-webhook.png)

### 3. EpicCMS : déclarer l’aperçu

**Aperçu** : URL d’aperçu `https://votre-boutique/epiccms/preview` et origine
`https://votre-boutique`. Pour plusieurs canaux de vente (un domaine par langue, par
exemple), ajouter chaque origine sur sa propre ligne : l’éditeur proposera de changer de
canal.

![URL d’aperçu et origines autorisées dans EpicCMS](docs/epiccms-apercu.png)

### 4. EpicCMS : connecter le catalogue

**Boutique** : plateforme Shopware, URL de la boutique et clé d’accès du canal de vente
(dans Shopware : **Canaux de vente → votre canal → Accès API**). Elle sert à chercher les
produits et catégories dans l’éditeur. Pour une boutique locale ou sur un réseau interne,
cocher « Autoriser une adresse privée ».

![Connexion du catalogue Shopware dans EpicCMS](docs/epiccms-boutique.png)

Dans **Composants**, installer le kit de départ pour obtenir les blocs « Produits »,
« Produit », « Produits d’une catégorie » et les listes automatiques.

### 5. Shopware : régler le plugin

**Extensions → Mes extensions → EpicCMS → Configurer.** Les réglages peuvent différer
par canal de vente (sélecteur en haut).

![Configuration du plugin EpicCMS dans l’administration Shopware](docs/configuration.png)

| Réglage | Valeur |
|---|---|
| URL d’EpicCMS | adresse que **le serveur Shopware** utilise pour joindre EpicCMS |
| URL publique d’EpicCMS | adresse vue **par les navigateurs**, si elle diffère (conteneur, réseau privé) ; sert à l’aperçu et aux liens d’édition |
| Espace | identifiant de l’espace EpicCMS (par exemple `boutique`) |
| Jeton de distribution | le jeton de l’étape 1 |
| Secret du webhook | le secret de l’étape 2 |
| Appliquer le thème du site | utilise le thème publié dans EpicCMS au lieu de celui de la boutique |
| Durée du cache | en secondes, 300 par défaut ; 0 désactive le cache |
| Langues | correspondance `boutique=EpicCMS`, une par ligne (`de-DE=de-DE`) ; par défaut, la langue du domaine |
| Pages | crée une landing page pour chaque page EpicCMS publiée ; préfixe facultatif (`/promo`) et type de contenu (`page`) |

En local avec Dockware : URL d’EpicCMS `http://host.docker.internal:8090` et URL publique
`http://localhost:8090`.

### 6. Vérifier

Enregistrer, puis cliquer sur **Tester la connexion**. « Connected » confirme le jeton et
l’espace ; **Éditer dans EpicCMS** ouvre l’espace. Pour reprendre les pages déjà
publiées, lancer une fois :

```powershell
bin/console epiccms:sync-pages
```

## Afficher des contenus dans la boutique

### Bloc des Shopping Experiences

Dans une mise en page, ajouter le bloc **Région EpicCMS** (catégorie *Texte*) et saisir
le chemin du contenu, par exemple `/promo/christmas`. **Test connection** vérifie que le
chemin est publié, et **Edit in EpicCMS** ouvre directement son éditeur.

![Élément « Région EpicCMS » dans les Shopping Experiences](docs/shopping-experiences.png)

### Landing pages synchronisées

Avec **Pages** activé, chaque page EpicCMS publiée devient une landing page Shopware **au
même chemin**, avec son titre et sa description SEO. Une dépublication la désactive.
L’accueil `/` et les chemins `/globals/` et `/shopware/` ne sont jamais synchronisés.
Une tâche horaire rattrape un webhook manqué (planificateur et consommateur Shopware
requis). La mise en page générée est verrouillée : on modifie le contenu dans EpicCMS.

![Landing page synchronisée avec quatre cartes du catalogue](docs/landing-page.png)

### Fiches produits et catégories

| Publier dans EpicCMS au chemin | Pour afficher le contenu |
|---|---|
| `/shopware/products/swdemo10001` | sous la fiche du produit de référence `SWDEMO10001` |
| `/shopware/categories/{id}` | sur la catégorie d’identifiant `{id}` (32 caractères hexadécimaux) |

La référence s’écrit en minuscules, avec des tirets à la place des autres caractères
(`SW-10007.1` → `sw-10007-1`). Sans contenu publié, la page garde son rendu habituel :
le plugin consulte la liste des chemins publiés, gardée en cache, et n’appelle pas
EpicCMS pour cette page. Dans l’administration Shopware, la fiche produit et la catégorie
ont un lien **Éditer dans EpicCMS** (pour les comptes qui peuvent lire la configuration
du plugin).

![Guide d’entretien et FAQ sous une fiche produit](docs/fiche-produit.png)

![Bandeau éditorial sur une catégorie](docs/categorie.png)

### Templates du thème

```twig
{{ epic_region('/promo/noel') }}
{{ epic_region('/guides/entretien', { field: 'body', locale: 'de-DE' }) }}
```

## Choisir des produits dans EpicCMS

Dans l’éditeur, les blocs « Produit » et « Produits d’une catégorie » ouvrent une
recherche dans le catalogue de la boutique (étape 4). Seul l’identifiant est enregistré
dans EpicCMS : prix, stock et nom affichés viennent toujours de Shopware.

![Recherche de produits du catalogue Shopware dans l’éditeur EpicCMS](docs/selecteur-produits.png)

- **Produits d’une catégorie** : jusqu’à 24 cartes, triées par meilleures ventes,
  nouveautés, prix croissant ou décroissant, ou nom.
- **Listes automatiques** : Nouveautés, Promotions et Meilleures ventes du canal courant.

## Aperçu en direct dans l’éditeur

L’éditeur EpicCMS affiche la vraie page Shopware et la redessine à chaque frappe, sans
recharger. Un contenu jamais publié s’affiche aussi. La page d’aperçu ne peut être
encadrée que par EpicCMS, n’est jamais mise en cache et porte `X-Robots-Tag: noindex`.

![Aperçu dans l’éditeur : la vraie page Shopware, redessinée à chaque frappe](docs/apercu-editeur.png)

![Aperçu d’une catégorie avec ses cartes produits](docs/apercu-categorie.png)

## Cache et publication

Deux niveaux de cache évitent d’appeler EpicCMS à chaque visite :

1. **Cache HTTP de Shopware** : la page entière. Tant qu’elle est en cache, ni le plugin
   ni EpicCMS ne sont appelés.
2. **Cache des fragments** : chaque région, 300 secondes par défaut, par canal et par
   langue. Une absence de contenu est aussi mémorisée.

Chaque fragment et chaque page porte des étiquettes : identifiant du contenu et chemin.
À la publication :

```mermaid
sequenceDiagram
    participant E as EpicCMS
    participant S as Plugin Shopware
    participant C as Caches (fragments + HTTP)
    E->>S: webhook signé (contenu, chemin)
    S->>S: vérifie la signature (sinon 401)
    S->>C: vide les étiquettes du contenu et du chemin
    S->>S: met à jour la landing page (titre, SEO, désactivation)
    Note over C: les autres pages restent en cache
```

- Par **identifiant** : une page qui change de chemin est quand même vidée.
- Par **chemin** : la première publication à un chemin remplace l’absence mémorisée.
- Le **thème global** (`/globals/theme`) vide toutes les régions.
- Sans webhook, le contenu se met à jour à l’expiration du cache.

**Si EpicCMS tombe**, la dernière copie de chaque région reste servie. Après un échec
(réseau, délai dépassé, HTTP 429 ou 5xx), le plugin n’appelle plus EpicCMS pendant
30 secondes : les pages ne restent pas bloquées. Le webhook suivant lève cette pause.

## Dépannage

| Symptôme | Cause probable |
|---|---|
| « Tester la connexion » échoue | URL d’EpicCMS injoignable **depuis le serveur** Shopware, jeton révoqué ou mauvais espace |
| La région n’apparaît pas | contenu non publié, chemin différent (majuscules, tirets), ou langue sans correspondance dans « Langues » |
| Les modifications mettent 5 minutes à apparaître | webhook absent ou en échec : voir **Webhooks → Livraisons** dans EpicCMS |
| Le webhook reçoit 401 | secret différent entre EpicCMS et le plugin, ou horloges décalées de plus de 5 minutes |
| L’aperçu reste vide ou est refusé | URL d’aperçu ou origine absente dans EpicCMS, ou URL publique d’EpicCMS manquante dans le plugin |
| Les landing pages ne se créent pas | option **Pages** désactivée sur ce canal, chemin hors du préfixe, ou planificateur arrêté |
| Pas de produits dans la recherche de l’éditeur | clé d’accès du canal absente ou invalide dans EpicCMS (étape 4) |

## Distribution et tests

Construire un ZIP après la compilation de l’administration, **un par branche Shopware** :

```powershell
php custom/plugins/EpicCms/package.php /tmp/EpicCms.zip
```

Tests sans Shopware :

```powershell
docker run --rm -v "${PWD}:/p" -w /p php:8.4-cli php tests/run.php
```

Les autres tests demandent une boutique Dockware **jetable** :

- `tests/storefront.php` utilise les données de démonstration ;
- `tests/cache.php` **remplace les réglages du plugin** : cache ciblé, panne et pause.
  Installer d’abord `tests/epic-cache.yaml` dans `config/packages/` ;
- `tests/production.php` **remplace aussi la configuration** : cache HTTP de production
  et deux domaines (`localhost:8897` en anglais, `127.0.0.1:8897` en allemand).

Le guide complet et la recette se trouvent dans le dépôt EpicCMS :
`docs/integration/shopware.md`.

## Licence

Propriétaire, usage réservé à EpicPick.
