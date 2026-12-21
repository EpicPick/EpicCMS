# Assistant IA : Epic et la réécriture de blocs

EpicCMS propose deux assistants. **Epic** est une conversation disponible sur tous les
écrans d'un espace : il crée des pages, des blocs, des traductions et des composants.
La **réécriture de bloc** se trouve dans l'inspecteur. Les deux ne font que proposer.

Pour créer une page depuis un [modèle](templates.md), Epic peut lire les clés,
types et sections via `list_templates`, puis passer `template` à `propose_page`.
Le plan présente les sections du brouillon proposé avant son application.

## Epic, l'assistant conversationnel

Le bouton **Demander à Epic** apparaît en bas à droite quand l'assistant est activé et
que vous pouvez modifier les contenus. Exemples de demandes :

- « Crée une page Services avec un hero et trois cartes (menuiserie, restauration, agencement) »
- depuis l'éditeur : « Traduis cette page en anglais », « Ajoute une FAQ en bas »
- « Crée un composant Frise » (rôles avec le droit sur les schémas)
- « Mets la même bannière en haut de l’accueil et des services » : un
  [bloc synchronisé](blocks.md), à modifier ensuite en un seul endroit
- « Prépare une campagne de soldes du 6 janvier au 2 février » : bannière, pages et
  [campagne](campaigns.md). Vous la vérifiez et la programmez vous-même
- « Contrôle cette page et corrige ce que tu peux »
- « Propose un test A/B sur le haut de l’accueil » ou « Analyse mes tests » : voir les [tests A/B](experiments.md)

Epic répond par un **plan** : la liste des actions, avec les blocs et les langues
concernés. **Appliquer** les exécute avec vos droits : tout reste en brouillon, rien
n'est publié, et chaque modification passe par les révisions, l'audit et le circuit de
validation. **Refuser** n'enregistre rien. Un plan expire au bout de 30 minutes. Si un
contenu a changé entre-temps, l'action concernée échoue et les suivantes ne sont pas
exécutées. Les choix d'architecture sont décrits dans
l'[ADR-004](../adr/ADR-004-epic-chat-cli.md).

Epic lit les composants, les contenus et la médiathèque **avec vos droits**, et
seulement dans l'espace courant. Il ne publie pas, ne supprime pas d'espace et ne touche
ni aux utilisateurs, ni aux jetons, ni aux webhooks.

### Accord de l’espace et quota

Avant tout envoi, une personne qui gère les paramètres de l’espace doit **activer
l’assistant pour cet espace** : le panneau d’Epic affiche alors une carte d’explication
et un bouton, à la place du chat. L’accord est enregistré avec son auteur et sa date,
audité et révocable (`PUT` ou `DELETE /api/v1/spaces/{space}/assistant/consent`). Sans
lui, Epic, la réécriture, le SEO et la traduction répondent 403
(`assistant_consent_required`) et rien n’est envoyé. Chaque personne dispose de
`EPICCMS_ASSISTANT_DAILY_LIMIT` demandes sur 24 heures (200 par défaut) ; au-delà, 429.
Les espaces créés par `seed-demo` sont déjà activés.

### Créer un site vitrine en discutant

Dans **Nouvel espace**, choisissez **Espace vide** ou un modèle EpicCMS.
Ouvrez **Demander à Epic** et cliquez sur « Crée un site complet : pose-moi les
questions utiles ». Vous pouvez aussi envoyer directement un brief, par exemple :

> Crée un site complet pour Studio Pinson, menuisier à Lyon. Nos clients sont
> des particuliers qui cherchent une bibliothèque ou une cuisine sur mesure.
> Ton chaleureux. Prépare l’accueil, les prestations, une FAQ et le contact.
> Demande-moi les coordonnées manquantes.

Lorsque l’espace n’a pas encore de site branché, chaque site reçoit sa **propre
direction artistique**. Epic choisit, d’après le brief, une ambiance claire ou sombre, quatre couleurs, les typographies des titres et
du texte, les formes, la mise en page et l’effet animé du hero, une texture de fond,
le style des cartes, le niveau d’animation et le style des titres. Ces choix forment
le global `/globals/theme` (composant **Thème du site**), modifiable ensuite comme
n’importe quel contenu. Les pages combinent aussi plus de sections : texte, cartes,
avantages, étapes, frise, chiffres, citation, bandeau défilant, FAQ et appel à
l’action. Epic n’utilise des chiffres, des dates ou des citations que s’ils viennent
du brief.

