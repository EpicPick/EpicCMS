# PrestaShop 9 et EpicCMS

Le module `integrations/prestashop/epiccms` (version 0.2.0) a été testé sur
PrestaShop 9.0.2 avec le thème Classic. Il fournit la recherche de produits et
catégories, une région sur l’accueil (`displayHome`), des régions sur les fiches
et les catégories, des pages de campagne avec leur SEO, un cache vidé par webhook
signé et un aperçu dans l’éditeur.

![Aperçu de la sélection de saison avec le thème Classic](../recette/captures/41-prestashop-apercu.png)

1. Construire le ZIP avec `php integrations/prestashop/epiccms/package.php epiccms.zip`
   (voir [Distribution](#distribution)). Dans le gestionnaire de modules, importer
   le ZIP et ouvrir **Configurer**.
2. Dans EpicCMS, installer le kit de démarrage et créer un jeton Delivery
   limité à `content:read`. Renseigner dans le module l’origine accessible à
   PHP, l’origine publique d’EpicCMS, le slug de l’espace, le chemin de la
   page (par exemple `/collection`) et le jeton. Utiliser HTTPS sans barre
   finale. Réserver HTTP aux essais locaux.
3. Générer une clé catalogue distincte, par exemple avec `openssl rand -hex 32`.
   La saisir dans le module puis dans **Paramètres → Boutique → PrestaShop**
   avec l’URL canonique de la boutique. Les redirections ne sont pas suivies.
   Une nouvelle clé doit être saisie si l’URL ou la plateforme change.
4. Autoriser l’origine de la boutique dans les paramètres d’aperçu et saisir
   `https://boutique.example/index.php?fc=module&module=epiccms&controller=preview`
   comme URL d’aperçu. Adapter le domaine et le sous-répertoire à l’installation.
5. Créer une page au chemin configuré, dans la langue de la boutique, ajouter
   des produits ou une catégorie, puis publier. L’accueil lit la version publiée.
   Les brouillons sont transmis à l’iframe par le pont d’aperçu.

![Nouveautés et remises sur l’accueil PrestaShop après publication](../recette/captures/43-prestashop-accueil.png)

Les identifiants PrestaShop sont des chaînes décimales positives. Le rendu
préfixe les références par `ps-` pour éviter toute confusion avec Shopware.
Les prix et les liens viennent des miniatures du thème. Les listes automatiques
utilisent les nouveautés, réductions et ventes de PrestaShop. Pour le tri par
ventes d’une catégorie, le module filtre les 100 premières ventes du catalogue.
Sans ventes, cette liste reste vide.

## Fiches, catégories et campagnes

| Chemin publié dans EpicCMS | Affichage dans PrestaShop |
|---|---|
| `/prestashop/products/{id}` | sous la fiche du produit `{id}` (`displayFooterProduct`) |
| `/prestashop/categories/{id}` | sous la liste de la catégorie `{id}` (`displayFooterCategory`) |
| `/campagnes/{slug}` | page `https://boutique.example/campagnes/{slug}` |

`{id}` est l’identifiant numérique PrestaShop, sans préfixe. Les segments d’un
`{slug}` utilisent des minuscules, chiffres, `-` ou `_` (par exemple
`/campagnes/soldes/hiver`). Une page de campagne prend le titre, la description et
la consigne `noindex` du SEO EpicCMS. Sa balise canonique pointe vers l’URL de la
boutique. Un chemin non publié renvoie une erreur 404. Les adresses
`/campagnes/…` exigent les URL simplifiées. Sans elles, utiliser
`index.php?fc=module&module=epiccms&controller=page&slug=…`.

Le module garde un index des pages publiées par langue. Une fiche sans contenu
EpicCMS ne déclenche donc aucun appel à Delivery.

## Cache et webhook

Les fragments publiés et l’index des pages sont gardés cinq minutes dans
`var/cache/<env>/epiccms/`, par boutique, serveur et jeton. Une absence (contenu
non publié) est gardée de la même façon. Les vignettes de produits ne sont jamais
mises en cache : prix et stock restent ceux de la requête.
Si Delivery ne répond pas ou renvoie une erreur 429 ou 5xx, la dernière version
reste servie pendant 24 heures au plus. Sans copie, la région est omise. Après un
tel échec, le module n’appelle plus Delivery pendant 30 secondes : une page attend
au plus un délai réseau (2 secondes) par période de 30 secondes. Un webhook reçu
lève la pause.

Pour une mise à jour immédiate, créer dans **Paramètres → Webhooks** un webhook
vers l’URL indiquée dans la configuration du module :
`https://boutique.example/index.php?fc=module&module=epiccms&controller=webhook`.
Choisir les événements `content.published`, `content.unpublished` et
`content.archived`. Saisir ensuite son secret dans le module. Une requête non
signée, ou signée depuis plus de cinq minutes, reçoit 401. En multiboutique,
déclarer un webhook par boutique, même quand elles partagent un domaine.

Le webhook ne vide que le contenu publié : ses fragments (dans toutes les
langues, retrouvés par identifiant même après un changement de chemin), ceux de
son chemin (y compris une absence mémorisée) et l’index des pages. Le thème
global, un événement sans chemin ou l’enregistrement des réglages vident tout le
cache du module. Un rendu commencé avant la publication n’est jamais conservé,
même s’il se termine après le webhook. Un contenu retiré n’est pas servi comme
copie de secours.

Le module ne crée pas de pages CMS PrestaShop : les campagnes sont servies par
le contrôleur `page`. Protéger les réglages et sauvegardes de la boutique : ils
contiennent les clés du module.

## Mise à jour depuis 0.1.0

Importer le nouveau ZIP. PrestaShop exécute `upgrade/upgrade-0.2.0.php`, qui
inscrit les hooks des fiches, catégories et campagnes. Les réglages sont conservés.
Le secret du webhook reste à saisir.

En multiboutique, l’aperçu propose un sélecteur **Boutique** lorsque plusieurs
origines d’aperçu sont autorisées pour l’URL du module.

### Contrôle sur une boutique de démonstration

Avec des produits actifs et une région publiée contenant des cartes, définir
`PRESTA_URL` (sans barre finale) et `EPIC_CATALOG_KEY` dans l’environnement,
puis lancer `node integrations/prestashop/epiccms/tests/smoke.mjs`. Le test vérifie le refus
sans clé, les recherches, les cartes, la limite de requête et la région publique.
`php integrations/prestashop/epiccms/tests/run.php` vérifie la signature, le cache,
le vidage ciblé et la pause contre un faux Delivery, sans PrestaShop. La CI l’exécute.

## Distribution

`php integrations/prestashop/epiccms/package.php epiccms.zip` produit le ZIP du
gestionnaire de modules, avec les seuls fichiers d’exécution (ni `tests/`, ni
`package.php`). Si le dossier est copié tel quel, `tests/.htaccess` refuse l’accès web
aux tests et les scripts de test refusent de s’exécuter hors de la ligne de commande.

Le module est aussi publié sur le dépôt privé
[EpicPick/epiccms-prestashop](https://github.com/EpicPick/epiccms-prestashop), miroir en
lecture seule mis à jour depuis le dépôt EpicCMS :

```powershell
git subtree split --prefix=integrations/prestashop/epiccms -b prestashop-split
git push https://github.com/EpicPick/epiccms-prestashop.git prestashop-split:main
```

## Tests A/B et formulaires

Les [tests A/B](../api/experiments.md) et les [formulaires](../api/forms.md) placés dans une page
ou une région fonctionnent sans modifier PrestaShop. Les deux versions d’un test sont dans la même
page en cache ; un changement de pourcentage purge seulement les pages concernées, à condition
que le webhook soit configuré. Détails : [et le cache de mon site ?](../api/experiments.md#et-le-cache-de-mon-site-)
