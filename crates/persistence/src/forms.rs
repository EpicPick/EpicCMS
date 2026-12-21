//! Answers to forms (every query is scoped by `space_id`, except the retention purge).
use crate::cursor::Cursor;
use serde_json::Value;
use sqlx::{FromRow, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct SubmissionRow {
    pub id: Uuid,
    pub item_id: Uuid,
    pub block_id: Uuid,
    pub form: String,
    pub path: String,
    pub locale: String,
    pub answers: Value,
    pub read_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

const COLS: &str = "id, item_id, block_id, form, path, locale, answers, read_at, created_at";

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    s: &SubmissionRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO form_submissions (id, space_id, item_id, block_id, form, path, locale, answers)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(s.id)
    .bind(space)
    .bind(s.item_id)
    .bind(s.block_id)
    .bind(&s.form)
    .bind(&s.path)
    .bind(&s.locale)
    .bind(&s.answers)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    block: Option<Uuid>,
    after: Option<Cursor>,
    limit: i64,
) -> Result<Vec<SubmissionRow>, sqlx::Error> {
    let (ts, id) = after.map(|c| (Some(c.ts), Some(c.id))).unwrap_or_default();
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM form_submissions
         WHERE space_id = $1 AND ($2::uuid IS NULL OR block_id = $2)
           AND ($3::timestamptz IS NULL OR (created_at, id) < ($3, $4))
         ORDER BY created_at DESC, id DESC LIMIT $5"
    ))
    .bind(space)
    .bind(block)
    .bind(ts)
    .bind(id)
    .bind(limit)
    .fetch_all(db)
    .await
}

#[derive(Debug, Clone, FromRow)]
pub struct FormRow {
    pub block_id: Uuid,
    pub item_id: Uuid,
    pub form: String,
    pub path: String,
    pub total: i64,
    pub unread: i64,
}

/// Forms that received answers, the most recent first, under their latest name.
pub async fn forms<'e>(db: impl PgExecutor<'e>, space: Uuid) -> Result<Vec<FormRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT block_id,
                (array_agg(item_id ORDER BY created_at DESC))[1] AS item_id,
                (array_agg(form ORDER BY created_at DESC))[1] AS form,
                (array_agg(path ORDER BY created_at DESC))[1] AS path,
                count(*) AS total, count(*) FILTER (WHERE read_at IS NULL) AS unread
         FROM form_submissions WHERE space_id = $1
         GROUP BY block_id ORDER BY max(created_at) DESC LIMIT 200",
    )
    .bind(space)
    .fetch_all(db)
    .await
}

pub async fn set_read<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
    read: bool,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE form_submissions SET read_at = CASE WHEN $3 THEN COALESCE(read_at, now()) END
         WHERE space_id = $1 AND id = $2",
    )
    .bind(space)
    .bind(id)
    .bind(read)
    .execute(db)
    .await
    .map(|r| r.rows_affected() > 0)
}

pub async fn delete<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM form_submissions WHERE space_id = $1 AND id = $2")
        .bind(space)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

/// Answers received in the last hour, to stop a flood from filling the database.
pub async fn recent<'e>(db: impl PgExecutor<'e>, space: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM form_submissions
         WHERE space_id = $1 AND created_at > now() - interval '1 hour'",
    )
    .bind(space)
    .fetch_one(db)
    .await
}

/// Personal data is not kept forever.
pub async fn purge<'e>(db: impl PgExecutor<'e>, days: i32) -> Result<u64, sqlx::Error> {
    sqlx::query("DELETE FROM form_submissions WHERE created_at < now() - make_interval(days => $1)")
        .bind(days)
        .execute(db)
        .await
        .map(|r| r.rows_affected())
}
