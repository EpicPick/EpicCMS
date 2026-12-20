//! Transactional outbox, webhooks and webhook deliveries.
use serde_json::Value;
use sqlx::{FromRow, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct OutboxRow {
    pub id: Uuid,
    pub space_id: Option<Uuid>,
    pub event_type: String,
    pub payload: Value,
    pub attempts: i32,
    pub created_at: OffsetDateTime,
}

pub async fn enqueue<'e>(
    db: impl PgExecutor<'e>,
    space_id: Option<Uuid>,
    event_type: &str,
    payload: &Value,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO outbox (id, space_id, event_type, payload) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(space_id)
        .bind(event_type)
        .bind(payload)
        .execute(db)
        .await?;
    Ok(id)
}

/// Claims due events. Must run inside a transaction: rows stay locked (SKIP LOCKED for
/// concurrent workers) until the transaction commits.
pub async fn claim<'e>(db: impl PgExecutor<'e>, limit: i64) -> Result<Vec<OutboxRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, space_id, event_type, payload, attempts, created_at FROM outbox
         WHERE status = 'pending' AND next_attempt_at <= now()
         ORDER BY next_attempt_at, id LIMIT $1 FOR UPDATE SKIP LOCKED",
    )
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn mark_done<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE outbox SET status = 'done', processed_at = now(), attempts = attempts + 1 WHERE id = $1")
        .bind(id)
        .execute(db)
        .await
        .map(|_| ())
}

/// Schedules a retry with backoff or moves to dead-letter after `max_attempts`.
pub async fn mark_failed<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    error: &str,
    backoff_secs: i64,
    max_attempts: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE outbox SET attempts = attempts + 1, last_error = $2,
            status = CASE WHEN attempts + 1 >= $4 THEN 'dead' ELSE 'pending' END,
            next_attempt_at = now() + make_interval(secs => $3)
         WHERE id = $1",
    )
    .bind(id)
    .bind(error)
    .bind(backoff_secs as f64)
    .bind(max_attempts)
    .execute(db)
    .await
    .map(|_| ())
}

#[derive(Debug, Clone, FromRow, Default)]
pub struct QueueStats {
    pub outbox_pending: i64,
    pub outbox_dead: i64,
    pub deliveries_pending: i64,
    pub deliveries_dead: i64,
}

pub async fn stats<'e>(
    db: impl PgExecutor<'e>,
    space_id: Option<Uuid>,
) -> Result<QueueStats, sqlx::Error> {
    sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM outbox WHERE status = 'pending' AND ($1::uuid IS NULL OR space_id = $1)) AS outbox_pending,
           (SELECT count(*) FROM outbox WHERE status = 'dead' AND ($1::uuid IS NULL OR space_id = $1)) AS outbox_dead,
           (SELECT count(*) FROM webhook_deliveries WHERE status = 'pending' AND ($1::uuid IS NULL OR space_id = $1)) AS deliveries_pending,
           (SELECT count(*) FROM webhook_deliveries WHERE status = 'dead' AND ($1::uuid IS NULL OR space_id = $1)) AS deliveries_dead",
    )
    .bind(space_id)
    .fetch_one(db)
    .await
}

// ---------------------------------------------------------------- webhooks

#[derive(Debug, Clone, FromRow)]
pub struct WebhookRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub name: String,
    pub url: String,
    pub events: Vec<String>,
    pub secret_version: i32,
    pub active: bool,
    pub allow_private_network: bool,
    pub created_at: OffsetDateTime,
}

const WH_COLS: &str =
    "id, space_id, name, url, events, secret_version, active, allow_private_network, created_at";

pub async fn insert_webhook<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    name: &str,
    url: &str,
    events: &[String],
    allow_private_network: bool,
) -> Result<WebhookRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "INSERT INTO webhooks (id, space_id, name, url, events, allow_private_network) VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING {WH_COLS}"
    ))
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(name)
    .bind(url)
    .bind(events)
    .bind(allow_private_network)
    .fetch_one(db)
    .await
}

pub async fn find_webhook<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<WebhookRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {WH_COLS} FROM webhooks WHERE space_id = $1 AND id = $2"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn list_webhooks<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<WebhookRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {WH_COLS} FROM webhooks WHERE space_id = $1 ORDER BY created_at"
    ))
    .bind(space_id)
    .fetch_all(db)
    .await
}

