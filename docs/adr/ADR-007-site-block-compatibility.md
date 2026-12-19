# ADR-007 — Compatibilité des blocs avec le site consommateur

**Statut :** accepté · 19 décembre 2026

## Contexte

Le CMS est headless : il ignore si le site client sait rendre un bloc. Epic, le kit de
composants et les nouvelles versions de schémas peuvent produire des brouillons valides côté
CMS mais invisibles ou cassés côté site. L’ADR-001 prévoit le contrôle de compatibilité des
composants sans préciser la relation avec les sites.

## Décision

Le site déclare `siteBlocks` : pour chaque clé de bloc **imbriqué**, la liste exacte des
versions de schéma qu’il rend. Aucune plage ni « version minimale » : une version non listée
n’est pas prise en charge. Les types de contenu sont exclus du contrôle.

- La règle est dans le domaine (`compatibility::issues`), partagée par la publication,
  Epic, l’éditeur (WASM) et le serveur MCP.
- La déclaration enregistrée vit dans `spaces.site_blocks` (`jsonb`, migration 0008).
  `NULL` signifie compatibilité inconnue et ne bloque rien, pour préserver les espaces
  existants ; `{}` signifie aucun bloc rendu.
- Seule une déclaration **enregistrée** bloque la publication. Celle reçue par
  `bridge_ready` n’alimente que l’éditeur : une page d’aperçu ne peut pas modifier les
  règles de l’espace sans action d’une personne ayant `settings:write`.
- Changer l’URL d’aperçu efface la déclaration : elle décrivait un autre site.
- Le SDK dérive la déclaration du registre de rendu (`createEpicCMS`) pour éviter une
  liste maintenue à la main ; `epiccms check` vérifie les brouillons en CI, en lecture seule.

## Conséquences

- Publier un brouillon utilisant un bloc non déclaré renvoie 422
  (`unsupported_block`, `unsupported_block_version`).
- Une nouvelle version de schéma doit être ajoutée au site puis redéclarée avant de
  publier les contenus migrés.
- La détection automatique charge l’URL d’aperçu sans jeton : le site doit charger le SDK
  même hors session d’aperçu valide pour répondre.
