# Agents MCP

- Point d'accès : `<CMS>/mcp` (Streamable HTTP, sans session, réponses JSON).
- Créer un jeton MCP (Paramètres → Jetons ou page Agents), scopes minimaux, sans `content:publish` recommandé.
- Claude Code : `claude mcp add --transport http epiccms http://localhost:8080/mcp --header "Authorization: Bearer ecms_mcp_…"`.
- 26 outils (list_spaces … export_space), ressources `epiccms://spaces/{space}/schemas|guidelines|contents/{id}`,
  prompts `create_page`, `translate_content`, `seo_audit`.
- Contrat de mutation : `expected_revision`, `dry_run`, `idempotency_key`. Publication : scope + politique d'espace
  (`forbidden` par défaut, `approval_required` = approbation humaine liée à la révision et à son hash).
- [OAuth 2.1 optionnel](../runbooks/federation.md) : découverte via le défi `WWW-Authenticate` de `/mcp`, puis `/.well-known/oauth-protected-resource/mcp`. Le serveur d’autorisation externe doit prendre en charge le paramètre `resource` et PKCE S256.