**Le site branché garde la main.** Si l’espace a une URL d’aperçu ou une
déclaration `siteBlocks`, Epic ne propose de thème que si le site déclare
`site_theme` (par exemple `"site_theme": [1]`, que `createEpicCMS` ajoute lorsque
`site_theme` figure dans ses composants). Sinon il n’écrit que le contenu et les
sections que le site sait afficher, et l’aperçu précise qu’il ne montre pas le
rendu final.

**Images.** Epic utilise les vraies images de la médiathèque de l’espace : image du hero
de chaque page, cartes, texte avec image et galerie, avec un texte alternatif. Il ne
crée ni n’invente d’image, et une image d’un autre espace ou un fichier qui n’est pas
une image est refusé. Sans image, le thème ajoute des ornements à ses couleurs.
L’aperçu et le fichier téléchargé chargent les images depuis EpicCMS par des liens
signés valables une heure.

Les animations sont en CSS pur : apparitions au défilement (lorsque le navigateur
prend en charge les animations liées au défilement, sinon à l’affichage), fonds
animés du hero, bandeau défilant, survols. Elles disparaissent avec le réglage
système « réduire les animations ». Les polices sont celles du système : aucun
fichier n’est chargé depuis un service tiers.

1. Parcourez le menu et les boutons dans l’aperçu. Demandez par exemple
   « Ajoute une page sur les matériaux et garde les autres textes ».
   Faites vos retouches avant de valider. Chaque proposition remplace la précédente
   dans la conversation. Le mode `simulated` montre un exemple fixe.
2. **Télécharger le site HTML** fournit un fichier autonome `index.html` avec
   navigation interne, thème et animations, sans script, clé ni connexion au CMS. Il reprend la proposition
   affichée, indépendamment des modifications ultérieures dans l’éditeur.
3. Vérifiez les adresses. **Valider les brouillons** installe le kit dans un espace
   vide (droit `schemas:write`), puis crée 2 à 8 pages dans la langue par défaut,
   leurs titres et descriptions SEO, le menu `/globals/header`, le pied de page
   `/globals/footer` et le thème `/globals/theme`. Si l’espace a installé une version
   plus ancienne du kit, le plan la complète d’abord (droit `schemas:write` ; sans ce
   droit, le thème est ignoré et Epic le signale).
   À adresse identique, la nouvelle révision remplace tous les champs du brouillon
   et son SEO (confirmation et droit `content:destructive`). Les autres contenus
   restent intacts. En cas d’échec, les actions déjà réalisées sont conservées.
4. Relisez les coordonnées et les informations commerciales. Le kit couvre les
   textes, cartes, FAQ, liens et coordonnées. Les images, formulaires avec envoi,
   paiement, hébergement et publication restent à configurer séparément.
   Le client `examples/demo-site` utilise les pages, la navigation et le thème
   publiés (`theme.js` et `theme.css`, à copier dans votre site si vous le souhaitez).
   Un site peut aussi ignorer le thème : EpicCMS n’impose aucun design.

### Retouches rapides

Pour retoucher un site proposé (« plus sombre », « moins d’animations », « refais la
page Contact »), Epic n’envoie que ce qui change avec `revise_site` : quelques clés du
thème, une page entière à remplacer ou ajouter, des pages à retirer. Le serveur
fusionne avec la proposition précédente et valide le tout comme une nouvelle
proposition ; une retouche qui casserait un lien est refusée. Une fois le site
appliqué, son apparence se modifie comme un contenu : Epic propose des changements du
global `/globals/theme`.

### Epic regarde ce qu’il fait

Avec un navigateur de la famille Chromium installé sur l’hôte (Chrome, Edge ou
Chromium) et `EPICCMS_REVIEW_BROWSER` renseigné, Epic voit ses pages :

- **`review_proposal`** capture une page du site proposé, sur ordinateur ou sur
  mobile, avant toute validation. Epic relit l’accueil sur les deux écrans et les
  autres pages sur ordinateur, corrige ce qui est illisible, vide, répétitif ou
  incohérent, puis indique ce qu’il a vérifié. Si un site branché garde son propre
  design, la capture ne montre que le contenu et l’ordre des sections.
