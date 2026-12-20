# IA2 — du brief aux brouillons personnalisés

**Recette incomplète au 20 décembre 2026.** Sur le plan conservé du premier essai
Maison Ferrand, les 4 pages de `plan.preview` passent les 15 contrôles de la
proposition. La relecture des 4 brouillons via l’API confirme les 15 contrôles et
ne détecte aucun des trois marqueurs du modèle. Ces vérifications du premier
essai ne couvrent ni les retouches ni la duplication.
La nouvelle exécution a reçu HTTP 503 « Quota Claude Code atteint » dès le premier
brief. Aucun temps ni nombre de corrections validé pour le parcours complet.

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
