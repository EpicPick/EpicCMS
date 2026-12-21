# Shopware 6 — régions EpicCMS

Le plugin `integrations/shopware/EpicCms` affiche dans une boutique Shopware 6.7 (ou 6.6) des
contenus publiés dans EpicCMS : pages de campagne, guides, blocs d’accueil. Les
produits choisis dans EpicCMS sont affichés avec les vignettes du thème de la boutique
(prix, disponibilité, bouton d’achat). Décision : [ADR-010](../adr/ADR-010-commerce-regions.md).

![Page de campagne Shopware 6.7 : hero et texte rendus par EpicCMS, vignettes produits du thème](../recette/captures/31-shopware-region-boutique.png)

EpicCMS ne gère ni panier, ni prix, ni stock : il ne stocke que la référence du produit.

Le code vit dans `integrations/shopware/EpicCms` ; un miroir privé installable seul est
publié sur [EpicPick/epiccms-shopware](https://github.com/EpicPick/epiccms-shopware).
Pour le mettre à jour après une modification du dossier :

```powershell
git subtree split --prefix=integrations/shopware/EpicCms -b shopware-split
git push https://github.com/EpicPick/epiccms-shopware.git shopware-split:main
git branch -D shopware-split
```

## Fonctionnement

1. Shopware demande au CMS, côté serveur, le fragment HTML d’un contenu publié
   (`GET /delivery/v1/{space}/render?slug=…`, jeton de distribution).
2. Le fragment est un élément `<epic-region>` avec une racine fantôme déclarative : les
   styles de la boutique et ceux du kit ne se mélangent pas.
3. Chaque bloc « Produit » contient un emplacement (`slot`). Le plugin y place la vignette
   `@Storefront/storefront/component/product/card/box.html.twig` du produit, chargée
   dans le canal de vente courant. Un produit inactif ou absent du canal garde le lien
   de secours du CMS.
4. Le fragment est mis en cache (`cache.object`, 300 s par défaut) par canal et URL de
   rendu, langue comprise. Les fragments et pages portent des étiquettes par identifiant
   et par chemin. Le webhook signé invalide aussi les absences mémorisées à la première
   publication. Le thème global et les événements sans chemin entraînent une purge
   générale des régions. En cas de panne, la dernière copie reste disponible après
   expiration, sauf si le webhook l’a invalidée. La liste des fiches et catégories
   publiées garde aussi sa dernière copie.
5. Après un échec (réseau, délai dépassé, HTTP 429 ou 5xx), le plugin n’appelle plus
   ce serveur EpicCMS pendant 30 secondes et sert directement les dernières copies.
   Une page attend donc au plus un délai réseau par période de 30 secondes, et non un
   par fragment expiré. Un webhook signé reçu lève la pause. Les réponses 4xx ne
   déclenchent pas de pause.

## Côté EpicCMS

1. **Paramètres → Boutique** : URL de la boutique et clé d’accès du canal de vente
   (Shopware : Canaux de vente → *canal* → Accès API). La clé n’est plus affichée après
   l’enregistrement. Une boutique locale demande « Autoriser une adresse privée ».

   ![Paramètres → Boutique](../recette/captures/33-epiccms-parametres-boutique.png)
2. **Composants** : installer ou réinstaller le kit de départ pour obtenir les blocs
   « Produits », « Produit » et « Produits d’une catégorie ».
3. **Jetons API** : créer un jeton de distribution (`content:read`).
4. **Webhooks** : ajouter `https://votre-boutique/epiccms/webhook` pour
   `content.published`, `content.unpublished` et `content.archived`. Copier le secret
   dans la configuration du canal du domaine destinataire.
5. **Paramètres → Aperçu** : déclarer `https://votre-boutique/epiccms/preview` et
   l’origine de la boutique. La politique de sécurité de l’administration autorise
   les images provenant des origines d’aperçu déclarées. Si les vignettes passent par
   un CDN distinct, elles peuvent être bloquées.

## Côté Shopware

Avec un ZIP, choisir celui de sa branche Shopware (6.6 ou 6.7), puis importer
`EpicCms.zip` dans **Extensions → Mes extensions**, installer et activer. Les deux
versions compilent l’administration différemment. Pour installer depuis les sources :

```powershell
# depuis la racine de l'installation Shopware
Copy-Item -Recurse <EpicCMS>\integrations\shopware\EpicCms custom\plugins\EpicCms
bin/console plugin:refresh
bin/console plugin:install --activate EpicCms
bin/build-administration.sh
bin/console cache:clear
```

Paramètres → Extensions → EpicCMS : URL du CMS, URL publique du CMS (facultative, voir
ci-dessous), espace, jeton de distribution, secret du webhook, durée du cache et correspondance des langues (`de-DE=de-DE`, une par ligne ;
par défaut la langue du domaine de la boutique). « Appliquer le thème du site » utilise
le global `/globals/theme` publié dans EpicCMS ; sinon la région reprend la police,
les couleurs et les arrondis de la boutique.

Enregistrer, puis cliquer sur **Tester la connexion**. Le serveur lit une page de la
liste Delivery avec les réglages enregistrés. En cas de succès, **Éditer dans EpicCMS**
ouvre l’espace. Dans les réglages d’un bloc, le même test recherche le chemin publié et
ouvre directement son éditeur. L’utilisateur doit avoir accès à l’espace EpicCMS.

**URL publique.** Si la boutique joint le CMS par une adresse interne (conteneur,
réseau privé), indiquer dans « URL du CMS » cette adresse, et dans « URL publique » celle
que voient les navigateurs. La seconde sert au script d’aperçu et à `frame-ancestors`.
En local avec dockware : `http://host.docker.internal:8090` et `http://localhost:8090`.

### Synchroniser des pages

Activer **Pages → Créer une landing page pour chaque page publiée dans EpicCMS** sur
le canal concerné. Le type par défaut est `page`. Pour limiter la synchronisation
aux campagnes, saisir `/promo` comme préfixe. L’accueil `/`, les chemins `/globals/`
et `/shopware/` sont exclus. Lancer `bin/console epiccms:sync-pages` pour reprendre
l’existant. La tâche horaire nécessite le planificateur et le consommateur Shopware.

La publication de `/promo/favourites` crée une page au même chemin, avec ses
métadonnées SEO. Le retrait désactive la page. Les domaines du canal déterminent
les langues à synchroniser. La tâche s’interrompt avant toute désactivation si la
liste Delivery est incomplète. Le modèle de mise en page synchronisé est verrouillé :
modifier le contenu dans EpicCMS.

![Page synchronisée avec quatre cartes du catalogue](../recette/captures/36-shopware-landing.png)

### Placer une région

- **Shopping Experiences** : bloc « Région EpicCMS » (catégorie Texte), puis indiquer le
  chemin du contenu, par exemple `/promo/noel`. L’URL de la page Shopware est celle de
  Shopware (une landing page `promo/christmas` est servie à `/promo-christmas`) : c’est
  une autre URL d’aperçu possible pour cette intégration manuelle.
- **Fiche produit** : publier un contenu à `/shopware/products/swdemo10001` pour la
  référence `SWDEMO10001`. Utiliser la référence en minuscules, avec des tirets entre
  les mots. L’aperçu universel ouvre la fiche correspondante.
- **Catégorie** : publier à `/shopware/categories/{id}` avec l’identifiant Shopware
  de 32 caractères hexadécimaux. Sans contenu, la page conserve son rendu habituel.
- **Templates du thème** : `{{ epic_region('/promo/noel') }}` ou
  `{{ epic_region('/guides/entretien', { field: 'body', locale: 'de-DE' }) }}`.

![Guide d’entretien sur la fiche produit](../recette/captures/37-shopware-fiche.png)
![Bandeau éditorial sur la catégorie](../recette/captures/38-shopware-categorie.png)

![Élément « Région EpicCMS » dans les Shopping Experiences](../recette/captures/35-shopware-shopping-experiences.png)

### Aperçu dans l’éditeur

Une page ouverte avec `?epic_preview=…` peut être encadrée uniquement par l’origine du CMS
(`frame-ancestors`), n’est jamais mise en cache et porte `X-Robots-Tag: noindex`.
`/sdk/epic-region.js` redessine la région du contenu édité à chaque frappe, sans
recharger la page. Un contenu jamais publié s’affiche aussi : le plugin place une
région vide que l’aperçu remplit. Après chaque rendu, l’aperçu demande au thème les
cartes à jour via `POST /epiccms/boxes`. Seuls les identifiants, les emplacements et
les paramètres de tri et de quantité sont transmis. Si la boutique ne répond pas,
le lien de secours reste visible.

![Aperçu dans l’éditeur : la vraie page Shopware, redessinée à chaque frappe](../recette/captures/32-shopware-apercu-editeur.png)

Les produits se choisissent dans l’inspecteur du bloc « Produit » ; la recherche interroge
la boutique (nom ou référence). La liste affiche la vignette, le prix et le stock
disponibles. Les déclinaisons trouvées sont regroupées par parent ; leur nombre
correspond aux résultats reçus. Epic peut utiliser `search_products` dans l’espace
connecté, avec les droits de l’utilisateur.

![Sélecteur de produits de la boutique](../recette/captures/34-epiccms-selecteur-produits.png)

Dans **Produits d’une catégorie**, chercher la catégorie par nom et vérifier son
chemin. Choisir entre 1 et 24 produits et un tri : meilleures ventes, nouveautés,
prix croissant ou décroissant, ou nom. La grille se remplit à partir du canal actif.

![Recherche de catégorie](../recette/captures/40-epiccms-selecteur-categorie.png)
![Cartes Shopware dans l’aperçu du bloc catégorie](../recette/captures/39-shopware-apercu-categorie.png)

## Vérifications

- `crates/api/tests/commerce.rs` : connexion de la boutique (droits, SSRF, clé jamais
  renvoyée ni journalisée, Store API simulée), validation des références produits,
  rendu HTML (brouillon jamais rendu, ETag/304, isolation des espaces, thème).
- `crates/delivery/tests/golden.rs` : rendu Rust identique à `render-core.js`.
- `tests/e2e/regions.spec.ts` : isolation des styles, vignette projetée dans son
  emplacement, aperçu incrémental et sélection d’un bloc dans la racine fantôme.
- `integrations/shopware/EpicCms/tests/run.php` : emplacements produits, chemins, URL de
  rendu, signature du webhook.

**Recette Shopware 6.7.2.2 — 20 décembre 2026** (image `dockware/dev:6.7.2.2`, EpicCMS sur
une base isolée) : installation et activation du plugin, services et route du webhook
enregistrés, administration construite par `bin/build-administration.sh` (Vite) ; élément
et réglages dans les Shopping Experiences ; landing page rendue avec trois vignettes du
thème (prix et bouton d’achat) ; recherche réelle dans la Store API ; webhook signé accepté
(204) ; aperçu dans l’éditeur
(pont incrémental, sélection d’un bloc et frappe redessinée dans la racine fantôme).
Scripts de la recette (locaux, `var/p3/`) : `setup.mjs`, `shopware-page.mjs`,
`republish.mjs`, `shots.mjs`, `sync-e2e.mjs`, `shop-regions.mjs`, `catalog.mjs`,
`accept.mjs` (captures 31 à 40). Vérifications complémentaires : SEO, création et
retrait d’une page, régions de fiche et catégorie, sélecteurs, quatre cartes de
catégorie dans l’aperçu et boutons d’administration Shopware.

**Dockware 6.6.10.0 et 6.7.2.2** : `.github/workflows/shopware.yml` installe le plugin,
vérifie les routes et les cinq tris, teste l’invalidation ciblée par webhook avec
un serveur Delivery simulé, construit l’administration et produit un ZIP par version.
Le cache de développement par défaut est limité à la requête ; les tests utilisent
`tests/epic-cache.yaml` dans des conteneurs jetables. **Ne jamais exécuter
`tests/cache.php` sur une boutique existante** : il remplace la configuration.

**Complément 6.7.2.2** : avec le cache HTTP en mode production, deux domaines
(`localhost:8897` en anglais, `127.0.0.1:8897` en allemand) servent deux pages.
Après expiration des fragments, le webhook renouvelle `/a` sur les deux canaux
et `/b` reste en cache. En simulant une panne de Delivery sur une requête d’aperçu,
le plugin sert la dernière copie puis récupère le nouveau contenu au rétablissement.
`EPIC_DISPOSABLE_SHOP=1 php custom/plugins/EpicCms/tests/production.php` remplace
la configuration : utiliser exclusivement une installation jetable avec ces domaines.
Le ZIP a passé `unzip -t` et `shopware-cli extension validate --store-compliance`
en local. Aucune soumission au Store. Cette recette complémentaire concerne la 6.7.

## Composer une campagne

Réinstaller le kit de démarrage pour ajouter **Nouveautés**, **Promotions** et
**Meilleures ventes**. Chaque bloc accepte un titre et 1 à 24 produits. Shopware
trie par date de création, remise ou ventes et vérifie le prix barré calculé
pour les promotions. Une liste sans résultat ne contient aucune carte.
Epic peut rechercher les catégories (`search_categories`) et les produits puis
proposer une page à relire. Les références restent liées à la boutique.

Sur les fiches produit et catégorie de l’administration Shopware, le lien d’édition
apparaît si la région est publiée et si le compte a accès à la configuration.
Pour comparer des canaux, définir l’URL d’aperçu sur `/epiccms/preview` et
autoriser uniquement les origines de confiance de ces boutiques dans l’espace.
Le sélecteur **Canal de vente** ouvre une nouvelle session sur le domaine choisi.
La langue du document suit l’éditeur ; le domaine détermine la langue du thème
et des cartes. Les canaux partageant une même origine ne sont pas distingués.

Pour rejouer le test Playwright de changement de langue (`commerce.spec.ts`),
définir `EPICCMS_TEST_SHOP_SPACE` (slug), `EPICCMS_TEST_SHOP_CONTENT`
(UUID d’une page en `en-GB` avec traduction `de-DE`) et `EPICCMS_TEST_SHOP_CHANNEL`
(origine autorisée du second canal, en allemand). Le test requiert le pont
incrémental sur les deux domaines. Il vérifie que le canal reste sélectionné
et que la traduction reçoit une nouvelle session.

## Limites

- Les étiquettes HTTP sont émises via `AddCacheTagEvent` sur les deux versions.
- Les fichiers construits de l’administration (`src/Resources/public/`) ne sont pas
  versionnés : lancer `bin/build-administration.sh` après l’installation.
- Le libellé enregistré avec un produit n’est qu’un secours : le nom affiché vient de
  la boutique.

## Tests A/B et formulaires

Les [tests A/B](../api/experiments.md) et les [formulaires](../api/forms.md) placés dans une page
ou une région fonctionnent sans modifier Shopware. Les deux versions d’un test sont dans la même
page en cache ; un changement de pourcentage purge seulement les pages concernées, à condition
que le webhook soit configuré. Détails : [et le cache de mon site ?](../api/experiments.md#et-le-cache-de-mon-site-)
