CREATE TABLE oidc_logins (
    state_hash bytea PRIMARY KEY,
    browser_hash bytea NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '5 minutes'
);
CREATE INDEX oidc_expiry ON oidc_logins(expires_at);

ALTER TABLE api_credentials
    ADD COLUMN oauth_issuer text,
    ADD COLUMN oauth_client text,
    ADD COLUMN oauth_subject text;
CREATE UNIQUE INDEX mcp_oauth_binding ON api_credentials(space_id,oauth_issuer,oauth_client,oauth_subject)
    WHERE oauth_issuer IS NOT NULL AND revoked_at IS NULL;
