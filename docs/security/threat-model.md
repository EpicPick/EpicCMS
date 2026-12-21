# Modèle de menaces (synthèse)

| Menace | Mesures | Tests |
|---|---|---|
| Fuite inter-espaces / IDOR | `space_id` dans toutes les requêtes, FK composites, 404 sans divulgation, jetons liés à un espace | `crates/api/tests/isolation.rs` |
| Brouillon exposé | Delivery joint uniquement `published_revision_id` ; Preview = jeton court dédié | `content_lifecycle.rs`, `preview_webhooks.rs` |
| Élévation de privilèges | RBAC, scopes ⊆ créateur, éditeur sans publication, agents sans approbation | `security.rs`, `mcp_e2e.rs` |
| CSRF | Cookie HttpOnly SameSite=Strict + en-tête X-CSRF-Token | `security.rs` |
| XSS | AST richtext à liste blanche, liens sûrs, aucun `innerHTML` de contenu, CSP stricte (hash), médias `nosniff`+`sandbox` | `security.rs`, Playwright |
| Fichiers malveillants | Type réel par signature, SVG/HTML/exécutables refusés, taille/dimensions bornées, SHA-256 | `security.rs` |
| SSRF webhooks | Schémas http(s), IP privées/metadata bloquées, DNS revérifié et épinglé, pas de redirection | `preview_webhooks.rs`, unitaires |
| postMessage forgé | Vérif. origine, fenêtre source, session, version, type (des deux côtés) | Playwright `security.spec.ts` |
| Injection via contenu (agents) | Contenu marqué donnée non fiable, aucun outil SQL/shell | instructions MCP |
| Formulaires publics | Contrôle selon le formulaire publié, piège, délai, 10/min par adresse et 500/h par espace, CSV neutralisé, réponses réservées à `submissions:read` | `forms.rs` |
| Faux comptages d’un test A/B | Totaux seulement, objectif vérifié, montant plafonné, 60/min par adresse ; risque résiduel accepté et documenté | `experiments.rs` |
| Lien de relecture divulgué | Jeton haché, un seul brouillon, expiration, révocation, aucune écriture de contenu | `client_reviews.rs` |
| Brute force / abus | Argon2id, limites de débit par jeton/IP, tailles max | — |
| Répudiation | Audit append-only (trigger), acteur humain/API/MCP, request_id | tests d'audit |

Limites : pas d'audit externe, pas de RLS PostgreSQL, pas d'OIDC/OAuth (phase 4).
