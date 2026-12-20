# ADR-008 — Direction artistique des sites créés par Epic

**Statut :** accepté · 20 décembre 2026

## Contexte

F3 produisait des sites justes sur le fond mais tous identiques : cinq blocs (hero,
texte, cartes, FAQ, coordonnées) et la feuille de style du site de démo. Une agence
attend des propositions qui ont chacune leur identité visuelle et un minimum de
mouvement. L’ADR-001 impose un CMS headless : EpicCMS ne doit pas imposer de design
aux sites consommateurs, et le modèle ne doit jamais écrire de code exécuté par le site.

## Décision

1. **Le thème est un contenu.** Le kit gagne le global `site_theme`
   (`/globals/theme`) : ambiance, quatre couleurs (`color`), typographies, formes,
   mise en page et effet du hero, texture, style des cartes, niveau d’animation et
   style des titres. Hormis les couleurs, chaque champ est une liste fermée (`select`).
   Le domaine le valide comme n’importe quel contenu ; un site peut l’ignorer.
2. **Le modèle choisit, il n’écrit pas de style.** `propose_site` reçoit un objet
   `theme` dont le schéma JSON est dérivé du composant du kit (`site::theme_schema`) :
   l’outil et la validation ne peuvent pas diverger. Aucune valeur libre n’atteint une
   feuille de style.
3. **Un moteur de thème partagé, sans dépendance.** `examples/demo-site/theme.js`
   revalide chaque valeur (liste ou motif hexadécimal) avant de produire des variables
   CSS et des classes ; `theme.css` porte les règles. Le site de démo, l’aperçu et
   l’export HTML de l’administration les utilisent. Les polices sont des piles système :
   aucun appel à un service de polices.
4. **Animations en CSS pur.** Apparitions liées au défilement (`animation-timeline:
   view()`, sinon une entrée à l’affichage), fonds animés du hero, bandeau défilant,
   survols. Sans script, l’aperçu reste dans une iframe `sandbox=""` et l’export reste
   autonome. `prefers-reduced-motion: reduce` coupe toutes les animations.
5. **Plus de sections.** Le compilateur accepte texte, cartes, avantages, étapes,
   frise, chiffres, citation, bandeau défilant (nouveau bloc `marquee`), FAQ et
   appel à l’action. Les pages intérieures sans appel à l’action s’ouvrent sur un
   bandeau de page plutôt qu’un hero.
6. **Le site branché décide.** Sans site branché (ni URL d’aperçu, ni déclaration),
   Epic propose un thème. Avec un site branché, il n’en propose que si `siteBlocks`
   contient `site_theme` à la version que le thème utiliserait (règle
   `site::theme_applies`, rappelée au modèle dans son contexte). Une URL d’aperçu
   sans déclaration vaut design inconnu : pas de thème. Le contrôle des blocs ignore
   les globaux, donc déclarer `site_theme` ne change rien d’autre.
7. **Kits plus anciens.** Si l’espace n’a pas `site_theme`, ou si sa page n’accepte
   pas `marquee`, le plan commence par « Installer le kit ». La proposition est validée
   contre une simulation de cette installation (composants manquants en version 1,
   types de contenu étendus d’une version), identique à `kits::install`.

## Conséquences

- Le kit passe à 57 composants (36 sections). Les sites qui déclarent `siteBlocks`
  doivent ajouter `marquee` pour qu’Epic puisse l’utiliser.
- Les autres exemples (Next.js, Nuxt, Astro, Symfony) ne lisent pas encore le thème :
  ils gardent leur propre design.
- Les animations liées au défilement ne fonctionnent pas encore dans tous les
  navigateurs ; le repli affiche le contenu avec une simple entrée.
