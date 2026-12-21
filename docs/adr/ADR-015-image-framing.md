# ADR-015 — Cadrage des images

- Statut : accepté
- Date : 2026-12-21

## Décision

Le cadrage est une donnée, pas un nouveau fichier. Un média porte un point d’intérêt
(`assets.focus`) ; chaque usage peut le remplacer et choisir un format dans une liste fermée.
Le site applique ces valeurs avec `aspect-ratio`, `object-fit` et `object-position`.

## Raisons

- Le CMS reste headless : le site connaît la taille de l’emplacement, pas le CMS.
- Aucun stockage ni calcul en plus, aucune route de découpe à protéger contre les abus.
- Le réglage d’une page suit ses révisions, ses campagnes et son annulation.

Le rendu HTML traduit les valeurs en classes (`crop-16x9`, `fx-20`, `fy-75`) : aucun attribut
`style` ne vient du contenu, y compris sous une CSP stricte. D’où le pas de 5 %.

## Limites

Pas de découpe libre ni de zoom. Le navigateur télécharge l’image entière. Les données
`focus` d’une autre forme, acceptées sans contrôle auparavant, sont désormais refusées à
l’enregistrement.
