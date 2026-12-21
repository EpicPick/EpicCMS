# ADR-011 — Blocs réutilisables et construction dans l’aperçu

**Statut :** accepté · 21 décembre 2026 · complète l’ADR-001 (§ preview) et l’ADR-006

## Contexte

Construire une page passait par la liste Structure et des formulaires. Les équipes
veulent composer directement dans la page, réutiliser une section d’une page à l’autre
et modifier un même bloc partout en une fois. L’aperçu est le vrai site du client, dans
un iframe d’une autre origine : l’administration n’a pas accès à son DOM, et les
navigateurs y interdisent le glisser-déposer HTML natif depuis la page parente.

## Décision

1. **Trois façons de réutiliser un bloc.**
   - *Copie* : bloc et contenu, indépendant une fois placé.
   - *Gabarit* : structure et réglages seulement (choix, couleurs, nombres, blocs
     imbriqués). Textes, médias, liens et produits sont retirés à l’enregistrement.
   - *Synchronisé* : une source affichée sur toutes les pages qui l’utilisent.
2. **Copies et gabarits** sont des lignes de `saved_blocks` (migration 0014, RLS), sans
   lien avec les pages déjà créées.
3. **Un bloc synchronisé est un contenu.** Sa source est un contenu global de type
   `shared_block`, dont le `body` tient un seul bloc ; la page contient un bloc
   `synced_block` avec une relation vers elle. Brouillons, révisions immuables, langues,
   circuit de validation, programmation, droits, audit et export s’appliquent sans
   mécanisme parallèle.
4. **La résolution se fait côté serveur** (`epiccms_domain::saved::inline`, appelée par
   `delivery::build_content`). Sites, Shopware et PrestaShop reçoivent le bloc source à la
   place de la référence : aucun rendu à ajouter, rien à déclarer dans `siteBlocks`. Le bloc
   garde l’identifiant de son emplacement ; ses blocs imbriqués reçoivent des identifiants
   dérivés, stables et uniques même si la source est placée deux fois.
5. **Rien ne part en ligne sans publication explicite.** Delivery lit la révision publiée de
   la source. Une page ne peut pas être publiée tant que l’un de ses blocs synchronisés ne
   l’est pas (`unpublished_synced_block`). Publier ou dépublier une source émet aussi un
   `content.published` pour chaque page en ligne concernée, car les caches des boutiques
   sont rangés par page ; `cause.sharedBlock` indique l’origine.
6. **Un seul niveau** : une source ne contient pas d’autre bloc synchronisé.
7. **`synced_block` est accepté dans toute liste de premier niveau**, même si le type de page
   ne le cite pas dans `allow` : aucune nouvelle version des types existants n’est
   nécessaire. L’éditeur vérifie que le bloc source, lui, est autorisé.
8. **L’aperçu signale, l’éditeur décide.** Le pont (0.3) gère le pointeur, la barre d’outils et
   la saisie, puis envoie l’intention. L’éditeur fournit les listes qui acceptent le bloc
   (`drag_targets`), revérifie le dépôt et applique une opération du domaine. Pendant un
   glissement depuis la bibliothèque, il transmet la position du pointeur (`drag_move`).
9. **Texte écrit dans la page** : seulement les champs `text` et `textarea` dont l’élément
   `data-epic-field` affiche exactement la valeur. Le texte riche suit l’[ADR-012](ADR-012-campaigns-forms-reviews.md).
10. **Annuler et rétablir** portent sur la session d’édition. Une annulation enregistrée crée
    une nouvelle révision, comme toute modification.

## Conséquences

- Protocole `epiccms.preview` v1 conservé : les nouveaux messages ne sont échangés que si le
  pont annonce `features: ["editing"]` et si l’éditeur envoie `editing`. Un site avec un
  ancien pont continue de fonctionner ; un clic dans la bibliothèque ajoute le bloc.
- Les noms de champs entre crochets (`[Titre]`) d’un bloc vide n’existent que dans
  l’aperçu d’un site incrémental. Ils ne sont ni enregistrés ni publiés.
- Dépublier une source retire la section de toutes les pages en ligne.
- Dupliquer un espace copie les copies et gabarits ; les blocs synchronisés suivent les
  contenus.
- Le premier bloc synchronisé d’un espace installe `shared_block` et `synced_block` : il
  demande le droit de modifier les composants si le kit ne les a pas déjà apportés.
- Aucune dépendance ajoutée.
