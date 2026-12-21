# Programmer une publication

Pour plusieurs contenus à la fois, avec une date de fin, voir les [campagnes](campaigns.md).

Dans l’éditeur, choisir la langue, attendre **Enregistré**, puis cliquer sur
**Programmer**. Saisir une date future dans le fuseau du navigateur et confirmer.
Le bouton **Programmée** permet de vérifier la révision, la langue et l’heure,
ou d’annuler. Pour changer la date ou la révision, annuler puis programmer à nouveau.

La programmation conserve la révision désignée. Si la révision 7 est programmée,
les modifications enregistrées dans la révision 8 restent privées. Une publication
ou dépublication manuelle réussie annule la programmation de la langue concernée.
L’archivage du contenu retire toutes ses programmations.

Avec un [circuit de validation](workflow.md) actif, la révision programmée doit
rester courante et validée dans cette langue jusqu’à l’exécution. Une nouvelle
révision rend la programmation précédente inéligible.

Dans la Delivery API, `name` reprend le titre de la traduction publiée ou son
chemin en l’absence de titre. Le nom interne de l’éditeur peut suivre un brouillon
plus récent. La nouvelle version utilise des clés de cache Redis distinctes ;
purger les caches HTTP externes lors de la mise à jour.

## Management API

Session humaine disposant de `content:publish`, avec `X-CSRF-Token` pour les écritures.
Chemins relatifs à `/api/v1/spaces/{space}/contents/{id}` :

- `POST /schedule` avec `{"locale":"fr-FR","revision":7,"publishAt":"2030-05-10T09:00:00+02:00"}` :
  `201`, tâche avec `id`, `locale`, `revision`, `publishAt` en UTC et `failure` initialement nul.
  La révision doit être le brouillon courant publiable. Une version obsolète ou une
  programmation existante entraîne un `409` ; une date passée ou un contenu incomplet, un `422`.
- `GET /schedule?locale=fr-FR` : `200`, tâche ou `null`.
- `DELETE /schedule/{job}?locale=fr-FR` : `204`. L’identifiant protège une nouvelle
  programmation contre une annulation depuis un onglet obsolète.

Sans `locale`, la langue par défaut de l’espace s’applique. Les jetons API et MCP ne
permettent pas de programmer une publication.

## Exploitation

Appliquer la migration `0002_publication_schedule.sql` avec `epiccms migrate` si les
migrations automatiques sont désactivées. Exécuter le worker intégré ou `epiccms worker`.
L’échéance indique le premier instant possible de publication. Après une interruption,
le worker reprend les tâches échues. Il recontrôle le compte, ses droits et la validité
de la révision. En cas de refus, la tâche reste visible en échec : corriger la cause,
retirer la tâche et reprogrammer. Une erreur serveur laisse la tâche en attente.
Une publication réussie utilise les mêmes webhooks et la même invalidation de cache
qu’une publication immédiate.
