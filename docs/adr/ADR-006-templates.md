# ADR-006 — Modèles et duplication d’espaces

**Statut :** accepté · 19 décembre 2026

## Contexte

Une équipe souhaite réutiliser une composition de blocs et démarrer un projet
client en conservant les choix éditoriaux d’un espace de référence.

## Décision

Un modèle de page est un instantané de document validé, associé à un espace et à
une clé unique dans cet espace. Le domaine renouvelle les identifiants des blocs
à l’instanciation. Le kit, l’éditeur et Epic partagent les règles de validation.
Les modèles restent privés. Les propositions d’Epic suivent le circuit de revue
de l’[ADR-004](ADR-004-epic-chat-cli.md).

Le marqueur `spaces.is_template` organise la liste des sources. La duplication
reste réservée aux administrateurs d’instance. Le service crée un espace dans
la même organisation, copie une liste explicite de réglages et réutilise
l’échange ZIP. Pour une cible neuve, il rejoue les versions de schémas puis crée
les contenus et leurs langues avant d’écrire les documents. La correspondance
des identifiants est ainsi disponible même pour les références circulaires.
Les modèles sont revalidés dans la cible après réécriture des références.

Trois compositions de projet intégrées fonctionnent sur une instance vide.
Elles référencent les clés du kit `starter`. Le catalogue et le service de
création lisent la même définition ; les pages sont créées par `contents::create`.
Le rendu indicatif utilise les fonctions du site de démonstration, compilées
avec l’administration. Une liste fermée de balises et d’attributs limite le
rendu des champs non fiables. Les liens restent inactifs et les images passent
par la route Management de l’espace. Aucun site tiers ne reçoit les brouillons.

## Conséquences

Les copies sont indépendantes et démarrent sans publication ni accès hérités.
Chaque écriture passe par les services applicatifs. L’archive consomme de la
mémoire et une erreur peut laisser un espace incomplet. Les modèles incompatibles
sont signalés dans l’audit. Aucune nouvelle dépendance.

Voir le [mode d’emploi](../api/templates.md).
