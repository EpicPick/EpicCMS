# Richtext (AST)
Racine `{"type":"doc","content":[…]}`. Blocs : `paragraph`, `heading` (level 2–4), `bullet_list`/`ordered_list` (`list_item`), `quote`.
Inlines : `text` (marks `bold`, `italic`, `code`), `link` (`href` http/https/mailto/tel/`/chemin`/`#ancre`, ou `contentId`), `hard_break`.
Toute autre propriété ou nœud est refusé. Implémentation : `crates/domain/src/richtext.rs`.