- Pour une **page seule**, une **modification** ou une **traduction**, Epic regarde aussi
  le résultat avant de répondre : `review_proposal` accepte le chemin de la page (et
  `?langue` pour une traduction, par exemple `/services?en-GB`). Le plan contient cet
  aperçu (`preview`), et l’onglet **Aperçu** du panneau affiche la page telle qu’elle
  sera après application.
- **`review_page`** capture un brouillon existant **tel que le vrai site l’affiche** :
  Epic ouvre l’URL d’aperçu de l’espace et pilote le site comme l’éditeur (session
  d’aperçu, jeton court envoyé par `postMessage`). Sans site branché, la page est
  rendue avec le moteur intégré et le thème de l’espace.

Demandez par exemple « Regarde la page d’accueil sur mobile et dis-moi ce qui
cloche ». Les captures font 1280 × 1800 (ordinateur) ou 390 × 1600 (mobile), avec
animations réduites : une section haute de tout l’écran y paraît plus grande que
sur un écran réel. Chaque capture prend quelques secondes et consomme des jetons
du modèle. Sans `EPICCMS_REVIEW_BROWSER`, ces outils ne sont pas proposés.

### Suivre Epic en direct

Pendant qu’Epic travaille, le panneau montre ce qu’il fait, sans attendre sa réponse :

- le **journal** des étapes (lecture des composants, composition du site, chaque page
  regardée), avec une coche lorsqu’une étape est réellement terminée et un point
  d’exclamation lorsqu’une proposition est refusée par la validation et corrigée ;
- l’onglet **Site**, qui affiche chaque version proposée dès qu’elle est prête ;
- l’onglet **Ce qu’Epic regarde**, avec la dernière capture en grand, les vignettes de
  toutes les captures et une visionneuse plein écran en taille réelle (flèches ← →,
  Échap pour fermer).

Le bouton **Agrandir le panneau** de l’en-tête fait occuper tout l’écran à Epic, et ce
choix est mémorisé. La séparation entre le chat et l’aperçu se déplace à la souris.
Techniquement, l’admin ouvre un flux Server-Sent Events
(`GET /api/v1/spaces/{space}/assistant/streams/{id}`, identifiant qu’il génère) puis envoie
la requête de chat avec `"stream": "{id}"`. Le flux n’appartient qu’à la personne qui l’a
ouvert ; rien n’est conservé.

### Management API

- `POST /api/v1/spaces/{space}/assistant/chat` avec
  `{"messages":[{"role":"user","content":"…"}],"context":{"contentId":"…","locale":"fr-FR"}}`.
   La réponse contient `reply`, `provider` et `plan` (`id`, `actions`, `expiresAt`, `site`), ou `null`.
   Pour retravailler un site en attente, transmettez `previousSite` avec l’identifiant
   du plan du même utilisateur et du même espace.
- `POST /api/v1/spaces/{space}/assistant/plans/{plan}/apply` renvoie `applied` et `failed`.
- `DELETE /api/v1/spaces/{space}/assistant/plans/{plan}` abandonne le plan.

## Choisir le modèle

| `EPICCMS_ASSISTANT` | Effet |
|---|---|
| `off` (défaut) | Assistants masqués, aucun appel |
| `simulated` | Local et déterministe, pour les démonstrations : Epic comprend « crée une page X (a, b, c) » et « traduis cette page en anglais » |
| `claude-code` | Lance `claude` installé et connecté sur la machine hôte |
| `opencode` | Lance `opencode` installé et configuré sur la machine hôte (expérimental) |

Avec un CLI, EpicCMS ne lit aucune clé : il utilise le compte déjà connecté sur la
machine. Il lance le programme dans un dossier vide, **sans aucun outil système**, avec
pour seul accès le point `/assistant-mcp` et un jeton éphémère.

- `EPICCMS_ASSISTANT_COMMAND` : chemin du programme (par défaut `claude` ou `opencode`).
- `EPICCMS_REVIEW_BROWSER` : facultatif, chemin d’un navigateur Chromium (Chrome, Edge,
  Chromium) utilisé sans fenêtre pour la relecture visuelle, par exemple
  `C:\Program Files\Google\Chrome\Application\chrome.exe` ou `/usr/bin/chromium`.
