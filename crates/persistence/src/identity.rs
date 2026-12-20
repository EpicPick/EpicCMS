//! Users, sessions and API credentials.
use sqlx::{FromRow, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub password_hash: Option<String>,
    pub is_instance_admin: bool,
    pub status: String,
    pub created_at: OffsetDateTime,
    pub last_login_at: Option<OffsetDateTime>,
}

const USER_COLS: &str =
    "id, email, display_name, password_hash, is_instance_admin, status, created_at, last_login_at";

pub async fn insert_user<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    email: &str,
    display_name: &str,
    password_hash: Option<&str>,
    is_instance_admin: bool,
) -> Result<UserRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "INSERT INTO users (id, email, display_name, password_hash, is_instance_admin)
         VALUES ($1, $2, $3, $4, $5) RETURNING {USER_COLS}"
    ))
    .bind(id)
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
    .bind(is_instance_admin)
    .fetch_one(db)
    .await
}

pub async fn find_user_by_email<'e>(
    db: impl PgExecutor<'e>,
    email: &str,
) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {USER_COLS} FROM users WHERE email = $1"
    ))
    .bind(email)
    .fetch_optional(db)
    .await
}

pub async fn find_user<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!("SELECT {USER_COLS} FROM users WHERE id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn set_password<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(id)
        .bind(hash)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn touch_login<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET last_login_at = now() WHERE id = $1")
        .bind(id)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn count_users<'e>(db: impl PgExecutor<'e>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(db)
        .await
}

// ---------------------------------------------------------------- sessions

#[derive(Debug, Clone, FromRow)]
pub struct SessionRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub csrf_token: String,
    pub expires_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_session<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    token_hash: &[u8],
    user_id: Uuid,
    csrf_token: &str,
    expires_at: OffsetDateTime,
    user_agent: Option<&str>,
    ip: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO sessions (id, token_hash, user_id, csrf_token, expires_at, user_agent, ip)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(token_hash)
    .bind(user_id)
    .bind(csrf_token)
    .bind(expires_at)
    .bind(user_agent)
    .bind(ip)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn find_session<'e>(
    db: impl PgExecutor<'e>,
    token_hash: &[u8],
) -> Result<Option<SessionRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, csrf_token, expires_at, last_seen_at FROM sessions
         WHERE token_hash = $1 AND expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

/// Sliding expiration, bounded by the caller.
pub async fn touch_session<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    expires_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET last_seen_at = now(), expires_at = $2 WHERE id = $1")
        .bind(id)
        .bind(expires_at)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn delete_session<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE id = $1")
        .bind(id)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn delete_expired_sessions<'e>(db: impl PgExecutor<'e>) -> Result<u64, sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE expires_at < now()")
        .execute(db)
        .await
        .map(|r| r.rows_affected())
}

// ---------------------------------------------------------------- credentials

#[derive(Debug, Clone, FromRow)]
pub struct CredentialRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub kind: String,
    pub name: String,
    pub token_prefix: String,
    pub scopes: Vec<String>,
    pub created_by: Option<Uuid>,
    pub created_at: OffsetDateTime,
    pub expires_at: Option<OffsetDateTime>,
    pub revoked_at: Option<OffsetDateTime>,
    pub last_used_at: Option<OffsetDateTime>,
}

const CRED_COLS: &str = "id, space_id, kind, name, token_prefix, scopes, created_by, created_at, expires_at, revoked_at, last_used_at";

#[allow(clippy::too_many_arguments)]
pub async fn insert_credential<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    space_id: Uuid,
    kind: &str,
    name: &str,
    token_hash: &[u8],
    token_prefix: &str,
    scopes: &[String],
    created_by: Option<Uuid>,
    expires_at: Option<OffsetDateTime>,
) -> Result<CredentialRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "INSERT INTO api_credentials (id, space_id, kind, name, token_hash, token_prefix, scopes, created_by, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING {CRED_COLS}"
    ))
    .bind(id)
    .bind(space_id)
    .bind(kind)
    .bind(name)
    .bind(token_hash)
    .bind(token_prefix)
    .bind(scopes)
    .bind(created_by)
    .bind(expires_at)
    .fetch_one(db)
    .await
}

/// Active (not revoked, not expired) credential by token hash.
pub async fn find_active_credential<'e>(
    db: impl PgExecutor<'e>,
    token_hash: &[u8],
) -> Result<Option<CredentialRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {CRED_COLS} FROM api_credentials
         WHERE token_hash = $1 AND oauth_issuer IS NULL AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())"
    ))
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn touch_credential<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    // Only write when stale to avoid a write per request.
    sqlx::query(
        "UPDATE api_credentials SET last_used_at = now()
         WHERE id = $1 AND space_id=$2 AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')",
    )
    .bind(id)
    .bind(space)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn list_credentials<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<CredentialRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {CRED_COLS} FROM api_credentials WHERE space_id = $1 ORDER BY created_at DESC"
    ))
    .bind(space_id)
    .fetch_all(db)
    .await
}

pub async fn revoke_credential<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("UPDATE api_credentials SET revoked_at = now() WHERE space_id = $1 AND id = $2 AND revoked_at IS NULL")
        .bind(space_id)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}
