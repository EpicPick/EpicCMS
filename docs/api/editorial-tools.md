# Rôles sur mesure et recherche globale

## Donner des droits à une équipe

Après migration `0023`, ouvrez **Paramètres → Membres → Nouveau rôle**. Choisissez
un nom unique dans l’espace, puis les droits. Pour un rédacteur, cochez la lecture
des contenus, la modification des brouillons et l’aperçu. Ajoutez la lecture des médias
s’il doit choisir des images. Pour attribuer ce rôle, cliquez sur **Modifier** sur la
ligne du membre, sélectionnez le rôle et cliquez sur **Ajouter ou modifier**.

La lecture de l’espace et des schémas est incluse. Les droits d’administration et
de gestion des membres restent réservés aux rôles intégrés. Le circuit de validation
applique les étapes de `publisher` si la publication est autorisée, celles de `editor`
si seule la modification est autorisée et celles de `viewer` sinon. Les droits sont
communs à toutes les pages de l’espace. Rechargez l’administration pour actualiser les
boutons après un changement de droits. Le serveur les relit à chaque requête.

Sous `/api/v1/spaces/{space}`, `members:write` autorise `GET /roles`, `POST /roles`
et `DELETE /roles/{id}`. Exemple de création :

```json
{"name":"Rédaction","scopes":["content:read","content:write","preview:read","assets:read"]}
```

Pour modifier le rôle, renvoyez son `id` et sa `version` avec le nom et les droits.
Une version périmée ou la suppression d’un rôle attribué produit un conflit (409).
`POST /members` accepte le nom dans `role` avec l’adresse `email` d’un compte existant.
Le renommage conserve les affectations.

## Retrouver un élément

Dans la navigation, cliquez sur **Rechercher** ou utilisez **Ctrl K** (**⌘ K** sur Mac).
Saisissez 2 à 100 caractères. La recherche ignore la casse, conserve les accents et
traite les caractères `%` et `_` littéralement. Un clic sur un contenu ouvre sa
traduction et sélectionne le bloc correspondant quand il est identifié. Depuis
l’éditeur, le raccourci ouvre la recherche et les résultats s’ouvrent dans un autre
onglet pour garder le travail en cours.

`GET /api/v1/spaces/{space}/search?q=…` renvoie jusqu’à 25 contenus et 10 résultats
de chaque autre catégorie. `content:read` couvre les brouillons, les campagnes en
préparation et les blocs enregistrés ; `assets:read` les fichiers prêts et leurs
textes alternatifs ; `schemas:read` les composants actifs. Les blocs enregistrés
se retrouvent dans **Mes blocs** dans la bibliothèque de l’éditeur. Les anciennes
révisions et les réponses aux formulaires sont exclues.