pub async fn active_webhooks_for<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    event: &str,
) -> Result<Vec<WebhookRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {WH_COLS} FROM webhooks WHERE space_id = $1 AND active AND ($2 = ANY(events) OR '*' = ANY(events))"
    ))
    .bind(space_id)
    .bind(event)
    .fetch_all(db)
    .await
}

pub async fn update_webhook<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    name: &str,
    url: &str,
    events: &[String],
    active: bool,
) -> Result<Option<WebhookRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "UPDATE webhooks SET name = $3, url = $4, events = $5, active = $6 WHERE space_id = $1 AND id = $2 RETURNING {WH_COLS}"
    ))
    .bind(space_id)
    .bind(id)
    .bind(name)
    .bind(url)
    .bind(events)
    .bind(active)
    .fetch_optional(db)
    .await
}

pub async fn rotate_webhook_secret<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<WebhookRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "UPDATE webhooks SET secret_version = secret_version + 1 WHERE space_id = $1 AND id = $2 RETURNING {WH_COLS}"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn delete_webhook<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM webhooks WHERE space_id = $1 AND id = $2")
        .bind(space_id)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

#[derive(Debug, Clone, FromRow)]
pub struct DeliveryRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub webhook_id: Uuid,
    pub event_id: Uuid,
    pub event_type: String,
    pub payload: Value,
    pub status: String,
    pub attempts: i32,
    pub next_attempt_at: OffsetDateTime,
    pub last_status_code: Option<i32>,
    pub last_error: Option<String>,
    pub created_at: OffsetDateTime,
    pub delivered_at: Option<OffsetDateTime>,
}

const DL_COLS: &str = "id, space_id, webhook_id, event_id, event_type, payload, status, attempts, next_attempt_at, \
    last_status_code, last_error, created_at, delivered_at";

/// Idempotent per (webhook, event).
pub async fn insert_delivery<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    webhook_id: Uuid,
    event_id: Uuid,
    event_type: &str,
    payload: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO webhook_deliveries (id, space_id, webhook_id, event_id, event_type, payload)
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (webhook_id, event_id) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(webhook_id)
    .bind(event_id)
    .bind(event_type)
    .bind(payload)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn claim_deliveries<'e>(
    db: impl PgExecutor<'e>,
    limit: i64,
) -> Result<Vec<DeliveryRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {DL_COLS} FROM webhook_deliveries WHERE status = 'pending' AND next_attempt_at <= now()
         ORDER BY next_attempt_at, id LIMIT $1 FOR UPDATE SKIP LOCKED"
    ))
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn finish_delivery<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    delivered: bool,
    status_code: Option<i32>,
    error: Option<&str>,
    backoff_secs: i64,
    max_attempts: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE webhook_deliveries SET attempts = attempts + 1, last_status_code = $3, last_error = $4,
            status = CASE WHEN $2 THEN 'delivered' WHEN attempts + 1 >= $6 THEN 'dead' ELSE 'pending' END,
            delivered_at = CASE WHEN $2 THEN now() ELSE NULL END,
            next_attempt_at = now() + make_interval(secs => $5)
         WHERE id = $1",
    )
    .bind(id)
    .bind(delivered)
    .bind(status_code)
    .bind(error)
    .bind(backoff_secs as f64)
    .bind(max_attempts)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn list_deliveries<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    webhook_id: Uuid,
    limit: i64,
) -> Result<Vec<DeliveryRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {DL_COLS} FROM webhook_deliveries WHERE space_id = $1 AND webhook_id = $2 ORDER BY created_at DESC LIMIT $3"
    ))
    .bind(space_id)
    .bind(webhook_id)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn retry_delivery<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE webhook_deliveries SET status = 'pending', next_attempt_at = now(), attempts = 0
         WHERE space_id = $1 AND id = $2 AND status = 'dead'",
    )
    .bind(space_id)
    .bind(id)
    .execute(db)
    .await
    .map(|r| r.rows_affected() > 0)
}

pub async fn recent_failures<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    limit: i64,
) -> Result<Vec<DeliveryRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {DL_COLS} FROM webhook_deliveries WHERE space_id = $1 AND (status = 'dead' OR (status = 'pending' AND attempts > 0))
         ORDER BY created_at DESC LIMIT $2"
    ))
    .bind(space_id)
    .bind(limit)
    .fetch_all(db)
    .await
}
