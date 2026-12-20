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
4. Le fragment est mis en cache (`cache.object`, 300 s par défaut). Le webhook signé
   d’EpicCMS vide ce cache et les pages Shopware concernées. Si le CMS ne répond pas,
   la dernière copie valide reste affichée.

## Côté EpicCMS

1. **Paramètres → Boutique** : URL de la boutique et clé d’accès du canal de vente
   (Shopware : Canaux de vente → *canal* → Accès API). La clé n’est plus affichée après
   l’enregistrement. Une boutique locale demande « Autoriser une adresse privée ».

   ![Paramètres → Boutique](../recette/captures/33-epiccms-parametres-boutique.png)
2. **Composants** : installer ou réinstaller le kit de départ pour obtenir les blocs
   « Produits » et « Produit » (dossier Conversion).
3. **Jetons API** : créer un jeton de distribution (`content:read`).
4. **Webhooks** : ajouter `https://votre-boutique/epiccms/webhook` et noter le secret.
5. **Paramètres → Aperçu** : URL d’aperçu de la boutique (par exemple
   `https://votre-boutique/promo/noel`) et son origine.

## Côté Shopware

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
le global `/globals/theme` publié dans EpicCMS ; sinon les blocs gardent le style du kit,
réglable avec les variables CSS posées sur `epic-region` (`--accent`, `--ink`, `--paper`).

**URL publique.** Si la boutique joint le CMS par une adresse interne (conteneur,
réseau privé), indiquer dans « URL du CMS » cette adresse, et dans « URL publique » celle
que voient les navigateurs. La seconde sert au script d’aperçu et à `frame-ancestors`.
En local avec dockware : `http://host.docker.internal:8090` et `http://localhost:8090`.

### Placer une région

- **Shopping Experiences** : bloc « Région EpicCMS » (catégorie Texte), puis indiquer le
  chemin du contenu, par exemple `/promo/noel`. L’URL de la page Shopware est celle de
  Shopware (une landing page `promo/christmas` est servie à `/promo-christmas`) : c’est
  elle qu’il faut déclarer comme URL d’aperçu dans EpicCMS.

  ![Élément « Région EpicCMS » dans les Shopping Experiences](../recette/captures/35-shopware-shopping-experiences.png)
- **Templates du thème** : `{{ epic_region('/promo/noel') }}` ou
  `{{ epic_region('/guides/entretien', { field: 'body', locale: 'de-DE' }) }}`.

### Aperçu dans l’éditeur

Une page ouverte avec `?epic_preview=…` peut être encadrée uniquement par l’origine du CMS
(`frame-ancestors`), n’est jamais mise en cache et porte `X-Robots-Tag: noindex`.
`/sdk/epic-region.js` redessine la région du contenu édité à chaque frappe, sans
recharger la page. Un contenu jamais publié s’affiche aussi : le plugin place une
région vide que l’aperçu remplit. Les vignettes produits restent celles de la dernière
version publiée ; dans un brouillon, le lien de secours est affiché.

![Aperçu dans l’éditeur : la vraie page Shopware, redessinée à chaque frappe](../recette/captures/32-shopware-apercu-editeur.png)

Les produits se choisissent dans l’inspecteur du bloc « Produit » ; la recherche interroge
la boutique (nom ou référence). Les déclinaisons portent souvent le même nom que leur
produit : la référence les distingue.

![Sélecteur de produits de la boutique](../recette/captures/34-epiccms-selecteur-produits.png)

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
(204) et page à jour 5 s après publication malgré un cache de 300 s ; aperçu dans l’éditeur
(pont incrémental, sélection d’un bloc et frappe redessinée dans la racine fantôme).
Scripts de la recette (locaux, `var/p3/`) : `setup.mjs`, `shopware-page.mjs`,
`republish.mjs`, `shots.mjs` (captures 31 à 35).

**Non vérifié** : Shopware 6.6 (seule la syntaxe est commune), le cache HTTP de Shopware
en production (l’image de développement ne met pas les pages en cache), plusieurs langues
et canaux de vente.

## Limites

- Shopware 6.6 et 6.7 ; en 6.7 les pages sont étiquetées par `CacheTagCollector`.
- Les fichiers construits de l’administration (`src/Resources/public/`) ne sont pas
  versionnés : lancer `bin/build-administration.sh` après l’installation.
- Le secret du webhook est global (configuration sans canal de vente).
- Le libellé enregistré avec un produit n’est qu’un secours : le nom affiché vient de
  la boutique.
