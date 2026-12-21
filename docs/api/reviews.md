# Relecture client et contrôle avant publication

## Lien de relecture

Migration `0017_client_reviews.sql` et URL d’aperçu requises.

Dans l’éditeur, **Relecture → Créer le lien** donne une adresse à envoyer à votre client. Il
ouvre le brouillon sur le vrai site, sans compte, clique sur une section pour la commenter,
puis **valide** ou **demande des modifications**. Ses remarques apparaissent dans
**Relecture**, avec un accès à la section et un bouton **Traité**.

- L’avis porte sur la version lue. Si la page change, il est marqué « version précédente ».
- Valider ne publie rien.
- L’adresse n’est affichée qu’une fois : le jeton est stocké haché. En cas de perte, créez un
  autre lien. **Supprimer** coupe l’accès et efface les commentaires.
- Le lien ne donne accès qu’à cette page, dans cette langue, de 1 à 90 jours. Toute personne
  qui le possède peut l’utiliser.
- Le webhook `review.updated` signale un commentaire ou un avis.

## Contrôle

Le bouton **Contrôle** de l’éditeur compte les problèmes du brouillon enregistré.

| | Exemples |
|---|---|
| **À corriger** : empêche la publication | Champ obligatoire vide, bloc synchronisé non publié, bloc absent du site |
| **Conseil** | Lien vers une page absente ou hors ligne, adresse `localhost`, image sans description, produit Shopware retiré de la vente, faux texte, titre ou description SEO vide ou trop long |

**Voir** sélectionne le bloc. **Demander à Epic de corriger** prépare la demande dans son
panneau, sans l’envoyer.

Les liens vers d’autres sites ne sont pas visités. Avec une boutique connectée, les adresses
internes inconnues d’EpicCMS ne sont pas signalées : la boutique a ses propres pages. Les
produits PrestaShop ne sont pas vérifiés.

API : `GET /api/v1/spaces/{space}/contents/{id}/checks?locale=`.
