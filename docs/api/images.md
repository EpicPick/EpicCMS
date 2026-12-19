# Images WebP et AVIF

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
