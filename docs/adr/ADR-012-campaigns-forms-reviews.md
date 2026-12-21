# ADR-012 — Campagnes, style, formulaires et relecture client

**Statut :** accepté · 21 décembre 2026 · complète les ADR-004, 005, 010 et 011

## Décision

1. **Une campagne épingle des révisions exactes.** Elle ne copie pas de contenu et ne crée pas
   de second brouillon. Début et fin tiennent chacun dans une transaction, exécutée par le
   worker via les mêmes fonctions que la publication ordinaire (audit, événements, caches).
   - Le droit de publier est revérifié au début pour la personne qui a programmé. La fin n’en
     dépend pas : une campagne se termine même si ce compte est désactivé.
   - La version remise à la fin n’est pas revalidée : elle était déjà en ligne.
   - La programmation répète le début dans un point de sauvegarde annulé.
2. **Le style d’un bloc est une liste de choix nommés** (`style` à côté de `fields`), jamais du
   CSS. Le rendu en tire des classes connues, à l’identique en JS et en Rust. Un site reste
   libre de les ignorer.
3. **Texte riche dans la page** : autorisé seulement si relire l’élément affiché redonne
   exactement l’arbre enregistré. Aucun HTML n’est transmis ni stocké.
4. **Envoi de formulaire public et anonyme.** Un jeton de distribution ne peut pas vivre dans
   le navigateur d’une boutique. La protection vient du contrôle selon le formulaire publié,
   du piège, du délai et des limites. Les questions sont copiées avec les réponses, qui
   gardent leur sens si le formulaire change.
5. **Relecture par lien secret**, haché, limité à un brouillon et révocable. Le jeton est dans
   le fragment de l’adresse, absent des journaux. La page utilise une session d’aperçu courte ;
   `review_links` n’a pas de RLS car on la lit avant de connaître l’espace, comme
   `preview_sessions`.
6. **Epic prépare, une personne décide.** Il peut proposer des blocs réutilisables et une
   campagne dans un même plan. Une campagne appliquée reste « en préparation » ; Epic n’a pas
   d’outil pour programmer, lire les réponses des visiteurs ou créer un lien de relecture.

## Conséquences

- Nouveau droit `submissions:read`. Les jetons d’API existants ne l’ont pas.
- `outbox` : événements `form.submitted` et `review.updated`.
- Avec un rôle HTTP restreint (RLS), accorder les droits sur les nouvelles tables après les
  migrations 0014 à 0017.
- Aucune dépendance ajoutée.
