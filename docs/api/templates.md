# Modèles de pages et d’espaces

La migration `0007_templates.sql` est requise. Dans **Composants**, installez le kit
`starter` ou réinstallez les modèles manquants. Les sept clés sont `accueil`,
`services`, `a-propos`, `contact`, `tarifs`, `campagne` et `article-blog`.
Le kit laisse les clés existantes intactes. Sur l’ancien type `article`, le texte
riche est conservé et les sections facultatives sont omises.

## Créer une page

1. Dans **Contenus → Nouveau contenu**, choisissez le type, puis une carte.
   Les cartes indiquent les sections dans leur ordre d’apparition.
2. Nommez le brouillon. Ses blocs reçoivent de nouveaux identifiants. Le titre
   reprend le nom de la page, sauf surcharge explicite.
3. Après la sauvegarde, utilisez **Enregistrer comme modèle** dans la barre
   de l’éditeur pour réutiliser le brouillon de la langue active. Vérifiez les
   textes, liens et métadonnées avant de les partager avec les lecteurs de l’espace.
4. **Composants → Modèles de pages** permet de supprimer un modèle. Les contenus
   déjà créés restent indépendants.

Avec **Demander à Epic**, essayez « Propose une page Tarifs à partir du modèle
tarifs ». Epic peut consulter `list_templates` et passer la clé à `propose_page`.
Le plan doit être appliqué par l’utilisateur. Une liste de blocs fournie en
surcharge remplace la liste entière.

### API Management

Préfixe : `/api/v1/spaces/{space}`. Les écritures en session utilisent le jeton CSRF.

| Méthode et chemin | Corps ou résultat | Droits |
|---|---|---|
| `GET /templates` | Liste avec clé, type, sections et document | `content:read` |
| `POST /templates` | `{"name":"Offre","from":{"contentId":"<uuid>","locale":"fr-FR"}}` | `content:write` et `content:read` pour lire le brouillon |
| `DELETE /templates/{key}` | Clé ou UUID ; réponse 204 | `content:write` |
| `POST /contents` | `{"type":"page","name":"Offre été","template":"offre","fields":{"title":"Été"}}` | `content:write` et `content:read` avec modèle |
| `PUT /template` | `{"isTemplate":true}` | Propriétaire ou administrateur avec `settings:write`, en session |
| `POST /duplicate` | `{"name":"Projet été","slug":"projet-ete","includeContents":false}` | Administrateur d’instance en session |

`POST /templates` accepte aussi un `document` à la place de `from`. La clé est
dérivée du nom ou fournie dans `key` ; `category` et `description` sont facultatives.
Limite : 200 modèles par espace. Un doublon donne 409, un type incompatible 422.

## Démarrer un projet

Activez **Paramètres → Général → Modèle d’espace** pour faire apparaître un espace
dans le groupe **Partir d’un modèle** de **Nouvel espace**. Les autres espaces
restent disponibles sous **Dupliquer un espace**. Ce classement ne confère aucun droit.

La copie conserve l’organisation, les composants et leurs versions, les modèles
valides, les langues et replis, les consignes, la politique de publication des agents
et le circuit de validation. Avec `includeContents: true`, les dossiers de contenus,
les brouillons traduits et les médias sont copiés ; les références `contentId`
et `assetId` sont réécrites. Les publications, historiques, programmations,
redirections, membres, jetons, webhooks et réglages d’aperçu restent exclus.
Le créateur devient propriétaire. Configurez l’aperçu et les accès avant de publier.

La réponse contient `space`, `components`, `templates`, `contents` et `assets`.
Le journal `space.duplicated` indique les clés ignorées lorsque des références
manquent, notamment en mode structure seule. L’opération utilise une archive en
mémoire et plusieurs transactions. En cas d’erreur, vérifiez l’espace cible :
une copie partielle peut subsister et son identifiant reste réservé.
