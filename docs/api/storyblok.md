# Importer un espace Storyblok

Dans **Paramètres → Import Storyblok**, choisir une connexion directe ou un fichier.
Pour une première migration, utiliser un espace de test. La simulation et la
confirmation sont distinctes et les contenus restent en brouillon.

## Connexion directe

1. Choisir **Connexion API Storyblok**, la région de l’espace et son **Space ID**
   numérique. Utiliser EpicCMS en HTTPS hors développement local.
2. Saisir un jeton personnel de la [Management API](https://www.storyblok.com/docs/api/management)
   d’un compte autorisé à lire les composants et les stories. Un jeton de la
   Content Delivery API ne convient pas. Limiter les droits du compte et révoquer
   le jeton après migration. Ne jamais le joindre à un ticket ou à une capture.
3. Cliquer sur **Analyser le Space**. EpicCMS liste les composants et les dossiers,
   parcourt les pages de résultats, puis demande le détail de chaque story.
   Le contenu courant peut inclure des modifications non publiées.
4. Vérifier les correspondances et les avertissements comme pour un fichier.
   **Importer les brouillons** relit la source. Une modification des contenus,
   des définitions ou des fichiers entre les deux lectures impose une nouvelle
   simulation. Aucun appel n’écrit dans Storyblok.

EpicCMS conserve le jeton en mémoire dans le formulaire jusqu’à la réussite de
l’import, au changement de source ou à la fermeture du formulaire. Le serveur
ne le persiste pas. Désactiver la journalisation des corps HTTP sur le proxy.

Seuls les fichiers publics référencés dans les champs `asset` et `multiasset`
pris en charge sont récupérés sur les [CDN officiels](https://www.storyblok.com/docs/concepts/assets).
Le jeton n’est jamais envoyé au CDN. Pour les fichiers privés, les domaines
personnalisés ou les URL signées, utiliser le ZIP. Les noms de fichiers doivent
être distincts. Les médias inutilisés restent dans Storyblok. Les variantes de
langue par champ ne sont pas dépliées automatiquement : préparer une entrée
par langue dans un fichier local si nécessaire.

Le traitement est synchrone et peut durer plusieurs minutes par lecture.
Prévoir un délai suffisant sur le proxy. Limites par lecture : 500 composants,
5 000 entrées, 16 Mio par réponse JSON et 200 Mio reçus au total, médias compris.

## Fichier local

Dans **Paramètres → Import Storyblok**, choisir un fichier et cliquer sur **Analyser le
fichier**. Pour essayer sur un espace de test disposant des langues `fr-FR` et `en-GB`,
utiliser [cet exemple JSON](../../tests/fixtures/storyblok.json). Il contient deux pages
liées entre elles, une traduction anglaise, un bloc imbriqué et un champ personnalisé
qui déclenche volontairement un avertissement.

1. Vérifier les correspondances entre noms de composants et clés EpicCMS. Pour
   réutiliser un composant compatible, saisir sa clé. Pour conserver un schéma
   existant incompatible, choisir une autre clé pour le composant importé.
2. Après modification, **Relancer la simulation**. Une erreur bloque l’import.
   Un avertissement peut indiquer qu’un champ sera ignoré ou qu’une valeur requise
   devra être complétée avant publication.
3. Cliquer sur **Importer les brouillons**, puis **Voir les contenus**. Vérifier les
   traductions, les blocs et les liens avant de publier manuellement.

## Préparer les données

Utiliser des données dont on dispose des droits. Le fichier doit contenir les
définitions de composants **et** les stories, pas uniquement une réponse de contenu.
La V1 accepte ces deux dispositions :

- JSON : objet avec les tableaux `components` et `stories`.
- ZIP : `components.json` et `stories.json` à la racine, chacun contenant un
  tableau ou un objet avec le tableau du même nom. Placer les médias dans `assets/`.
  Pour `https://a.storyblok.com/f/123/abc/photo.png`, fournir `assets/photo.png`.
  Les noms doivent être non ambigus. Aucun téléchargement distant n'est effectué.

Limites : 200 Mio compressés et décompressés, 10 000 entrées ZIP, 16 Mio par fichier
JSON, 500 composants et 5 000 entrées `stories`. Les limites habituelles des
documents et médias EpicCMS s’appliquent aussi.

| Source | Traitement |
|---|---|
| Composant | `name`, `is_root`, `schema`, `display_name`. Clés normalisées en minuscules avec `_`. Les champs doivent avoir des clés et types compatibles pour cibler un schéma existant. |
| Story | `uuid`, `name`, `full_slug` ou `slug`, `content.component`. Les dossiers suivent le chemin normalisé ; `is_folder` crée un dossier. |
| Langue | Une entrée par langue, même UUID, champ `lang`. Sans langue ou avec `default`, utilisation de la langue par défaut. `en` est associé à `en-GB` si c’est le seul choix régional. Configurer les langues avant import. |
| Champs | `text`, `textarea`, `boolean`, `number`, `datetime`, `option` et `options` à choix fixes, `bloks`, `asset`, `multiasset`, `multilink`, `richtext`. |
| Références | UUID des stories présentes dans le fichier, via `multilink` de type `story`, liens riches ou sélections `internal_stories`. Les références circulaires sont acceptées. |
| Texte riche | Paragraphes, titres de niveaux 2 à 4, citations, listes simples, gras, italique, code, liens et sauts de ligne. Les nœuds inconnus bloquent l’import. |

Les nouveaux champs blocs ne restreignent pas la liste des composants autorisés.
Vérifier ces règles dans l’éditeur de schéma. Les plugins propriétaires, les
workflows, l’historique, les états de publication et le code du site ne sont pas
migrés. Le rendu des nouveaux composants reste à intégrer dans le frontend.

## Réimport et reprise

Une page active ayant déjà le même `externalId` (`storyblok:<uuid>`) dans cet
espace est ignorée, traductions comprises. Les médias prêts de même nom et même
empreinte sont réutilisés. Aucun schéma existant n’est modifié.

Pour une première migration, privilégier un espace vide ou sauvegardé. Les services
enregistrent chaque opération séparément. Une panne après confirmation peut laisser
des schémas, médias ou brouillons partiels. Inspecter le journal et les brouillons
avant de relancer : un réimport ne remplit pas une page déjà créée. Éviter les
imports simultanés sur le même espace.

## Management API

- Fichier : `POST /api/v1/spaces/{space}/import/storyblok` avec le fichier brut en corps.
- Connexion directe : `POST /api/v1/spaces/{space}/import/storyblok/remote` avec
  un objet JSON (8 Kio maximum) contenant trois chaînes : `region` (`eu`, `us`,
  `ca`, `ap`, `cn`), `spaceId` et `token`. Fournir ces paramètres à chaque lecture.

Droits : `import:write`, `schemas:write`, `content:read`, `content:write` et
`assets:write` pour les médias. Avec une session, envoyer `X-CSRF-Token`.

- Sans `X-Import-Confirm` : simulation uniquement. `mapping` est un paramètre
  de requête facultatif, un objet JSON encodé pour l’URL, par exemple
  `{"intro_banner":"hero"}`.
- Examiner `errors`, `warnings`, `mapping`, `newComponents` et les compteurs.
  `links` compte les destinations internes distinctes. Si la simulation est
  bloquée ou s’il n’y a aucune nouvelle page, `confirmation` vaut `null`.
- Renvoyer la même source et les mêmes correspondances avec la valeur de
  `confirmation` dans `X-Import-Confirm`. Une simulation devenue incompatible
  renvoie `409`. Vérifier `applied: true` dans la réponse.
