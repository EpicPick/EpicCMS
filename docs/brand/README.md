# Logo EpicCMS

<img src="epiccms-mark.svg" alt="Logo EpicCMS" width="120">

Un E fait de blocs, comme les pages composées dans l’éditeur. Le bloc jaune est en train
d’être posé : c’est le geste d’édition, et le détail qui rend le logo reconnaissable.

## Couleurs

| Rôle | Couleur | Jeton de l’admin |
|---|---|---|
| Fond | `#0B1F3A` | `--ec-logo-night` |
| Blocs | `#3B82F6` | `--ec-logo-block` |
| Cases vides | `#24426B` | `--ec-logo-slot` |
| Bloc en mouvement | `#FACC15` | `--ec-logo-move` |

Dans le nom « EpicCMS », « CMS » peut prendre le bleu des blocs.

## Fichiers

| Fichier | Usage |
|---|---|
| `epiccms-mark.svg` | icône principale (documentation, présentations) |
| `epiccms-mark-light.svg` | sur fond clair |
| `epiccms-mark-black.svg`, `epiccms-mark-white.svg` | une seule couleur : le bloc en mouvement devient un contour |
| `epiccms-favicon.svg` | petites tailles (moins de 48 px) : sans les cases vides |
| `png/` | rendus PNG de 16 à 512 px |

## Où il est utilisé

- Administration : favicon et icône Apple (`crates/admin/assets/`), composant `BrandMark`
  de la barre latérale et de la connexion (`crates/admin/src/ui.rs`).
- Plugin Shopware : `integrations/shopware/EpicCms/src/Resources/config/plugin.png`
  (128 px ; la validation du Store limite l’icône à 10 Ko).
- Module PrestaShop : `integrations/prestashop/epiccms/logo.png` (128 px).
- README du dépôt et des deux miroirs.

## Régénérer

```powershell
node docs/brand/build.mjs
```

Le script écrit les SVG, les rend en PNG avec Chromium (Playwright) et copie les fichiers
aux emplacements ci-dessus. Le composant `BrandMark` reproduit la même grille en Rust :
le modifier aussi si la forme change.

## À ne pas faire

- Ne pas déformer ni tourner le logo, ni changer l’angle du bloc jaune.
- Ne pas remplacer le jaune par une autre couleur sur les supports EpicCMS.
- Ne pas utiliser la version avec cases vides en dessous de 48 px.
