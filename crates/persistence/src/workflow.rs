//! Idempotency keys, preview sessions and publication requests (agent approvals).
use serde_json::Value;
use sqlx::{FromRow, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

pub async fn editorial<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    exclusive: bool,
) -> Result<(i32, Value), sqlx::Error> {
    // Publishing already holds the locale lock. Never wait for a settings
    // transaction which might itself need that locale to reset its state.
    let query = if exclusive {
        "SELECT editorial_version, editorial_steps FROM spaces WHERE id=$1 FOR UPDATE"
    } else {
        "SELECT editorial_version, editorial_steps FROM spaces WHERE id=$1 FOR KEY SHARE NOWAIT"
    };
    sqlx::query_as(query).bind(space).fetch_one(db).await
}

pub async fn replace_editorial(
    tx: &mut crate::Tx<'_>,
    space: Uuid,
    steps: Value,
) -> Result<i32, sqlx::Error> {
    let version=sqlx::query_scalar("UPDATE spaces SET editorial_steps=$2,editorial_version=editorial_version+1 WHERE id=$1 RETURNING editorial_version")
        .bind(space).bind(steps).fetch_one(&mut **tx).await?;
    sqlx::query("UPDATE content_locales SET workflow_state='draft' WHERE space_id=$1 AND workflow_state<>'draft'")
        .bind(space).execute(&mut **tx).await?;
    sqlx::query("UPDATE campaign_items SET workflow_state='draft' WHERE space_id=$1")
        .bind(space)
        .execute(&mut **tx)
        .await?;
    Ok(version)
}

#[derive(Debug, Clone, FromRow)]
pub struct IdempotencyRow {
    pub request_hash: String,
    pub response: Value,
}

pub async fn find_idempotency<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    actor_key: &str,
    key: &str,
) -> Result<Option<IdempotencyRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT request_hash, response FROM idempotency_keys
         WHERE space_id = $1 AND actor_key = $2 AND key = $3 AND created_at > now() - interval '24 hours'",
    )
    .bind(space_id)
    .bind(actor_key)
    .bind(key)
    .fetch_optional(db)
    .await
}

pub async fn store_idempotency<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    actor_key: &str,
    key: &str,
    request_hash: &str,
    response: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO idempotency_keys (space_id, actor_key, key, request_hash, response) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (space_id, actor_key, key) DO UPDATE SET request_hash = EXCLUDED.request_hash,
           response = EXCLUDED.response, created_at = now()",
    )
    .bind(space_id)
    .bind(actor_key)
    .bind(key)
    .bind(request_hash)
    .bind(response)
    .execute(db)
    .await
    .map(|_| ())
}

// ---------------------------------------------------------------- preview sessions

#[derive(Debug, Clone, FromRow)]
pub struct PreviewSessionRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub item_id: Uuid,
    pub locale: String,
    pub expires_at: OffsetDateTime,
    pub campaign_id: Option<Uuid>,
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_preview_session<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    token_hash: &[u8],
    created_by_kind: &str,
    created_by: Option<Uuid>,
    expires_at: OffsetDateTime,
    campaign_id: Option<Uuid>,
    review_link: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO preview_sessions (id, space_id, item_id, locale, token_hash, created_by_kind, created_by, expires_at, campaign_id,review_link_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9,$10)",
    )
    .bind(id)
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .bind(token_hash)
    .bind(created_by_kind)
    .bind(created_by)
    .bind(expires_at)
    .bind(campaign_id)
    .bind(review_link)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn find_preview_session<'e>(
    db: impl PgExecutor<'e>,
    token_hash: &[u8],
) -> Result<Option<PreviewSessionRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, space_id, item_id, locale, expires_at, campaign_id FROM preview_sessions WHERE token_hash = $1 AND expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn purge_preview_sessions<'e>(db: impl PgExecutor<'e>) -> Result<u64, sqlx::Error> {
    sqlx::query("DELETE FROM preview_sessions WHERE expires_at < now() - interval '1 day'")
        .execute(db)
        .await
        .map(|r| r.rows_affected())
}

