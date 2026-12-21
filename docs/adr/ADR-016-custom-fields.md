# ADR-016 — Champs personnalisés

- Statut : accepté
- Date : 2026-12-21

## Contexte

Les types de champs du CMS ne couvrent pas les besoins propres à un site : carte, configurateur,
liste d’un outil interne. Y ajouter du code dans l’administration briserait son isolement.

## Décision

Un type de champ `custom` porte l’adresse d’une page du site. L’administration l’affiche dans
un cadre et échange la valeur par `postMessage` (protocole `epiccms.field` v1).

- **Aucun framework imposé** : une page web et un module facultatif sans dépendance.
- **Origines** : celles d’aperçu de l’espace, déjà gérées par ses administrateurs et reprises
  dans la CSP. Une personne qui modifie les composants ne peut donc pas afficher un site tiers.
- **Domaine du CMS refusé** : avec `allow-same-origin`, une page de ce domaine agirait au nom de
  la personne connectée. Ailleurs, cet attribut laisse la page utiliser son propre stockage.
- **Aucun jeton** : la page reçoit la valeur, ses réglages et la langue.
- **Même chemin d’écriture** : la valeur passe par l’opération `set_field`, donc par les droits,
  la validation, les révisions et le contrôle de version.
- **Références connues** : `assetId` et `contentId` sont relevés dans la valeur, pour garder
  l’isolation des espaces et la protection contre la suppression.

## Limites

La forme de la valeur n’est pas validée par le CMS. Les origines d’aperçu servent aux deux usages :
autoriser un site pour ses champs l’autorise aussi pour l’aperçu.
