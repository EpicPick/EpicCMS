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

## Utilisation

- **Shopping Experiences** : bloc « Région EpicCMS » (catégorie Texte), avec le chemin du
  contenu, par exemple `/promo/noel`.
- **Templates** : `{{ epic_region('/promo/noel') }}`.
- **Aperçu** : déclarer l’URL de la page Shopware comme URL d’aperçu dans EpicCMS ; seule
  l’origine du CMS peut l’encadrer, et la page n’est jamais mise en cache.
- **Webhook** : dans EpicCMS, créer un webhook vers `https://votre-boutique/epiccms/webhook`
  et copier son secret dans la configuration du plugin.

Guide complet, captures et recette : `docs/integration/shopware.md` du dépôt EpicCMS.

## Tests

```powershell
docker run --rm -v "${PWD}:/p" -w /p php:8.4-cli php tests/run.php
```

## Licence

Propriétaire, usage réservé à EpicPick.