- `EPICCMS_ASSISTANT_MODEL` : modèle à demander (facultatif).
- `EPICCMS_ASSISTANT_MCP_URL` : adresse de `/assistant-mcp` vue depuis le CLI (par
  défaut `http://127.0.0.1:<port de EPICCMS_BIND>/assistant-mcp`).

Sous Windows, indiquez le binaire natif dans `EPICCMS_ASSISTANT_COMMAND` (par exemple
`…\npm\node_modules\@opencode\cli\bin\opencode.exe`), pas le script `opencode.cmd`.

En cas de « Epic est indisponible » (503), le journal du serveur indique la cause
renvoyée par le CLI : `assistant chat provider failed … error=…`. Causes déjà vues :

- `ECONNREFUSED` : le modèle par défaut d'opencode est un modèle local (Ollama) qui ne
  tourne pas. Lancez-le, ou choisissez un autre modèle avec `EPICCMS_ASSISTANT_MODEL`
  (format `fournisseur/modèle`, voir `opencode models`).
- `usage limit reached` : le quota de l'abonnement du fournisseur est atteint.
- `No API-key provided` : la clé du fournisseur vient d'une variable d'environnement
  absente pour le processus EpicCMS. Définissez-la dans l'environnement du service.
- `Not logged in` (Claude Code) : connectez `claude` depuis un terminal (`/login`) avec le
  compte de la machine. La copie fournie avec l'application Claude de bureau ne partage
  pas la connexion de l'application ; préférez une installation autonome de Claude Code.

En Docker, installez et connectez le CLI dans le conteneur, ou faites tourner EpicCMS
directement sur l'hôte. Avant de l'utiliser pour des clients, vérifiez les conditions
d'utilisation de votre abonnement.

# Réécriture d'un bloc

L'assistant propose une réécriture des champs texte d'un bloc. Il ne fait qu'une
proposition : rien n'est enregistré tant que vous ne l'avez pas acceptée. Les choix
d'architecture sont décrits dans l'[ADR-003](../adr/ADR-003-editor-assistant.md).

## Activation de la réécriture

L'assistant est désactivé par défaut et EpicCMS ne fait aucun appel externe.

| `EPICCMS_ASSISTANT` | Effet |
|---|---|
| `off` (défaut) | Panneau masqué ; l'API répond 503 |
| `simulated` | Fournisseur local et déterministe, sans réseau : il ajoute l'instruction au texte existant. Sert aux démonstrations et aux tests |
| `claude-code`, `opencode` | Le CLI installé sur l'hôte, sans outil (voir plus haut) |

## Dans l'éditeur

1. Sélectionner un bloc ou la page, puis attendre l'état **Enregistré**.
2. Dans l'inspecteur, section **Assistant IA**, saisir une consigne, par exemple
   « Adapte cette présentation aux artisans de Lyon », puis cliquer sur
   **Proposer une réécriture**.
3. Comparer chaque champ, avant et après.
4. **Accepter** crée une révision du brouillon dans la langue active. **Refuser**
   n'enregistre rien.

Seuls les champs `text` et `textarea` du bloc sélectionné sont transmis, avec les
consignes éditoriales de l'espace (**Paramètres**). Le richtext,
les médias, les liens et les autres blocs ne le sont pas. Si le contenu change entre la
proposition et l'acceptation, la proposition est rejetée et il faut la relancer.
Accepter une proposition remet le circuit de validation au brouillon et ne publie
jamais. Les lecteurs ne voient pas le panneau, et les jetons API ou MCP ne peuvent pas
appeler l'assistant.

## Traduire une page

Dans l'éditeur, sur une langue qui n'existe pas encore, **Traduire depuis fr-FR avec
l'assistant** propose la traduction complète du brouillon de la langue par défaut. Sur une
traduction existante, la section **Traduction** de l'inspecteur (racine du document)
propose **Compléter la traduction** : seuls les textes encore identiques à la source sont
traduits, ceux qu'une personne a déjà traduits sont conservés et comptés.

