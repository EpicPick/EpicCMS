# Richtext (AST)
Racine `{"type":"doc","content":[…]}`. Blocs : `paragraph`, `heading` (level 2–4), `bullet_list`/`ordered_list` (`list_item`), `quote`.
Inlines : `text` (marks `bold`, `italic`, `code`), `link` (`href` http/https/mailto/tel/`/chemin`/`#ancre`, ou `contentId`), `hard_break`.
Toute autre propriété ou nœud est refusé. Implémentation : `crates/domain/src/richtext.rs`.

Dans l’administration, sélectionner le texte puis utiliser la barre d’outils :
gras (`Ctrl+B` ou `⌘B`), italique (`Ctrl+I` ou `⌘I`), code, listes et lien (`Ctrl+K` ou `⌘K`).
Le menu propose paragraphe, titres 2 à 4 et citation. `Maj+Entrée` ajoute un saut de ligne.
Un lien peut être retiré en vidant son adresse. Les champs `text` et `textarea`
restent en texte brut. Les documents déjà enregistrés ne nécessitent aucune migration.
