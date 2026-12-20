# PrestaShop 9 et EpicCMS

Le module `integrations/prestashop/epiccms` a été testé sur PrestaShop 9.0.2
avec le thème Classic. Il fournit la recherche de produits et catégories,
une région sur l’accueil (`displayHome`) et un aperçu dans l’éditeur.

![Aperçu de la sélection de saison avec le thème Classic](../recette/captures/41-prestashop-apercu.png)

1. Compresser le dossier `epiccms` avec son nom à la racine du ZIP. Dans le
   gestionnaire de modules, importer le ZIP et ouvrir **Configurer**.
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

Le module n’ajoute pas de synchronisation de pages ni de cache de secours.
Si Delivery est indisponible, la région d’accueil est omise. Protéger les
réglages et sauvegardes de la boutique : ils contiennent les clés du module.

### Contrôle sur une boutique de démonstration

Avec des produits actifs et une région publiée contenant des cartes, définir
`PRESTA_URL` (sans barre finale) et `EPIC_CATALOG_KEY` dans l’environnement,
puis lancer `node integrations/prestashop/test.mjs`. Le test vérifie le refus
sans clé, les recherches, les cartes, la limite de requête et la région publique.
