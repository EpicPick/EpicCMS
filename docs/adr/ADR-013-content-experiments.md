# ADR-013 — Tests A/B sur le contenu

**Statut :** accepté · 21 décembre 2026 · complète les ADR-010, 011 et 012

## Décision

1. **Les variantes sont du contenu**, dans un bloc `experiment` (listes `a` et `b`, un bloc
   chacune). Brouillons, révisions, langues, validation et publication s’appliquent. Comme un
   bloc synchronisé, il est accepté au premier niveau de toute page ; il ne contient pas
   d’autre test.
2. **La répartition et l’état sont hors du document** (`experiments`). Les changer agit
   aussitôt, sans publier un brouillon en cours. La génération Delivery est incrémentée et un
   `content.published` part pour chaque page concernée (`cause.experiment`).
3. **Delivery résout les tests qui ne tournent pas** en une seule variante. Un site ne voit le
   bloc `experiment` que s’il doit partager les visiteurs.
4. **Le choix se fait dans le navigateur.** Un choix côté serveur demanderait une page par
   variante, donc des caches Shopware et PrestaShop séparés. Le visiteur retient un nombre de
   0 à 100, comparé au pourcentage : son affectation est stable quand la part change.
5. **Identité** : l’identifiant du bloc source. Un test dans un bloc synchronisé reste donc le
   même sur toutes les pages.
6. **Mesure** : totaux par jour, variante et période. Une période change avec la répartition.
   Les écarts sont calculés par période puis combinés, sinon un changement de part suffirait à
   créer un faux gagnant.
7. **Règle de décision prudente** : les résultats sont consultés chaque jour, ce qui multiplie
   les fausses alertes avec un seuil usuel de 95 %. Le seuil est à 99 %, avec sept jours, 100
   visiteurs par variante et 25 résultats au minimum. « Pas de différence » n’est annoncé
   qu’avec assez de visiteurs pour voir un gain de 20 %.
8. **Epic** crée des variantes et propose lancement, pause, répartition et gagnant. L’action
   s’exécute avec les droits de la personne qui applique. L’état `collecting` lui interdit
   d’annoncer un gagnant.

## Conséquences

- Les robots déclarés et les navigateurs sans stockage ne sont pas comptés.
- Un test change ce que voient les moteurs de recherche seulement à sa fin : sans script, A
  est affichée.
- Panier et chiffre d’affaires : le modèle compte des montants (objectif `order`), mais aucun
  plugin ne les envoie. À décider avec la question du consentement en boutique.
- Aucune dépendance ajoutée.
