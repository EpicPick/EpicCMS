# Connexion d’entreprise et isolation des espaces

Les trois options sont indépendantes. Les sessions locales et les jetons MCP privés
restent disponibles. Tester les changements sur une instance isolée avant déploiement.

## Fournisseurs HTTPS

Définir `EPICCMS_PUBLIC_URL` sur l’origine HTTPS publique, activer
`EPICCMS_COOKIE_SECURE=true` et indiquer dans `EPICCMS_FEDERATION_FILE` le
chemin d’un fichier JSON lisible uniquement par le processus serveur, hors dépôt
et hors répertoire web. Redémarrer après modification. Omettre la section inutilisée.
Remplacer tous les exemples ci-dessous, notamment les deux secrets distincts.

```json
{
  "oidc": {
    "issuer": "https://id.example.org",
    "authorization_endpoint": "https://id.example.org/authorize",
    "token_endpoint": "https://id.example.org/token",
    "jwks_uri": "https://id.example.org/jwks",
    "client_id": "epiccms-web",
    "client_secret": "<secret du client web>",
    "users": {"<sub>": "<UUID du compte EpicCMS actif>"}
  },
  "oauth": {
    "issuer": "https://id.example.org",
    "introspection_endpoint": "https://id.example.org/introspect",
    "client_id": "epiccms-resource",
    "client_secret": "<secret d’introspection>"
  }
}
```

### OIDC

Enregistrer le retour exact `https://cms.example.org/api/v1/auth/oidc/callback`.
Le client confidentiel utilise `client_secret_basic`, le flux code, `openid`,
PKCE S256 et `response_mode=form_post`. Autoriser le POST intersite sur ce
chemin au niveau du proxy, sans journaliser les corps ni les cookies.
La tentative est liée au navigateur pendant cinq minutes et consommée une fois.
Prévoir un ID token RS256 avec `kid`, une seule audience chaîne correspondant au
client, `iss`, `sub`, `iat`, `exp` et `nonce`. Synchroniser les horloges.
L’association se fait par sujet, jamais automatiquement par adresse électronique.
Le bouton **Connexion avec mon organisation** crée une session EpicCMS normale.
Retirer une association empêche les connexions futures ; révoquer également
les sessions locales existantes lors d’un départ.

### OAuth 2.1 pour MCP

Configurer chez le fournisseur le flux code avec PKCE S256, le consentement,
les URI de retour exactes et la ressource `https://cms.example.org/mcp`.
EpicCMS publie `/.well-known/oauth-protected-resource/mcp`. Le fournisseur doit
publier ses métadonnées et accepter l’introspection RFC 7662 avec authentification
HTTP Basic. Chaque réponse positive doit inclure `active: true`, `iss`, `aud`
(la ressource, ou une liste la contenant), `exp`, `token_type: "Bearer"`,
`client_id`, `sub`, `space_id` (UUID attribué par le fournisseur) et `scope`
(permissions EpicCMS séparées par des espaces). `nbf` est vérifié si présent.
Le préfixe `ecms_` est réservé aux jetons locaux.

Dans **Paramètres → Jetons API**, créer une autorisation MCP, cocher
**Autoriser un client OAuth 2.1**, saisir le client et le sujet du jeton,
limiter les permissions et choisir la durée. L’API accepte le champ
`oauth: {clientId, subject}` sur la création de jeton MCP ; `secret` est alors vide.
Révoquer la ligne pour couper l’accès dès la prochaine requête ou avant de la
remplacer. Une indisponibilité du fournisseur empêche les accès fédérés.

## PostgreSQL RLS

Exécuter `epiccms migrate` comme propriétaire. Utiliser un autre rôle pour
`epiccms serve`, sans appartenance au rôle propriétaire et sans `BYPASSRLS`.
Exemple à adapter par l’administrateur PostgreSQL, dans la base dédiée :

```sql
CREATE ROLE epiccms_http LOGIN NOSUPERUSER NOBYPASSRLS;
GRANT USAGE ON SCHEMA public TO epiccms_http;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO epiccms_http;
REVOKE ALL ON _sqlx_migrations FROM epiccms_http;
REVOKE UPDATE, DELETE ON content_revisions, audit_events, editorial_events FROM epiccms_http;
```

Configurer l’authentification du rôle par le gestionnaire de secrets. Réappliquer
les droits aux nouvelles tables après migration. Côté HTTP, définir `DATABASE_URL`
pour ce rôle, `EPICCMS_RLS=1`, `EPICCMS_AUTO_MIGRATE=false` et
`EPICCMS_EMBEDDED_WORKER=false`. Lancer `epiccms worker` séparément avec le
rôle propriétaire, sans `EPICCMS_RLS`. Réserver également le propriétaire aux
migrations et à l’initialisation. Utiliser une connexion PostgreSQL directe ou
un pool en mode session : le mode transaction de PgBouncer est incompatible.

Les politiques de `0012_space_rls.sql` protègent les données éditoriales,
médias, événements, webhooks et journaux par `space_id`. Sans contexte,
aucune ligne protégée n’est visible ; l’insertion d’audit global reste autorisée.
Les comptes, sessions, espaces, adhésions, identifiants API et tickets d’aperçu
servent à déterminer le contexte et restent contrôlés par les services.
SQLx remplace le contexte sur chaque connexion nouvelle ou réutilisée avant
la première requête, y compris au début d’une transaction. Cette protection
cible les oublis de filtre SQL ; un client disposant d’un accès SQL direct au
rôle HTTP pourrait modifier le paramètre de session.
