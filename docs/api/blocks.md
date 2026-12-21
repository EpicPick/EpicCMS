# Construire une page et réutiliser des blocs

La migration `0014_saved_blocks.sql` est requise. Choix d’architecture :
[ADR-011](../adr/ADR-011-reusable-blocks.md).

## Construire dans l’aperçu

- **Ajouter** : ouvrez l’onglet **Blocs** à gauche et glissez un bloc dans la page. La ligne
  violette indique où il sera placé. Un clic l’ajoute après le bloc sélectionné. Le bouton
  **+** sous un bloc ouvre la fenêtre d’ajout à cet endroit.
- **Déplacer** : attrapez une section, une carte ou une question dans la page et déposez-la.
  La page défile près des bords. `Échap` annule. La liste **Structure** accepte aussi le
  glisser-déposer, et `Alt+↑` / `Alt+↓` au clavier.
- **Écrire** : cliquez sur un titre ou un texte et tapez. `Entrée` valide un titre, `Échap`
  rétablit le texte. Pour un texte riche, une barre propose gras, italique, intertitre,
  listes et lien. S’il contient un lien interne ou un balisage propre au site, il se
  modifie dans l’inspecteur.
- **Annuler / rétablir** : `Ctrl+Z` et `Ctrl+Maj+Z`, ou les flèches en haut. Dans un champ de
  formulaire, `Ctrl+Z` reste celui du navigateur.

Un nom entre crochets, comme `[Titre]`, signale un texte à écrire. Il n’apparaît que dans
l’aperçu.

## Style d’un bloc

Sélectionnez une section : le panneau **Style** règle le fond, les espaces, l’alignement, la
largeur et le masquage sur mobile ou ordinateur. **Auto** suit le design du site. Delivery
renvoie ces choix dans `style`, à côté de `fields` :

```json
{"background": "soft|accent|dark", "spaceTop": "none|small|large|huge", "spaceBottom": "…",
 "align": "left|center|right", "width": "narrow|wide|full", "hideOn": "mobile|desktop"}
```

`render-core.js` et le rendu HTML ajoutent les classes `s-*` définies dans `blocks.css`. Avec
votre propre rendu, appliquez-les à votre charte ou ignorez-les.

### Adapter une section à l’écran

**Tous** définit la base. Choisissez **Bureau**, **Tablette** ou **Mobile** pour
adapter les espacements, l’alignement, la largeur, la taille du texte et la visibilité.
**Auto** reprend la valeur commune. **Réinitialiser** efface uniquement les réglages
de l’onglet sélectionné. Pour retrouver un bloc masqué, utilisez l’arborescence.

```json
{"spaceTop":"large","tablet":{"spaceTop":"small"},"mobile":{"spaceTop":"none","textSize":"small"}}
```

Les objets `desktop`, `tablet`, `mobile` acceptent `spaceTop`, `spaceBottom`, `align`
et `width` avec les choix ci-dessus, `textSize` (`small`, `medium`, `large`) et
`visibility` (`visible`, `hidden`). La visibilité explicite prévaut sur `hideOn`.
Le site de référence passe du mobile à la tablette au-dessus de 700 px, puis au
bureau au-dessus de 1024 px. Ces seuils restent au choix du site consommateur.

## Mes blocs

Sélectionnez un bloc, puis **Enregistrer ce bloc** (signet). Pour toute la page, utilisez le
signet de la première ligne de **Structure**.

| Mode | Ce qui est gardé | Ensuite |
|---|---|---|
| Copie | Le bloc et son contenu | Chaque page modifie sa copie |
| Gabarit | La structure et les réglages | Chaque page remplit textes, images et liens |
| Synchronisé | Une seule source | Modifiée une fois, elle change partout |

### Blocs synchronisés

1. Enregistrez une section en mode **Synchronisé** : elle est remplacée dans la page par le
   bloc partagé.
2. **Modifier le bloc** ouvre la source. Un bandeau indique les pages concernées.
3. Vos modifications restent en brouillon jusqu’à **Publier**, qui met à jour toutes les
   pages en ligne d’un coup.

Une page n’est publiable que si ses blocs synchronisés le sont déjà. **Détacher** remplace le
bloc par une copie propre à la page. Dépublier la source la retire de toutes les pages.
Chaque langue a sa version ; à défaut, la langue de repli est affichée. Une source ne peut
pas contenir un autre bloc synchronisé, et ne peut pas être supprimée tant qu’une page
l’utilise.

## API Management

Préfixe : `/api/v1/spaces/{space}`.

| Méthode et chemin | Corps ou résultat | Droits |
|---|---|---|
| `GET /saved-blocks?locale=fr-FR` | Copies, gabarits et blocs synchronisés (`published`, `changed`, `pages`) | `content:read` |
| `POST /saved-blocks` | `{"name":"Promo","mode":"copy","blocks":[…]}` ; `mode` : `copy`, `layout`, `synced` | `content:write` |
| `GET /saved-blocks/{id}/usages` | Pages affichant un bloc synchronisé | `content:read` |
| `DELETE /saved-blocks/{id}` | 204 ; 409 si le bloc synchronisé est utilisé | `content:write` |

De 1 à 40 blocs par enregistrement, un seul en mode `synced`, 200 copies et gabarits par
espace. L’identifiant d’un bloc synchronisé est celui de son contenu `shared_block` : il se
modifie et se publie par les routes `/contents/{id}`.

## Côté site

Delivery, le rendu HTML et l’aperçu renvoient le bloc source à la place de `synced_block` :
rien à développer, y compris pour Shopware et PrestaShop. Un webhook `content.published`
part pour chaque page en ligne touchée, avec `cause.sharedBlock`.

Le glisser-déposer et l’écriture dans la page demandent le pont d’aperçu 0.3
(`/sdk/preview-bridge.js` et son module `editing.js`, servis par le CMS). Pour écrire un texte
dans la page, son élément porte `data-epic-field` avec la clé du champ et n’affiche que ce
texte.
