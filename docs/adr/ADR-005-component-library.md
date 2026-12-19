# ADR-005 — Bibliothèque de composants, dossiers et moteur de rendu commun

- Statut : accepté
- Date : 2026-12-19
- Contexte : chantier C3 de la [roadmap](../../ROADMAP.md). Avec une dizaine de
  composants, ni les rédacteurs ni Epic ne pouvaient composer de vraies pages.

## Décision

1. **Un kit de démarrage livré avec EpicCMS** (`crates/application/kits/starter.json`) :
   55 composants, dont 35 sections, répartis en 8 dossiers (En-têtes, Contenu, Grilles,
   Conversion, Médias, Structure, Navigation, Types de contenu). Chaque espace peut
   l'installer et reçoit **sa propre copie**, qu'il adapte sans toucher aux autres.
2. **Installation idempotente** (`POST /spaces/{space}/kits/{kit}/install`,
   `schemas:write`) :
   - un composant dont la clé existe déjà est conservé ;
   - s'il n'est rangé dans aucun dossier, il reçoit celui du kit ;
   - les champs de sections des types de contenu existants (champ de blocs dont la
     liste autorisée contient déjà une section du kit) acceptent les nouvelles sections,
     via une nouvelle version compatible de leur schéma.

   Le seed de démonstration installe le kit.
3. **Dossier, icône et mots-clés sont des métadonnées de la définition**, pas du schéma.
   Ils sont stockés en colonnes (migration 0006, non destructrice) et modifiés par
   `PATCH /spaces/{space}/components/{key}`. Ranger un composant ne crée donc pas de
   version, et ne touche ni aux contenus ni à la compatibilité. Le domaine
   (`domain::library`) normalise et borne ces valeurs : 60 caractères par dossier,
   12 mots-clés, icônes prises dans une liste fermée. L'export et l'import d'un espace
   les conservent.
4. **Moteur de rendu commun aux sites de démo** (`examples/demo-site/render-core.js`).
   Ce sont des fonctions pures qui décrivent l'arbre HTML de chaque bloc, avec deux
   sorties : `toDom` pour le navigateur (`render.js`) et `toHtml` pour le serveur
   (`demo-ssr`). Les styles sont dans `blocks.css`, également partagé. Le texte reste du
   texte (pas de HTML injecté), les liens passent par `safeHref`, et aucun iframe ni
   script tiers n'est produit : les vidéos, cartes et contenus externes s'affichent
   comme des liens. Le fichier sert de point de départ aux sites clients, et plus tard
   aux exemples Next, Nuxt et Astro (F6). Le principe headless est conservé : EpicCMS
   n'impose aucun framework ni aucun design.
5. **Admin** :
   - l'écran Composants range les composants par dossiers repliables, avec une
     recherche insensible aux accents, un bandeau d'installation du kit et un panneau
     « Rangement » ;
   - le bouton « + Bloc » ouvre un sélecteur à trois colonnes : dossiers, blocs avec
     recherche, et aperçu rendu par le site (`/epic-components.html`) ;
   - Epic reçoit le dossier et les mots-clés de chaque composant.

## Conséquences

- Un nouveau bloc reste un travail en deux temps : le schéma (EpicCMS) et son rendu
  (le site client). Le kit fournit les deux pour les sites de démonstration.
- Les mises à jour du kit ne remplacent jamais un composant existant : l'installation
  ne fait qu'ajouter. Faire évoluer un composant déjà installé passe par une nouvelle
  version, comme pour tout schéma.
- Aucune nouvelle dépendance.
