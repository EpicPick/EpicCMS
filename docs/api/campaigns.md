# Campagnes

Une campagne met en ligne plusieurs contenus **ensemble**, immédiatement ou à la date
choisie. La fin est facultative. Appliquez les migrations jusqu’à `0022` et démarrez
le worker pour les publications programmées et les webhooks. Choix d’architecture :
[ADR-012](../adr/ADR-012-campaigns-forms-reviews.md) et [ADR-014](../adr/ADR-014-campaign-heads.md).

## Préparer

1. **Campagnes → Nouvelle campagne** : indiquez un nom, et éventuellement des dates.
2. **Ajouter un contenu** reprend le brouillon enregistré. Ajoutez les pages, les fiches,
   les catégories et les [blocs synchronisés](blocks.md) à modifier.
3. Cliquez sur le nom d’une page ou choisissez sa **Version de travail** dans l’éditeur.
   « En ligne » désigne le brouillon ordinaire. En sélectionnant la campagne, vous
   enregistrez vos modifications dans le lot uniquement.
4. **Voir** ouvre le vrai site avec les contenus de la campagne. **Relecture client**
   permet de recueillir les avis avant publication.
5. Choisissez **Publier maintenant**, ou **Programmer** si le début est renseigné.
   La programmation simule la mise en ligne et signale les contenus incomplets.

Ce parcours ne fait appel à aucune IA. Seule une personne peut programmer ou publier.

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

Pour travailler dans une campagne, ajoutez `?campaignId={id}` aux routes de l’espace
`GET contents/{page}`, `POST contents/{page}/revisions` et `POST contents/{page}/transitions`.
Fournissez la révision de la campagne dans `expectedVersion` (409 si périmée).
Les révisions des deux brouillons partagent une numérotation commune.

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
