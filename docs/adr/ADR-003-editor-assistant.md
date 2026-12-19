# ADR-003 — Assistant IA dans l'éditeur (F1)

- Statut : accepté pour F1 ; le choix d'un fournisseur réel reste ouvert
- Date : 2026-12-19
- Contexte : priorité P0 de la [roadmap](../../ROADMAP.md#p0--ia-dans-léditeur).
  L'[ADR-001 §7](ADR-001-EpicCMS.md#7-serveur-mcp-natif) exclut toute clé obligatoire et
  tout appel externe par défaut.

## Décision

1. **Port fournisseur.** `epiccms_application::assistant::AssistantProvider` est un trait
   avec deux implémentations : `SimulatedProvider`, locale et déterministe, et les
   fournisseurs de test. Un fournisseur réel s'ajoutera derrière ce port, sans toucher au
   domaine ni aux routes. Le trait renvoie un futur boxé de la bibliothèque standard, ce
   qui évite d'ajouter une dépendance.
2. **Désactivé par défaut.** `EPICCMS_ASSISTANT=off` (valeur par défaut) : aucun
   fournisseur, la route répond 503 et l'éditeur masque le panneau. `simulated` active le
   fournisseur local, sans aucun réseau. Aucune clé n'est lue.
3. **Contexte minimal.** Seuls l'instruction (500 caractères au plus), la locale, les consignes
   éditoriales de l'espace, le nom du composant et les champs `text` et `textarea` du bloc sélectionné sont transmis, avec
   20 000 caractères au plus. Les autres blocs, les médias, les relations, les métadonnées
   et les secrets ne sortent jamais. Les champs richtext sont exclus de F1.
4. **Réponse non fiable.** La réponse est une donnée. Le domaine (`domain::assistant`)
   n'accepte que des chaînes, uniquement sur les champs proposés, sans caractères de
   contrôle et dans les longueurs du schéma. Il en tire une seule opération
   `update_block`. Aucun ajout de champ, de bloc ni de structure n'est possible.
5. **Proposer n'écrit rien.** La proposition est un `dry_run` de `save_revision` : mêmes
   droits, même validation de schéma et de références, même contrôle de version.
6. **Accepter = une révision ordinaire.** Le client envoie les opérations à
   `POST …/revisions` avec `expectedVersion = baseVersion`. Une modification concurrente
   donne 409. L'acceptation réinitialise le circuit de validation et ne publie jamais.
   Le message de révision commence par « Assistant IA : ».
7. **Réservé aux personnes.** Il faut une session utilisateur avec `content:write`. Les
   jetons API et MCP reçoivent 403 : les agents externes pilotent déjà leur propre modèle,
   et les coûts restent liés à des personnes identifiées.
8. **Audit.** Chaque appel au fournisseur crée un événement `assistant.proposed`. Il
   contient la locale, le bloc, la version, le fournisseur, le résultat
   (`proposal`, `refused` ou `invalid`), l'instruction et les champs modifiés, mais pas
   le texte proposé. Les erreurs du fournisseur sont journalisées sans le contenu
   éditorial et renvoyées au client sous un message générique.

## Reste à décider avant un fournisseur réel

- Le mode de connexion : API hébergée, modèle auto-hébergé ou passerelle de l'agence.
  Il faut aussi fixer où la clé est stockée (variable d'environnement, jamais en base ni
  dans le build).
- L'accord par espace : quels espaces ou clients autorisent la sortie de leurs textes.
- Les limites de coût : quotas par utilisateur et par espace, suivi de la consommation.
