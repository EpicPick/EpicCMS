# Images

## Cadrage et point d’intérêt

Quand un site recadre une photo, le **point d’intérêt** indique ce qui doit rester visible.
Le fichier original et ses variantes ne sont jamais modifiés.

- **Médias** : cliquer sur l’image (ou placer le point avec les flèches), puis
  **Enregistrer**. Le réglage vaut partout où l’image est utilisée.
- **Dans une page** : **Cadrer** choisit un format (16:9, 3:2, 4:3, 1:1, 4:5, 3:4 ou
  « Selon le site ») et, au besoin, un autre point d’intérêt pour ce seul emplacement.

Il n’y a pas de découpe libre ni de zoom : le format et le point suffisent à cadrer.
Les réglages d’une page suivent ses révisions ; celui du média est commun et immédiat.
Une boutique qui garde ses pages en cache l’affiche à leur prochain rafraîchissement.

### Côté site

`references.assets[id].focus` contient `{"x":0.2,"y":0.75}` : des fractions de la largeur
et de la hauteur, de 0 à 1. Sans réglage, `focus` est absent et le centre s’applique.
La valeur du champ peut porter son propre `focus`, prioritaire, et un `ratio` :

```json
{"assetId":"…","alt":"Établi","ratio":"16:9","focus":{"x":0.2,"y":0.75}}
```

Le rendu HTML d’EpicCMS, Shopware, PrestaShop et le site de démonstration les appliquent
(par pas de 5 %). Dans un autre site :

```js
const focus = value.focus ?? asset.focus ?? { x: 0.5, y: 0.5 };
img.style.objectFit = 'cover';
img.style.objectPosition = `${focus.x * 100}% ${focus.y * 100}%`;
if (value.ratio) img.style.aspectRatio = value.ratio.replace(':', ' / ');
```

`PATCH /api/v1/spaces/{space}/assets/{id}` accepte `focus` ; `null` revient au centre.
Migration `0024_asset_focus.sql`. Décision : [ADR-015](../adr/ADR-015-image-framing.md).

## Formats WebP et AVIF

Dans **Médias**, sélectionner un JPEG ou un PNG. La rubrique **Formats optimisés**
affiche la taille et les dimensions de chaque fichier généré. Cliquer sur un format
pour l’ouvrir dans un nouvel onglet. Le fichier original reste accessible pendant
la conversion. Le panneau se met à jour pendant une minute ; le rouvrir si la file
de traitement est longue.

## Utiliser les variantes

Les objets de `references.assets` dans Delivery et Preview exposent le fichier
original et un tableau `variants`. Chaque entrée contient `url`, `mime`, `size`
(octets), `width` et `height` (pixels). Le tableau peut être vide. Le champ
`variantsPending` est disponible dans Management pour suivre le traitement.

Utiliser les URL fournies, y compris pour la prévisualisation signée. Les routes
de lecture du fichier acceptent `?format=avif` ou `?format=webp`. Sans paramètre,
elles renvoient l’original. Si le format demandé n’est pas encore prêt, la réponse
est `404`. Chaque fichier possède son propre ETag dans Delivery et les mêmes
conditions d’accès que l’original.

Le [site de démonstration](../../examples/demo-site/render.js) propose les variantes
plus légères que l’original, par taille croissante, dans un élément `picture`.
Le navigateur utilise le premier format pris en charge ou le `img` d’origine.
Les autres sites peuvent adopter ce comportement sans changer de framework.

## Traitement

- Migration `0003_image_variants.sql` et worker intégré ou `epiccms worker`.
  Les JPEG et PNG existants éligibles sont repris automatiquement.
- JPEG et PNG statiques uniquement. Les animations, fichiers non décodables et
  images dépassant les limites conservent leur original. Limites de conversion :
  32 Mio en entrée, 24 millions de pixels, 96 Mio de pixels décodés, budget du
  décodeur de 128 Mio. Ce budget ne plafonne pas la mémoire totale du processus.
- Orientation corrigée avant redimensionnement, proportions conservées, sans
  agrandissement. `EPICCMS_IMAGE_MAX_SIDE` limite le grand côté à 1 600 px par
  défaut (valeur bornée entre 1 et 2 048). La configuration s’applique aux
  prochaines conversions ; les fichiers déjà générés restent inchangés.
- Un traitement à la fois par worker. WebP sans perte et AVIF qualité 75.
  Les fichiers dérivés consomment du stockage supplémentaire, même si le site
  préfère l’original. Après une interruption ou une panne de stockage, la tâche
  redevient disponible dix minutes après sa réservation.
- `asset.ready` indique la disponibilité de l’original. `asset.variants_ready`
  signale la disponibilité des variantes et l’invalidation du cache Delivery.
