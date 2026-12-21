# Tests A/B

Montrez deux versions d’une section à vos visiteurs et gardez celle qui marche le mieux.
Migration `0018_experiments.sql` requise ; sur un espace existant, réinstallez le kit dans
**Composants**. Choix d’architecture : [ADR-013](../adr/ADR-013-content-experiments.md).

**En bref**

| Question | Réponse |
|---|---|
| Que puis-je tester ? | N’importe quelle section : texte, image, bouton, style, ou un autre bloc |
| Qui voit quoi ? | Vous choisissez le pourcentage pour B, modifiable en direct |
| Quand ai-je un gagnant ? | Quand l’écart est fiable, après au moins une semaine |
| Mon cache tient-il ? | [Oui](#et-le-cache-de-mon-site-) : une seule page pour tous |
| Et sans JavaScript ? | Le visiteur voit la version A |
| Faut-il modifier ma boutique ? | Non, avec le plugin Shopware ou PrestaShop |

## Créer un test

1. Dans l’éditeur, sélectionnez une section, puis **Tester une variante**. Elle devient la
   version A et une copie devient la version B.
2. Modifiez B dans la page : texte, image, bouton, style. Elle peut aussi être un tout autre
   bloc.
3. Sélectionnez **Test A/B** pour choisir le nom, l’objectif et la répartition.
4. Publiez la page, puis **Lancer le test**. Avant, tout le monde voit A.

Objectifs : **clic** sur un lien ou un bouton de la section, ou **formulaire envoyé** dans la
page. Un test placé dans un [bloc synchronisé](blocks.md) est commun à toutes ses pages.

## Régler la répartition

Le curseur va de 1 à 99 % des visiteurs pour B. Il agit **tout de suite en ligne**, sans
republier la page. Une même personne garde sa version. Si vous augmentez la part de B,
certaines passent de A à B, jamais l’inverse.

50 % donne une réponse au plus vite. 10 ou 20 % limite le risque d’une idée audacieuse.

## Lire les résultats

**Tests A/B** montre chaque test. EpicCMS n’annonce un gagnant que si toutes ces conditions
sont réunies : sept jours, 100 visiteurs par version, 25 résultats, et un écart fiable à 99 %.
Sinon, il dit combien de visiteurs il faut environ. Changer la répartition en cours de route
ne fausse pas la comparaison : chaque période est comparée séparément.

**Garder A** ou **Garder B** l’affiche à tous immédiatement. **Ne garder que B dans la page**
simplifie ensuite le brouillon.

## Avec Epic

- « Propose une meilleure version B pour le haut de l’accueil » : une hypothèse, une variante
  et une répartition, visibles dans l’aperçu avant d’accepter.
- « Analyse mes tests » : gagnants fiables, tests à prolonger, idée suivante.
- « Passe le test du titre à 80 % pour B », « Garde B ».

Epic propose ; rien ne change en ligne avant **Appliquer**, qui demande le droit de publier.

## Et le cache de mon site ?

**Le test ne casse pas le cache.** La page contient les deux versions et reste la même pour
tout le monde. C’est le navigateur de chaque visiteur qui choisit celle à montrer.

```mermaid
flowchart LR
  E[EpicCMS] -->|une page avec A et B| C[(Cache de la boutique ou du CDN)]
  C --> V1[Visiteur 1] -->|son navigateur choisit| A[Version A]
  C --> V2[Visiteur 2] -->|son navigateur choisit| B[Version B]
```

### Quand un changement arrive-t-il en ligne ?

Lancer, mettre en pause, terminer ou changer le pourcentage agit sur une page déjà en cache.
EpicCMS vide son propre cache et prévient chaque page concernée par le webhook
`content.published`.

| Votre site | Ce qui se passe | Délai |
|---|---|---|
| **Shopware** avec le plugin et le webhook | Seules les pages du test sont purgées ; le reste de la boutique reste en cache | Quelques secondes |
| **PrestaShop** avec le module et le webhook | Le module oublie seulement les contenus du test | Quelques secondes |
| Site qui lit Delivery à chaque visite | Nouvelle réponse dès que son cache HTTP expire | 30 secondes, jusqu’à 2 min 30 si un cache intermédiaire sert l’ancienne copie pendant la mise à jour |
| **Next, Nuxt, Astro** en pages statiques | Branchez `content.published` sur la régénération de la page `path` | Celui de votre régénération |
| **CDN** (Cloudflare, Varnish…) devant le site | Purgez l’adresse `path` à la réception du webhook | Sans purge, la durée de vie de la copie |
| Boutique **sans webhook** | L’ancienne page reste servie | La durée du cache réglée dans le plugin |

En attendant, la page reste correcte : les visiteurs voient l’ancien pourcentage, jamais une
page cassée. Un visiteur garde sa version dans tous les cas.

### Ce que nous avons mesuré

Shopware 6.7.2.2 en mode production, sur un poste de développement, avec un test en cours :

| Page | Recalculée | Depuis le cache |
|---|---|---|
| Page contenant le test | 94 ms | 15 ms |
| Page catégorie, sans rapport | 179 ms | 15 ms |

Après un changement de pourcentage, seule la page du test a été recalculée ; la page catégorie
est restée en cache. Ces temps valent pour ce poste, pas pour votre hébergement.

### À savoir

- La page transporte deux versions d’une section. C’est négligeable pour du texte ; évitez
  deux très grandes images. Celle de la version cachée porte `loading="lazy"` avec le kit.
- Ne découpez pas votre cache par visiteur et n’ajoutez pas de cookie de variante : c’est
  inutile ici et cela réduirait son efficacité.
- Shopware en mode développement (`APP_ENV=dev`) recalcule toutes les pages, avec ou sans test.
  Mesurez en production.

## Vie privée

- Aucun identifiant, aucune adresse, aucun tiers : le CMS ne garde que des totaux par jour.
- Le navigateur retient un nombre par test et ce qui a déjà été compté (`localStorage`,
  clés `epic-ab:`).
- Avec Global Privacy Control, la version A s’affiche, sans mémoire ni comptage.
- Pour attendre l’accord du visiteur, posez `<html data-epic-ab="off">` et retirez-le ensuite.
  Vérifiez les règles applicables à votre site : EpicCMS ne décide pas à votre place.

Les comptages sont publics et anonymes : quelqu’un de malveillant peut en envoyer de faux. Ils
sont limités à 60 par minute et par adresse. Ne fondez pas une décision critique dessus.

## Côté site

- **Shopware, PrestaShop et rendu HTML** : rien à faire, `epic-region.js` s’en charge. Les deux
  versions sont dans la page, qui reste en cache pour tous.
- **Site avec `render-core.js`** : passez `refs.experiments = '<CMS>/delivery/v1/{space}/experiments/'`
  et appelez `runExperiments(racine)` de `<CMS>/sdk/ab.js` après le rendu.
- **Votre propre rendu** : le bloc `experiment` contient `fields.a`, `fields.b` et
  `experiment: {id, share, goal}`. Il n’est envoyé que pendant un test ; sinon Delivery donne
  directement la version à afficher. Comptage :
  `POST /delivery/v1/{space}/experiments/{id}`, corps `{"variant":"b","event":"view"}`.

La section reste invisible le temps de choisir, pour éviter un clignotement. Si le script ne
se charge pas, la version A apparaît après 1,2 seconde.

## API Management

| Méthode et chemin | Corps | Droits |
|---|---|---|
| `GET /experiments` | Tests et résultats | `content:read` |
| `PUT /experiments/{bloc}` | `{"contentId","name","goal","share","note"}` | `content:write` ; `content:publish` si le test est en cours |
| `PUT /experiments/{bloc}` | `{"action":"start\|pause\|finish","winner":"a\|b"}` | `content:publish`, session d’une personne |
| `DELETE /experiments/{bloc}` | Test arrêté | `content:publish` |

L’API accepte aussi les objectifs `cart` et `order` avec un montant. Aucun plugin ne les envoie
encore : l’éditeur ne les propose pas.
