# Bibliothèque de composants

EpicCMS fournit un **kit de démarrage** de composants rangés par dossier, dont les blocs « Produits » et « Produit » des boutiques connectées ([ADR-010](../adr/ADR-010-commerce-regions.md)) et les deux composants des [blocs synchronisés](blocks.md). Chaque
espace l'installe en un clic et reçoit sa propre copie, qu'il peut ensuite modifier.
Les choix d'architecture sont décrits dans l'[ADR-005](../adr/ADR-005-component-library.md).

| Dossier | Sections |
|---|---|
| En-têtes | Hero, Hero image à côté, Bandeau de page, Hero vidéo |
| Contenu | Texte, Texte et image, Citation, Bandeau défilant, Chiffres clés, Étapes, Frise chronologique, Colonnes de texte, Encadré |
| Grilles | Grille de cartes, Avantages, Équipe, Témoignages, Logos clients |
| Conversion | Appel à l'action, Tarifs, Comparatif, Coordonnées, Lettre d'information |
| Médias | Média, Galerie, Vidéo, Plan d'accès, Contenu externe |
| Structure | FAQ, Onglets, Accordéon, Tableau, Séparateur |
| Navigation | Fil d'Ariane, Sommaire, Liste de liens, En-tête du site, Pied de page, Thème du site |
| Types de contenu | Page, Article |

Les éléments des sections (carte, question, offre, membre, etc.) sont rangés avec la
section qui les contient.

## Installer le kit

Dans **Composants**, cliquez sur **Installer le kit** (droit sur les schémas).
L'installation peut être relancée sans risque :

- les composants déjà présents sont conservés et rangés dans leur dossier s'ils n'en
  ont pas ;
- les pages existantes acceptent les nouvelles sections : EpicCMS crée une nouvelle
  version compatible du type de contenu.

Le jeu de démonstration (`seed-demo`) installe le kit automatiquement.

## Ranger ses composants

Dans **Composants**, sélectionnez un composant, puis réglez **Dossier**, **Icône** et
**Mots-clés** dans le panneau **Rangement**. Ranger un composant ne crée pas de
nouvelle version de son schéma. Vous pouvez créer autant de dossiers que nécessaire en
tapant un nouveau nom. La recherche porte sur le nom, la clé, le dossier, les mots-clés
et la description, sans tenir compte des accents.

Dans l'éditeur, **+ Bloc** ouvre le sélecteur : choisissez un dossier ou cherchez un
bloc, puis survolez-le pour voir son aperçu rendu par votre site.

## Afficher les blocs sur le site

EpicCMS est headless : c'est le site qui affiche les blocs. Les sites de démonstration
utilisent un moteur commun, `examples/demo-site/render-core.js`, et la feuille
`blocks.css`. Pour démarrer un site client avec toute la bibliothèque :

1. copiez `render-core.js` et `blocks.css` dans le projet ;
2. côté navigateur, transformez l'arbre en DOM (voir `toDom` dans `render.js`) ; côté
   serveur, utilisez `toHtml` (voir `examples/demo-ssr/server.mjs`) ;
3. adaptez les styles à la charte du client.

Un bloc sans fonction de rendu s'affiche comme « Composant inconnu » : un nouveau
composant demande donc aussi une mise à jour du site. Pour l'aperçu dans l'admin, le
site peut fournir un exemple de chaque bloc dans `/epic-components.html` (voir
`epic-components.js`).

## Management API

- `GET /api/v1/spaces/{space}/kits` : kits disponibles, nombre de composants et part
  déjà installée.
- `POST /api/v1/spaces/{space}/kits/{kit}/install` : renvoie `created`, `skipped`,
  `extended` et `templates` (clés des [modèles de pages](templates.md) ajoutés).
- `PATCH /api/v1/spaces/{space}/components/{key}` avec
  `{"category": "Conversion", "icon": "price", "tags": ["prix", "offres"]}`.
- `GET /api/v1/spaces/{space}/components` : chaque composant porte `category`, `icon` et
  `tags`.