// ---------------------------------------------------------------- publication requests

#[derive(Debug, Clone, FromRow)]
pub struct PublicationRequestRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub item_id: Uuid,
    pub item_name: String,
    pub locale: String,
    pub revision_id: Uuid,
    pub revision_number: i32,
    pub content_hash: String,
    pub requested_by_kind: String,
    pub requested_by: Option<Uuid>,
    pub requested_label: String,
    pub note: Option<String>,
    pub status: String,
    pub decided_by: Option<Uuid>,
    pub decided_at: Option<OffsetDateTime>,
    pub expires_at: OffsetDateTime,
    pub created_at: OffsetDateTime,
}

const PR_SELECT: &str = "SELECT p.id, p.space_id, p.item_id, i.name AS item_name, p.locale, p.revision_id, p.revision_number,
    p.content_hash, p.requested_by_kind, p.requested_by, p.requested_label, p.note,
    CASE WHEN p.status IN ('pending', 'approved') AND p.expires_at < now() THEN 'expired' ELSE p.status END AS status,
    p.decided_by, p.decided_at, p.expires_at, p.created_at
    FROM publication_requests p JOIN content_items i ON i.id = p.item_id";

pub struct NewPublicationRequest<'a> {
    pub space_id: Uuid,
    pub item_id: Uuid,
    pub locale: &'a str,
    pub revision_id: Uuid,
    pub revision_number: i32,
    pub content_hash: &'a str,
    pub requested_by_kind: &'a str,
    pub requested_by: Option<Uuid>,
    pub requested_label: &'a str,
    pub note: Option<&'a str>,
    pub expires_at: OffsetDateTime,
}

pub async fn insert_publication_request<'e>(
    db: impl PgExecutor<'e>,
    r: NewPublicationRequest<'_>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO publication_requests (id, space_id, item_id, locale, revision_id, revision_number, content_hash,
            requested_by_kind, requested_by, requested_label, note, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(r.space_id)
    .bind(r.item_id)
    .bind(r.locale)
    .bind(r.revision_id)
    .bind(r.revision_number)
    .bind(r.content_hash)
    .bind(r.requested_by_kind)
    .bind(r.requested_by)
    .bind(r.requested_label)
    .bind(r.note)
    .bind(r.expires_at)
    .execute(db)
    .await?;
    Ok(id)
}

pub async fn find_publication_request<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<PublicationRequestRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "{PR_SELECT} WHERE p.space_id = $1 AND p.id = $2"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn list_publication_requests<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    status: Option<&str>,
    limit: i64,
) -> Result<Vec<PublicationRequestRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT * FROM ({PR_SELECT} WHERE p.space_id = $1) q WHERE ($2::text IS NULL OR q.status = $2)
         ORDER BY q.created_at DESC LIMIT $3"
    ))
    .bind(space_id)
    .bind(status)
    .bind(limit)
    .fetch_all(db)
    .await
}

/// A valid approval for exactly this revision and content hash.
pub async fn find_valid_approval<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    revision_id: Uuid,
    content_hash: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM publication_requests WHERE space_id = $1 AND revision_id = $2 AND content_hash = $3
           AND status = 'approved' AND expires_at > now() ORDER BY decided_at DESC LIMIT 1",
    )
    .bind(space_id)
    .bind(revision_id)
    .bind(content_hash)
    .fetch_optional(db)
    .await
}

pub async fn decide_publication_request<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    status: &str,
    decided_by: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE publication_requests SET status = $3, decided_by = COALESCE($4, decided_by), decided_at = now()
         WHERE space_id = $1 AND id = $2 AND status IN ('pending', 'approved') AND expires_at > now()",
    )
    .bind(space_id)
    .bind(id)
    .bind(status)
    .bind(decided_by)
    .execute(db)
    .await
    .map(|r| r.rows_affected() > 0)
}
