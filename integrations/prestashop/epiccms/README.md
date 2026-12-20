<img src="logo.png" alt="Logo EpicCMS" width="88">

# EpicCMS pour PrestaShop 9

Module PrestaShop 9 qui affiche dans la boutique des contenus gérés dans
[EpicCMS](https://github.com/EpicPick/EpicCMS) : région d’accueil, contenus sous les fiches
produits et les catégories, pages de campagne avec leur SEO. Les produits choisis dans
EpicCMS sont affichés avec les vignettes du thème (prix, disponibilité, bouton d’achat).
EpicCMS ne gère ni panier, ni prix, ni stock.

> Ce dépôt est un miroir en lecture seule du dossier `integrations/prestashop/epiccms` du
> dépôt EpicCMS, où se font les modifications et les tests.

## Installation

Construire le ZIP, puis l’importer dans **Modules → Gestionnaire de modules** :

```powershell
php package.php epiccms.zip
```

Le ZIP ne contient que les fichiers d’exécution : ni `tests/`, ni `package.php`. Ouvrir
ensuite **Configurer** : URL du serveur EpicCMS et URL publique, espace, chemin de la région
d’accueil, jeton de distribution (`content:read`), clé catalogue et secret du webhook.

## Chemins EpicCMS

| Chemin publié | Affichage |
|---|---|
| chemin réglé (par exemple `/collection`) | accueil (`displayHome`) |
| `/prestashop/products/{id}` | sous la fiche produit `{id}` |
| `/prestashop/categories/{id}` | sous la catégorie `{id}` |
| `/campagnes/{slug}` | page `/campagnes/{slug}` de la boutique |

Les contenus publiés sont mis en cache cinq minutes. Le webhook signé
(`index.php?fc=module&module=epiccms&controller=webhook`) vide seulement le contenu publié.
Si EpicCMS ne répond pas, la dernière copie reste servie jusqu’à 24 heures.

## Tests

```powershell
php tests/run.php
```

Ce test vérifie la signature, le cache, le vidage ciblé et la pause après échec contre un
faux Delivery (`php -S`), sans PrestaShop. `tests/smoke.mjs` contrôle une boutique de
démonstration configurée (variables `PRESTA_URL` et `EPIC_CATALOG_KEY`).

Le guide complet se trouve dans le dépôt EpicCMS : `docs/integration/prestashop.md`.
