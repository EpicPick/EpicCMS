# Design system EpicCMS — « Ink & Iris »

Identité originale, volontairement distincte des CMS existants : rail de navigation encre
(`--ec-ink`), surfaces « papier chaud », accent iris (`--ec-iris-500`) et touche corail
réservée à la marque et aux agents IA.

- Sources : [`crates/admin/style/tokens.css`](../../crates/admin/style/tokens.css) (variables) et
  [`crates/admin/style/app.css`](../../crates/admin/style/app.css) (composants).
- Thèmes : clair par défaut, sombre via `data-theme="dark"` sur `<html>` (préférence système
  suivie au premier chargement, choix mémorisé).
- Typographie : pile système (aucune police distante, pas de requête sortante), mono pour clés
  techniques, chemins et identifiants.
- Grille 4 px, rayons 6/10/14 px, ombres à deux niveaux.
- Accessibilité : focus visible 2 px iris sur tous les éléments interactifs, contrastes AA
  (texte principal ≥ 12:1, texte atténué ≥ 4.5:1 sur surface), `prefers-reduced-motion`
  respecté, états vides et erreurs explicites, raccourcis clavier documentés dans l'éditeur.

## Composants

| Composant | Classes |
|---|---|
| Coque | `.shell`, `.rail`, `.nav-link`, `.topbar`, `.page`, `.page-head` |
| Actions | `.btn`, `.btn-primary`, `.btn-success`, `.btn-danger`, `.btn-ghost`, `.btn-sm`, `.btn-icon` |
| Formulaires | `.field`, `.label`, `.input`, `.select`, `.textarea`, `.check`, `.search`, `.help`, `.error-text` |
| Statuts | `.badge-draft`, `.badge-published`, `.badge-changed`, `.badge-error`, `.badge-info`, `.tag`, `kbd` |
| Conteneurs | `.card`, `.card-head`, `.card-body`, `.stat`, `.table`, `.list`, `.tree` |
| Navigation | `.tabs`, `.tab`, `.segmented` |
| Retours | `.banner-*`, `.toast`, `.dialog`, `.empty`, `.skeleton` |
| Éditeur | `.editor`, `.pane-left`, `.stage`, `.device[data-viewport]`, `.pane-right`, `.resizer`, `.blocks`, `.block-item`, `.save-state.{dirty,saving,error,conflict}` |
| Schémas | `.schema-layout`, `.field-row`, `.ftype.t-*`, `.diff-*` |
| Médias | `.media-layout`, `.media-grid`, `.media-card`, `.dropzone`, `.kv` |

## Maquettes

Maquettes statiques dans [`mockups/`](mockups/) (HTML utilisant le design system réel),
captures dans [`mockups/png/`](mockups/png/) régénérables par `npm run mockups:shoot` :

1. Accueil — `01-accueil`
2. Arbre des contenus — `02-contenus`
3. Éditeur visuel — `03-editeur-visuel`
4. Constructeur de schémas — `04-schema-builder`
5. Médiathèque — `05-medias`

Les données affichées sont fictives (« Atelier Lumen »).
