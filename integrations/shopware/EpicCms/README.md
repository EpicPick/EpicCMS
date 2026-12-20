# EpicCMS pour Shopware 6

Plugin Shopware 6.7 (et 6.6) qui affiche dans la boutique des contenus gérés dans
[EpicCMS](https://github.com/EpicPick/EpicCMS) : pages de campagne, guides, blocs d’accueil.
Les produits choisis dans EpicCMS sont affichés avec les vignettes du thème (prix,
disponibilité, bouton d’achat). EpicCMS ne gère ni panier, ni prix, ni stock.

> Ce dépôt est un miroir en lecture seule du dossier `integrations/shopware/EpicCms` du
> dépôt EpicCMS, où se font les modifications et les tests. Le rendu des régions et ce
> plugin évoluent ensemble.

## Installation

```powershell
# depuis la racine de l'installation Shopware
git clone https://github.com/EpicPick/epiccms-shopware custom/plugins/EpicCms
bin/console plugin:refresh
bin/console plugin:install --activate EpicCms
bin/build-administration.sh
bin/console cache:clear
```

Puis Paramètres → Extensions → EpicCMS : URL du CMS (et URL publique si la boutique le
joint par une adresse interne), espace, jeton de distribution, secret du webhook, durée
du cache et correspondance des langues.
Enregistrer puis cliquer sur **Tester la connexion**. Dans les réglages d’un bloc,
**Éditer dans EpicCMS** ouvre le contenu publié correspondant après le test.

Pour distribuer le plugin, exécuter `php custom/plugins/EpicCms/package.php /tmp/EpicCms.zip`
après la compilation. Préparer un ZIP par branche Shopware : les fichiers compilés
de 6.6 et de 6.7 diffèrent.

## Utilisation

- **Shopping Experiences** : bloc « Région EpicCMS » (catégorie Texte), avec le chemin du
  contenu, par exemple `/promo/noel`.
- **Templates** : `{{ epic_region('/promo/noel') }}`.
- **Pages** : activer la synchronisation puis exécuter `bin/console epiccms:sync-pages`.
  Les publications suivantes conservent leur chemin et leurs métadonnées SEO.
- **Fiches et catégories** : publier à `/shopware/products/{référence-en-slug}` ou
  `/shopware/categories/{id}`. Le bloc « Produits d’une catégorie » affiche jusqu’à
  24 cartes de la boutique. Depuis la fiche dans l’administration Shopware, le
  lien **Éditer dans EpicCMS** ouvre la région publiée si le compte peut lire
  la configuration du plugin.
- **Listes automatiques** : installer les blocs Nouveautés, Promotions et Meilleures
  ventes depuis le kit de démarrage. Les cartes suivent le canal courant.
- **Aperçu** : déclarer `https://votre-boutique/epiccms/preview` dans EpicCMS ; seule
  l’origine du CMS peut l’encadrer, et la page n’est jamais mise en cache.
  Ajouter les autres origines de confiance dans l’espace pour changer de canal
  dans l’éditeur.
- **Webhook** : dans EpicCMS, créer un webhook vers `https://votre-boutique/epiccms/webhook`
  et copier son secret dans la configuration du plugin.

Guide complet, captures et recette : `docs/integration/shopware.md` du dépôt EpicCMS.

## Tests

`tests/storefront.php` utilise les données de démonstration Dockware.
`tests/cache.php` remplace les réglages du plugin : uniquement en CI dans un
conteneur jetable avec `tests/epic-cache.yaml` installé dans `config/packages/`.
`tests/production.php` remplace également la configuration. Il exige une boutique
jetable en production avec cache HTTP et deux domaines (`localhost:8897` en
anglais et `127.0.0.1:8897` en allemand).

```powershell
docker run --rm -v "${PWD}:/p" -w /p php:8.4-cli php tests/run.php
```

## Licence

Propriétaire, usage réservé à EpicPick.
