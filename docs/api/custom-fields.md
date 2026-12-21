# Champs personnalisés

Un champ `custom` est édité par **une page de votre site**, affichée dans l’inspecteur :
choix sur une carte, note, configurateur, liste venant de votre API… La valeur est du JSON
libre, enregistré dans le brouillon et ses révisions comme n’importe quel champ.

## Créer le champ

**Composants → un composant → Ajouter un champ → `custom`**, puis renseigner :

- **Page d’édition** : un chemin (`/epic-fields/stars.html`), ouvert sur le domaine de l’URL
  d’aperçu de l’espace, ou une URL complète ;
- **Réglages** : du JSON transmis à la page, par exemple `{"max": 5}`.

```json
{"key":"rating","label":"Note","type":"custom","url":"/epic-fields/stars.html","settings":{"max":5}}
```

L’origine de la page doit figurer dans les **origines d’aperçu** de l’espace (Paramètres).
Elle ne peut pas être celle du CMS. Un chemin suit l’espace quand il est dupliqué ou quand
son URL d’aperçu change ; une URL complète reste figée dans la version du composant.

## Écrire la page

Le module `/sdk/field.js`, servi par le CMS et sans dépendance, gère l’échange :

```js
const { connectField } = await import('https://cms.exemple.fr/sdk/field.js');
const field = await connectField({
  cms: 'https://cms.exemple.fr',
  onValue: (value) => afficher(value), // annuler, rétablir…
});
afficher(field.value);              // null si le champ est vide
// field.settings, field.locale, field.readonly, field.key, field.label
field.set({ stars: 4 });            // enregistre ; null vide le champ
```

La hauteur du cadre suit celle de la page, entre 40 et 800 px. Respecter `readonly` : le CMS
ignore de toute façon les changements d’une personne sans droit d’écriture. La page doit
autoriser le CMS à l’afficher (`Content-Security-Policy: frame-ancestors https://cms.exemple.fr`).

Exemple complet : [note en étoiles](../../examples/demo-site/epic-fields/stars.js).

## Lire la valeur

Delivery et l’aperçu renvoient le JSON tel quel ; les types TypeScript le déclarent `unknown`.
Le kit de démarrage n’affiche pas ces champs : le rendu appartient au site. **Une valeur est
une donnée non fiable** : l’afficher comme du texte, jamais comme du HTML.

Les clés `assetId` et `contentId` contenant un UUID sont réservées aux médias et contenus de
l’espace : ils sont vérifiés à l’enregistrement, protégés de la suppression et fournis dans
`references`. Nommer autrement les identifiants d’un autre système.

## Limites

- 32 Kio par valeur, et autant pour les réglages.
- Le CMS vérifie la taille et les références, pas la forme : c’est le rôle de la page et du site.
- Un texte placé dans la valeur n’est pas proposé à la traduction par l’assistant.
- L’import Storyblok ignore toujours les plugins de champ, avec un avertissement.

## Protocole `epiccms.field` v1

Messages `postMessage` : `{"protocol":"epiccms.field","version":1,"type":…,"payload":…}`.

| Sens | Type | Contenu |
|---|---|---|
| page → CMS | `ready` | — |
| CMS → page | `init` | `value`, `settings`, `key`, `label`, `locale`, `readonly` |
| CMS → page | `value` | `value`, changée hors de la page |
| page → CMS | `change` | `value` |
| page → CMS | `resize` | `height` en pixels |

Chaque côté vérifie l’origine et la fenêtre émettrice. Aucun jeton n’est transmis. Décision :
[ADR-016](../adr/ADR-016-custom-fields.md).
