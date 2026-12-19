# Circuits de validation

Appliquer la migration `0005_editorial_workflow.sql`. Dans **Paramètres → Validation**,
un propriétaire ou administrateur peut activer un circuit de 2 à 8 étapes, modifier
les libellés, ajouter ou déplacer les étapes intermédiaires et choisir les rôles
autorisés à entrer dans chaque étape. Par défaut, le circuit est désactivé.

Dans l’éditeur, attendre **Enregistré**, puis passer à l’étape suivante ou revenir
au brouillon. Chaque traduction suit son propre circuit. Une nouvelle révision
repart en brouillon. Seuls les rôles pouvant publier sont éligibles à la dernière
étape. La validation ne publie rien ; les versions publiques restent en ligne.

Modifier le circuit réinitialise les étapes de toutes les traductions. Annuler
les programmations en attente avant de changer la configuration. Avec un circuit
actif, le worker vérifie que la révision programmée est encore courante et validée.
Sinon, la tâche échoue ; retirer la tâche et reprogrammer après validation.

## Management API

Sous `/api/v1/spaces/{space}`, lire `GET /workflow`, puis envoyer `POST /workflow`
avec la version reçue. Exemple de première configuration :

```json
{"version":0,"steps":[
  {"key":"draft","label":"Brouillon","roles":["owner","publisher"]},
  {"key":"review","label":"Relecture","roles":["owner","editor"]},
  {"key":"ready","label":"Prêt à publier","roles":["owner","publisher"]}
]}
```

`steps: []` désactive le circuit. Les clés initiale et finale sont `draft` et
`ready`. Les rôles de `draft` contrôlent le retour manuel en brouillon.

`POST /contents/{id}/transitions` reçoit par exemple :

```json
{"locale":"fr-FR","expectedVersion":2,"workflowVersion":1,"from":"draft","to":"review"}
```

Les écritures exigent une session humaine et `X-CSRF-Token`. Une transition non
autorisée renvoie `403`, un état ou une version obsolète `409`. Une demande de
publication d’agent ne fait pas avancer le circuit. Les événements d’audit sont
`workflow.configured` et `workflow.transitioned`.
