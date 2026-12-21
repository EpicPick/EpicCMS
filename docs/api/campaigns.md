# Campagnes

Une campagne met en ligne plusieurs contenus **ensemble**, à une date, puis remet ce qui
était en ligne avant. Migration `0015_campaigns.sql` et worker requis. Choix
d’architecture : [ADR-012](../adr/ADR-012-campaigns-forms-reviews.md).

## Préparer

Après ajout, ouvrez la page depuis la campagne ou sélectionnez sa **Version de travail**
dans l’éditeur. « En ligne » désigne le brouillon ordinaire. Chaque sauvegarde dans le lot
avance uniquement sa révision. Pour l’API, ajoutez `?campaignId={id}` à `GET contents/{page}`,
`POST contents/{page}/revisions` et `POST contents/{page}/transitions`. Fournissez la version
de cette tête dans `expectedVersion` (409 si périmée). Les numéros ne sont pas consécutifs.

1. **Campagnes → Nouvelle campagne** : nom, dates facultatives (migration 0019). Sans fin, le contenu reste en ligne.
2. Dans l’éditeur, écrivez la version de campagne d’une page, attendez **Enregistré**, puis
   **Programmer → Ajouter à la campagne**. Le brouillon peut revenir à la version en ligne :
   vous continuez à travailler sur la page sans toucher à la campagne.
3. Ajoutez aussi les fiches, les catégories et les [blocs synchronisés](blocks.md).
4. **Voir** montre chaque page sur le vrai site, avec les blocs synchronisés de la campagne.
5. **Programmer** répète la mise en ligne à blanc. Un contenu incomplet est refusé tout de
   suite, avec son nom.

Epic peut tout préparer (« une campagne de soldes du 6 janvier au 2 février, avec la même
bannière partout »). Il ne programme jamais : cette étape reste la vôtre.

## Pendant et après

Si une page a changé en ligne depuis son ajout, la campagne affiche les différences.
**Confirmer le remplacement** ne vaut que pour la paire exacte de révisions affichée.
La publication immédiate et le worker revérifient cette paire dans la transaction.
Une dépublication se représente par `onlineRevision: null`. Pour les campagnes déjà
présentes à la migration 0021, le point de comparaison est l’état en ligne à cette date.

**Relecture client** crée un lien valable 14 jours pour les pages du lot. Chaque avis
est attaché à une page, une langue et une révision. Après ajout d’une page, créez un
nouveau lien pour recueillir son avis. Une page retirée disparaît du sélecteur.
Révoquer le lien supprime aussi les avis et les sessions d’aperçu associées.

Avec le jeton de session de campagne dans `Authorization: Bearer …`, utilisez
`/preview/v1/{space}/content?slug=/chemin`, `contents/{id}`, `contents` (filtres `type`,
`locale`, `path`, `limit`, `cursor`) et `sitemap`. Seules les traductions du lot remplacent
les pages publiques, y compris dans les références. Les réponses sont `no-store`.
Le site démo intercepte les liens internes dans l’iframe et garde le jeton en mémoire.

- Au début, tout passe en ligne ou rien. En cas d’échec, l’état **Échec** en donne la raison
  et le site ne change pas.
- **Publier maintenant** lance immédiatement le lot. **Annuler la publication** avance la fin et signale les modifications conservées (`preserved`).
- À la fin, chaque contenu retrouve sa version précédente, ou quitte le site s’il n’était pas
  en ligne. Une version publiée à la main pendant la campagne est conservée.
- Un contenu ne peut pas appartenir à deux campagnes sur la même période, ni avoir en plus
  une publication programmée.
- Avec un circuit de validation, seule une version validée entre dans une campagne.

## API Management

Préfixe : `/api/v1/spaces/{space}/campaigns`.

| Méthode et chemin | Corps | Droits |
|---|---|---|
| `GET /` | Campagnes et publications programmées | `content:read` |
| `POST /{id}/publish` | `{}` | publication humaine |
| `POST /{id}/confirm` | `{"contentId","locale","revision","onlineRevision"}` | publication humaine |
| `GET /{id}/reviews` | Avis par page, regroupés par `group` | `content:read` |
| `POST /{id}/reviews` | `{"label":"Client","days":14}` | `content:write`, `preview:read` |
| `DELETE /{id}/reviews/{group}` | Révoquer | `content:write` |
| `POST /` · `PATCH /{id}` | `{"name","startsAt","endsAt"}` | `content:write` |
| `PUT /{id}/items` | `{"contentId","locale","revision","resetDraft"}` ; brouillon courant par défaut | `content:write` |
| `DELETE /{id}/items/{content}?locale=` | | `content:write` |
| `POST /{id}/schedule` · `POST /{id}/stop` | `{}` ; session d’une personne | `content:publish` |
| `DELETE /{id}` | Campagne arrêtée | `content:write` |

`POST /preview-sessions` accepte `campaignId`. Les webhooks et caches suivent les
publications ordinaires.
