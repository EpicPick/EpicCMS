# ADR-010 — Régions EpicCMS dans les boutiques (rendu HTML, Shopware, produits)

**Statut :** accepté · 20 décembre 2026 · complète l’ADR-001 (§ périmètre, § rendu)

## Contexte

Les agences veulent éditer avec EpicCMS les pages éditoriales des boutiques qu’elles
maintiennent : accueil, pages de campagne, guides, blocs de fiches catégorie. La
première plateforme visée est **Shopware 6**. L’ADR-001 exclut le e-commerce et laisse
au site consommateur la responsabilité du rendu HTML. Deux écarts sont nécessaires :

1. réécrire les 57 composants du kit en Twig pour chaque plateforme coûte cher et
   dérive vite ;
2. une page de boutique doit pouvoir montrer des produits du catalogue.

## Décision

1. **Périmètre inchangé : aucun e-commerce dans EpicCMS.** Panier, prix, stock, commandes
   et clients restent dans la boutique. EpicCMS ne stocke d’un produit que sa
   référence (`provider`, identifiant) et un libellé de secours saisi à la sélection.
2. **Rendu HTML optionnel des contenus publiés (U1).**
   `GET /delivery/v1/{space}/render?slug=…` renvoie un fragment HTML du champ `body`
   d’un contenu publié, avec le thème publié `/globals/theme` si demandé. Les mêmes
   règles que la Delivery API s’appliquent : jeton de distribution, brouillons jamais
   lus, ETag/304, cache public court. Le rendu JSON reste la référence : un site peut
   toujours ignorer ce fragment.
3. **Un seul comportement de rendu, deux implémentations vérifiées.** Le rendu serveur
   (`crates/delivery/src/render.rs`) reproduit `examples/demo-site/render-core.js` et
   `theme.js`. Des fichiers de référence (`crates/delivery/tests/golden/`) sont générés
   par le JS et comparés à la sortie Rust : toute divergence fait échouer la CI.
   Pas de moteur JavaScript embarqué (taille, surface d’attaque).
4. **Isolation par Declarative Shadow DOM.** Le fragment est un élément
   `<epic-region>` contenant `<template shadowrootmode="open">` : les styles de la
   boutique (Bootstrap pour Shopware) n’atteignent pas les blocs, et ceux du kit
   n’atteignent pas la boutique. La feuille `/sdk/epic-region.css` est servie par le
   CMS. Les variables CSS (`--accent`, `--ink`…) posées sur `epic-region` par la
   boutique restent prioritaires. `shadow=0` rend un fragment simple pour un site
   qui veut ses propres styles.
5. **Produits par slots.** Un bloc `product_item` rend un `<slot name="product-{bloc}">`
   dont le contenu de secours est un lien vers la fiche avec le libellé enregistré. Le
   plugin de la boutique insère dans le DOM clair de `<epic-region>` sa propre vignette
   produit (prix, disponibilité, bouton d’achat) avec `slot="product-{bloc}"` : elle
   garde les styles et scripts de la boutique et reste à jour.
6. **Connecteur Shopware par espace (U4).** Un espace peut déclarer une boutique :
   URL de la boutique et clé d’accès du canal de vente (Store API). Cette clé est
   publique par conception (utilisée par les vitrines headless dans le navigateur) ;
   elle n’est néanmoins jamais renvoyée par l’API (écriture seule) ni
   journalisée. La recherche de produits passe par le CMS
   (`GET /api/v1/spaces/{space}/commerce/products?q=`), avec la même garde SSRF que
   les webhooks (réseaux privés refusés sauf autorisation explicite d’une personne
   ayant `members:write`). Le CMS n’interroge jamais la boutique au rendu.
   Le trait `CommerceProvider` n’est pas créé tant qu’une seule plateforme existe.
7. **Nouveau type de champ `product`.** Valeur `{ "provider": "shopware", "id": "<32
   hex>", "label": "…" }`, validée par le domaine, typée dans les types TypeScript
   générés. Deux composants rejoignent le kit : `products` (section) et `product_item`.
8. **Plugin Shopware (U3), client de confort.** `integrations/shopware/EpicCms`
   (PHP 8.2+, Shopware 6.6 et 6.7, recette sur 6.7) : configuration (URL du CMS, espace, jeton de distribution,
   correspondance des langues), fonction Twig `epic_region(path)`, élément de mise en
   page « Région EpicCMS » pour les Shopping Experiences, remplacement des slots
   produits par la vignette du thème, cache vidé par webhook signé et aperçu dans
   l’éditeur. Le jeton de distribution reste côté serveur.
9. **Aperçu.** `/sdk/epic-region.js` charge le pont d’aperçu dans l’iframe de l’éditeur
   et redessine la région du contenu édité dans sa racine fantôme. Le pont cherche les
   blocs dans les racines fantômes ouvertes des `epic-region`.

## Conséquences

- La CI génère les fichiers de référence depuis le JS et vérifie le rendu Rust.
- Ajouter un composant au kit impose son rendu JS **et** Rust.
- Les moteurs de recherche indexent le contenu des racines fantômes après rendu ; un
  site qui ne veut pas dépendre de ce rendu utilise `shadow=0`.
- Le module PrestaShop 9 réutilise U1 et le même service de recherche. Ses références
  `product` et `category` utilisent `provider: "prestashop"` et un entier positif
  sur 32 bits écrit sans zéro initial. Le préfixe `ps-` distingue les attributs de
  rendu des identifiants Shopware. Seule la boutique produit les cartes des listes
  dynamiques, y compris lors des mises à jour d’aperçu.
- Module 0.2.0 : chemins réservés `/prestashop/products/{id}`,
  `/prestashop/categories/{id}` et `/campagnes/{slug}`. Les campagnes sont servies par
  un contrôleur du module, sans page CMS PrestaShop. Fragments et index des pages sont
  mis en cache avec des clés d’invalidation (identifiant, chemin, index) ; le webhook
  signé pose une marque horodatée par clé, comparée à l’heure de début du chargement, et
  ne change de génération que pour le thème global. Après un échec, pause de 30 s comme
  dans le plugin Shopware. Les vignettes ne sont jamais mises en cache.

## Points à surveiller

- Navigateurs sans Declarative Shadow DOM (antérieurs à 2024) : le contenu s’affiche
  sans styles du kit. `epic-region.js` attache alors la racine fantôme.
- Libellé de produit figé à la sélection : le plugin affiche toujours les données
  actuelles du catalogue ; le lien de secours peut afficher un ancien nom.
