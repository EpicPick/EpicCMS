# ADR-004 — Epic, l'assistant conversationnel, et les modèles installés sur l'hôte

- Statut : accepté
- Date : 2026-12-19
- Complète l'[ADR-003](ADR-003-editor-assistant.md) (assistant de bloc, F1)

## Contexte

L'agence veut un assistant conversationnel sur tout le CMS, capable de créer des pages,
des blocs, des traductions et des composants. Elle ne veut pas gérer de clé d'API. Elle
préfère un agent déjà installé et connecté sur la machine hôte : Claude Code (`claude`)
ou opencode.

## Décision

1. **Plan proposé, puis appliqué par la personne.** Le modèle ne modifie rien
   lui-même : il *met en attente* des actions dans un plan. La personne applique ou
   refuse le plan dans l'admin. L'application passe par les services habituels :
   droits, validation, révisions, audit, circuit de validation. Elle commence par les
   composants, puis suit l'ordre du plan, et s'arrête à la première erreur. Plusieurs
   modifications d'un même contenu donnent **une seule révision**.
2. **Validation à la mise en attente.** Chaque action est validée comme un vrai
   enregistrement : schémas, références, `content:destructive`, `schemas:write`. Les
   composants proposés dans la session sont pris en compte. Une modification
   concurrente fait échouer proprement l'action concernée au moment de l'application.
3. **Sessions éphémères en mémoire.** Chaque tour de conversation ouvre une session
   liée à l'utilisateur et à l'espace. Son jeton `ecms_ast_…` est haché et n'est valable
   que pendant la requête (10 minutes au plus). Le plan expire au bout de 30 minutes. Il
   est perdu au redémarrage, et n'est pas partagé entre plusieurs instances : il faut
   alors un routage par affinité, ou il suffit de redemander.
4. **Point d'accès MCP dédié `/assistant-mcp`.** Il est distinct de `/mcp` et
   n'accepte que les jetons de session (hôtes autorisés : boucle locale). Ses outils
   lisent avec les droits de la personne (`list_components`, `get_component_schema`,
   `search_contents`, `get_content`, `list_assets`, `get_plan`, `get_site`) et mettent en attente
   (`propose_site`, `propose_page`, `propose_changes`, `propose_translation`, `propose_component`). Il
   n'expose ni publication, ni suppression d'espace, ni utilisateurs, jetons ou
   webhooks. `propose_site` construit un plan dédié à partir de texte structuré.
   Le service valide les liens et les documents avant de remplacer le plan en mémoire.
   `get_site` reprend la proposition précédente après contrôle du propriétaire et
   de l’espace. L’administration rend les blocs autorisés dans une iframe isolée
   sans scripts et produit un instantané HTML autonome avec des liens internes.
5. **Fournisseurs** (`EPICCMS_ASSISTANT`) : `off` (défaut), `simulated`, `claude-code`,
   `opencode`. Le mode CLI lance le programme installé sur l'hôte avec le compte déjà
   connecté ; EpicCMS ne lit aucune clé.
   - Claude Code : `claude -p … --output-format json --tools "" --permission-mode dontAsk
     --strict-mcp-config --mcp-config <fichier> --allowedTools "mcp__epiccms__*"
     --append-system-prompt … --max-turns 30 [--model …]`. Options et format JSON
     (`result`, `is_error`) vérifiés le 2026-12-19 avec Claude Code 2.1.353. Le CLI doit
     être connecté depuis un terminal (`/login`) : un programme lancé depuis une session
     de l'application Claude ne peut pas réutiliser la connexion de l'application.
     Essai réel réussi le 2026-12-19 avec un compte claude.ai : page avec hero et cartes
     (13 à 25 s), puis FAQ et version anglaise complète dans une même demande (30 à
     42 s). Le modèle corrige seul les propositions refusées par la validation.
     L'essai a mis au jour deux manques, corrigés : une traduction en attente tient
     compte des modifications en attente sur la langue source, et des modifications sur
     une traduction en attente viennent la compléter (`createdBlocks` renvoyé).
   - opencode : `opencode run --standalone --archived [--model fournisseur/modèle] …`
     avec un `opencode.json` qui refuse toutes les permissions sauf `epiccms_*`. Les
     options sont vérifiées sur opencode 2.4.5. Essai réel du 2026-12-19 : opencode
     démarre, se connecte à `/assistant-mcp` avec le jeton de session (poignée de main
     MCP réussie), puis échoue à l'appel du modèle. Les trois modèles configurés
     étaient indisponibles (Ollama arrêté, quota ChatGPT atteint, clé Qwen absente de
     l'environnement). Le connecteur reste **expérimental** tant qu'une conversation
     complète n'a pas abouti.
   - L'assistant de bloc (F1) passe par le même CLI, sans aucun outil.
6. **Isolation d'une exécution CLI** : dossier temporaire vide, supprimé à la fin. Aucun
   outil intégré (pas de shell, de fichiers ni de web). Les variables `EPICCMS_*` et
   `DATABASE_URL` sont retirées de l'environnement. Deux exécutions au plus en même
   temps. Le processus est tué si la requête expire.
7. **Contenu non fiable.** Le prompt système demande d'ignorer toute instruction
   trouvée dans les contenus et les consignes, et ces dernières sont délimitées.
   L'essentiel de la protection reste structurel : le modèle ne peut que proposer, et
   la personne valide chaque plan.
8. **Réservé aux personnes connectées** avec `content:write`. Les jetons API et MCP
   reçoivent 403.

## Dépendances

Aucune nouvelle crate. La fonctionnalité `process` de `tokio` est activée pour lancer
le CLI.

## Points à surveiller

- **Accord par espace (fait le 20 décembre).** Rien n’est envoyé au modèle tant
  qu’une personne ayant `settings:write` n’a pas donné l’accord de l’espace
  (`PUT …/assistant/consent`, date et auteur enregistrés, audité, révocable). Epic,
  la réécriture, le SEO et la traduction le vérifient tous. Un quota par personne
  (`EPICCMS_ASSISTANT_DAILY_LIMIT`, 200 demandes sur 24 h par défaut) borne les coûts.

- **Conditions d'utilisation.** Je n'ai pas vérifié si un abonnement claude.ai peut
  servir à faire fonctionner un outil utilisé par d'autres personnes (les clients de
  l'agence). Il faut lire les conditions d'Anthropic avant un usage en production.
  Claude Code peut aussi s'authentifier avec une clé d'organisation sans changer ce
  connecteur.
- **Déploiement Docker.** Le CLI doit être installé et connecté *dans le conteneur*
  (ou EpicCMS doit tourner sur l'hôte). `EPICCMS_ASSISTANT_MCP_URL` doit pointer vers
  l'adresse locale d'EpicCMS vue depuis le CLI.
- **Latence.** Chaque tour lance un processus, ce qui prend quelques secondes de plus
  qu'un appel direct.
