# ADR-009 — Relecture visuelle par Epic

**Statut :** accepté · 20 décembre 2026

## Contexte

Epic compose des pages sans les voir. Il ne peut juger ni le contraste, ni les zones
vides, ni la cohérence entre pages, ni le rendu réel d’un site branché qui garde son
propre design (ADR-008). Le CMS ne connaît pas les styles des sites : `siteBlocks` dit
quels blocs sont rendus, pas à quoi ils ressemblent. La seule source fiable est le
rendu lui-même.

## Décision

1. **Deux outils MCP en lecture seule.** `review_proposal` (une page du site proposé)
   et `review_page` (un brouillon existant) renvoient une capture PNG et une courte
   note. Rien n’est écrit. Ils ne sont proposés que si le serveur est configuré.
2. **Un navigateur de l’hôte, pas de dépendance Rust.** `EPICCMS_REVIEW_BROWSER` désigne
   un navigateur Chromium lancé sans fenêtre (`--headless=new --screenshot`), avec un
   profil temporaire supprimé après usage, animations réduites, temps virtuel borné
   et délai maximal de 45 s. Comme pour le CLI du modèle (ADR-004), l’hôte fournit
   l’outil.
3. **Le vrai site, piloté comme par l’éditeur.** Pour un brouillon, le serveur ouvre
   une session d’aperçu au nom de la personne (droits, audit). La page
   `/assistant-review`, servie sur l’origine du CMS avec la CSP de l’administration,
   encadre l’URL d’aperçu, vérifie origine, source et session des messages, puis
   envoie `editor_init`. Le site ne fait aucune différence avec l’éditeur.
4. **Aucun secret dans une URL.** La page reçoit un ticket à usage unique (haute
   entropie, stocké haché, 90 s) dans le **fragment** de l’URL, jamais transmis au
   serveur, aux journaux ni en `Referer`. Elle l’échange une fois contre la tâche
   par un en-tête, puis l’efface de la barre d’adresse. Le jeton d’aperçu reste
   transmis par `postMessage` uniquement.
5. **Captures fidèles ou refusées.** Chromium sans fenêtre ne descend pas sous 500 px
   de large : la proposition est rendue dans la page avec une largeur plafonnée, le
   vrai site dans un cadre de la largeur demandée, et le serveur recadre l’image.
   Une capture uniforme est rejetée (« page blanche ») pour que le modèle ne relise
   jamais une page vide sans le savoir.
6. **Le modèle est invité à relire.** Lorsque la relecture est disponible, le contexte
   lui demande de regarder l’accueil sur ordinateur et mobile et les autres pages sur
   ordinateur, de corriger avant de répondre et de dire ce qu’il a vérifié.
7. **Suivi en direct.** L’admin ouvre un flux Server-Sent Events avec un identifiant
   qu’il génère et le joint à sa requête de chat. Le serveur y pousse les étapes
   (début et fin, car le modèle appelle des outils en parallèle), chaque proposition
   de site et chaque capture, identique à celle que reçoit le modèle, puis `done`.
   Le flux appartient à son ouvreur (un autre compte reçoit 404), n’est pas conservé,
   et les événements émis sans auditeur sont perdus. Aucune dépendance ajoutée :
   `tokio::sync::broadcast` et le SSE d’`axum`.

## Conséquences

- L’image Docker n’embarque pas de navigateur : la relecture y reste désactivée tant
  qu’on n’en installe pas un (par exemple Chromium) et qu’on ne renseigne pas la
  variable.
- Une génération de site avec relecture prend environ 1 min 30 à 2 min et consomme
  davantage de jetons (environ 6 à 10 images).
- La fenêtre de capture est haute (1800 px) : les sections dimensionnées en `vh`
  paraissent plus grandes que sur un écran réel. Les hauteurs du hero du thème sont
  plafonnées en pixels pour limiter l’écart.
- Les captures du vrai site supposent que le CMS est joignable par le navigateur à
  `EPICCMS_PUBLIC_URL`, l’origine attendue par le site.
