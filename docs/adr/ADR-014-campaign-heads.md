# ADR-014 — Travail en parallèle dans une campagne

Décision : `campaign_items.revision` désigne la révision de travail du couple
contenu/langue. Le brouillon ordinaire reste désigné par `draft_revision_id` et
`content_locales.version`. Les deux numéros peuvent désormais avoir des trous.
L’historique est commun : son premier résultat est la dernière écriture, pas
nécessairement le brouillon. Une restauration ordinaire crée toujours une révision.

`write_revision` calculait le numéro depuis `loc.version + 1`. Sous verrou de
la traduction, toute nouvelle écriture prend le maximum des révisions de cette
traduction dans l’espace, plus un. La création initiale reste à 1. Pour le lot,
verrouiller d’abord la campagne modifiable, puis la traduction et comparer
`expectedVersion` à la révision du lot. Une sauvegarde conserve les relations,
la validation et l’audit, sans modifier le nom, les dates ni l’état du brouillon.

Le circuit de validation suit chaque tête indépendamment. Une modification remet
sa tête en brouillon. La publication vérifie les validations du lot, y compris au
démarrage différé. La référence en ligne à comparer et la révision à restaurer
ont des usages distincts et ne changent pas lors d’une sauvegarde du lot.
