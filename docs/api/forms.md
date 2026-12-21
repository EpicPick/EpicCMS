# Formulaires

Migration `0016_forms.sql` requise. Réinstallez le kit dans **Composants** pour ajouter les
blocs **Formulaire** et **Champ de formulaire** à un espace existant.

## Côté équipe

Glissez **Formulaire** dans une page, ajoutez ses champs (texte, e-mail, téléphone, texte
long, choix, case à cocher), un accord éventuel et le message affiché après l’envoi, puis
publiez. Les messages arrivent dans **Réponses** : lecture, tri par formulaire, export CSV,
suppression. EpicCMS n’envoie pas d’e-mail ; le webhook `form.submitted` permet de prévenir
votre outil. Il contient des identifiants, jamais les réponses.

Les réponses sont des données personnelles : droit `submissions:read` (propriétaire,
administrateur, publicateur, éditeur), aucune adresse IP enregistrée, exports et suppressions
au journal, effacement après `EPICCMS_FORM_RETENTION_DAYS` jours (365 par défaut).

## Côté site

- **Shopware, PrestaShop et rendu HTML** : rien à faire. L’adresse d’envoi est dans la page
  et `epic-region.js` envoie sans recharger. Sans script, le CMS répond par une page simple.
  Si la boutique impose une CSP, autorisez l’origine du CMS dans `connect-src` et
  `form-action`.
- **Site avec `render-core.js`** : passez `refs.forms = {base, query}` et appelez
  `enhanceForms(racine)` de `<CMS>/sdk/forms.js`. Exemple : `examples/demo-site/app.js`.
- **Votre propre rendu** : `POST /delivery/v1/{space}/forms/{contenu}/{bloc}?locale=fr-FR`,
  sans jeton, en JSON ou en formulaire classique :

```json
{"f_<id du champ>": "Zoé", "consent": "oui", "website": "", "elapsed": "8200"}
```

Réponse `200 {"message": "…"}`, ou `422` avec `errors[].path = "/f_<id>"`. `website` doit
rester vide (piège à robots) et `elapsed` compte les millisecondes depuis l’affichage : en
dessous de 1,5 s, le message est ignoré sans le dire.

Seul un formulaire **publié** reçoit des réponses, vérifiées selon ses champs publiés.
Limites : 10 envois par minute et par adresse, 500 par heure et par espace, 5 000 caractères
par réponse. Pas d’envoi de fichier.

API : `GET /forms`, `GET /forms/submissions?form=`, `PATCH` et `DELETE
/forms/submissions/{id}`, `GET /forms/{bloc}/export`.
