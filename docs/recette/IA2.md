# IA2 — du brief aux brouillons personnalisés

**Recette réussie le 20 décembre 2026** avec Claude Code, sur la démo locale
(`5e99763`, série `mxvyhat9`). Après l’essai interrompu par le quota, les deux
briefs ont produit quatre pages chacun et passé la grille dès le premier tour.
Les brouillons ont été relus après application et après retouche, sans publication.

| Scénario | Premier aperçu | Tour complet | Corrections | Retouche (premier aperçu / total) | Grille avant et après |
|---|---:|---:|---:|---:|---:|
| Maison Ferrand, modèle vitrine | 43,6 s | 81,5 s | 0 | 13,1 s / 34,2 s | 16/16 |
| Clinique des Tilleuls, duplication | 46,8 s | 59,3 s | 0 | 9,0 s / 17,2 s | 19/19 |

Une seule exécution complète, résultats locaux dans `var/ia2-phase4/ia2-results.json`.
Chaque brief a appliqué sept actions. Chaque retouche a rencontré un refus d’outil
avant de produire un plan applicable (deux actions puis une). Aucun marqueur du
modèle ou du précédent client recherché par la grille ne subsiste.

La vérification du rendu Chromium des brouillons confirme le bandeau clair et
le fond `#FCFAF6` de Maison Ferrand. Pour la clinique, le thème passe de `subtle`
à `none` et de `aurora` à `none`. Deux écarts observés pendant cette recette
ont été corrigés séparément : le plan de retouche affichait l’ancien thème et
le bandeau défilant restait animé. Après correction CSS, Chromium compte zéro
animation sur l’accueil de la clinique. Les temps ci-dessus précèdent ces correctifs.

## Reproduire

Sur une instance de démo isolée, démarrer `epiccms serve` avec
`EPICCMS_ASSISTANT=claude-code` et `EPICCMS_REVIEW_BROWSER` pointant sur Chrome,
Edge ou Chromium. Après réinitialisation du quota :

```sh
node tests/recette/ia2.mjs var/demo-credentials.json var/ia2
```

Le script crée un espace « Site vitrine » pour Maison Ferrand, puis duplique ses
brouillons pour la Clinique vétérinaire des Tilleuls. Il active Epic sur ces seuls
espaces et applique les plans sans publier. Chaque brief est évalué sur `plan.site`
ou `plan.preview`. Après chaque application, le script relit les brouillons pour
inclure les pages inchangées lors des corrections (trois maximum) et de la retouche
client. Il contrôle les coordonnées, services, nom, diversité des blocs, marqueurs
de prix ou témoignage et traces du modèle ou du précédent client.

Le premier aperçu correspond au premier événement SSE `site` depuis le départ du
tour. Les captures sont comptées séparément. Vérifier les deux grilles avant et
après retouche dans `var/ia2/ia2-results.json` ainsi que le rendu des changements
visuels : la grille textuelle ne mesure pas la luminosité ou les animations.
Les fichiers intermédiaires restent locaux.