Le document est découpé en segments : champs `text` et `textarea` traduisibles, nœuds de
texte du richtext, libellés de liens, textes alternatifs des images, titre et description
SEO. Le modèle ne renvoie qu'un texte par segment, réinjecté au même emplacement : les
blocs et leurs identifiants, les médias, les URL et cibles de liens, les marques de mise
en forme et les champs non traduisibles restent identiques par construction. Une réponse
qui vise un autre segment, contient des retours à la ligne interdits, vide un texte ou
dépasse trois fois sa longueur est refusée. Les segments sont limités à 20 000 caractères.

**Accepter** :
- langue absente : création de la traduction à la version source de la proposition
  (`expectedSourceVersion`, 409 si la source a changé), puis une révision des opérations ;
- langue existante : une révision de la version attendue.

Le fournisseur simulé préfixe chaque texte par la locale (`[en-GB] …`) : il ne traduit pas.

`POST /api/v1/spaces/{space}/contents/{id}/assistant/translate` :

```json
{"sourceLocale":"fr-FR","targetLocale":"en-GB","instruction":"vouvoiement","expectedVersion":4}
```

`expectedVersion` n'est requis que si la langue cible existe. La réponse ajoute
`sourceLocale`, `sourceVersion`, `createsTranslation` et `protected` ; `operations`
contient un `update_block` par bloc modifié et un `set_seo`. L'audit
`assistant.proposed` porte `"task": "translate"`. Erreurs : `same_locale`,
`nothing_to_translate` (tout est déjà traduit), `no_source_text`, `context_too_large`.

## Suggérer le titre SEO et la métadescription

Dans la section **SEO** de la page (inspecteur, racine du document),
**Suggérer titre et description** propose un titre (60 caractères au plus) et une
métadescription (160 caractères au plus) à partir du texte visible de la page : champs
`text`, `textarea` et richtext de la page et de tous ses blocs, dans l'ordre, limité à
8 000 caractères. Une consigne facultative (mot-clé, public) peut être ajoutée.

La proposition s'affiche avant/après avec le nombre de caractères, comme une réécriture.
**Accepter** crée une révision avec l'opération `set_seo`, qui conserve l'URL canonique,
les robots et l'image de partage. Le modèle ne peut modifier que ces deux champs : toute
autre clé, un texte trop long ou des retours à la ligne sont refusés. Le texte de la page
est une donnée non fiable, transmise en lecture seule (`source`). Le fournisseur simulé
reprend la première ligne du texte comme titre et la suite comme description.

`POST /api/v1/spaces/{space}/contents/{id}/assistant/seo` :

```json
{"locale":"fr-FR","instruction":"artisans lyonnais","expectedVersion":3}
```

La réponse a la même forme qu'une réécriture (`changes` : `title`, `description`) ;
l'audit `assistant.proposed` porte `"task": "seo"`. Erreur supplémentaire :
`no_source_text` (422) si la page n'a aucun texte.

## Management API

`GET /api/v1/spaces/{space}/assistant` renvoie
`{"enabled": true, "provider": "simulated", "maxInstructionChars": 500}`.

`POST /api/v1/spaces/{space}/contents/{id}/assistant/rewrite` :

```json
{"locale":"fr-FR","blockId":"0193…","instruction":"Adapte cette présentation aux artisans de Lyon","expectedVersion":3}
```

La réponse contient `outcome` (`proposal` ou `refused`), `reason`, `changes` (champ,
libellé, avant, après), `operations` et `baseVersion`. Pour accepter, envoyer les
opérations telles quelles :

```json
POST /api/v1/spaces/{space}/contents/{id}/revisions
{"locale":"fr-FR","expectedVersion":3,"operations":[…],"message":"Assistant IA : …"}
```

| Code | Cas |
|---|---|
| 403 | Droit `content:write` absent, ou appel par jeton |
| 404 | Contenu, bloc ou espace introuvable |
| 409 / 412 | Version périmée (`expectedVersion` ou `If-Match`) |
| 422 | Consigne vide ou de plus de 500 caractères, bloc sans champ texte, proposition invalide (`field_not_allowed`, `too_long`, `not_text`, `control_characters`, `empty_value`, `no_change`) ou contraire au schéma |
| 503 | Assistant désactivé, fournisseur indisponible ou délai de 45 s dépassé |

Chaque appel crée un événement d'audit `assistant.proposed` avec son résultat.
