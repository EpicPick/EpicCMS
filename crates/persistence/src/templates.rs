//! Page templates of a space (every query is scoped by `space_id`).
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct TemplateRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub content_type: String,
    pub document: Value,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const COLS: &str = "id, space_id, key, name, description, category, content_type, document, created_by, created_at, updated_at";

pub struct NewTemplate<'a> {
    pub id: Uuid,
    pub key: &'a str,
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub category: Option<&'a str>,
    pub content_type: &'a str,
    pub document: &'a Value,
    pub created_by: Option<Uuid>,
}

pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<TemplateRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM content_templates WHERE space_id = $1 ORDER BY category NULLS LAST, name"
    ))
    .bind(space_id)
    .fetch_all(db)
    .await
}

/// Finds a template by key or id.
pub async fn find<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    key_or_id: &str,
) -> Result<Option<TemplateRow>, sqlx::Error> {
    let id = Uuid::parse_str(key_or_id).ok();
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM content_templates WHERE space_id = $1 AND (key = $2 OR id = $3)"
    ))
    .bind(space_id)
    .bind(key_or_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    t: &NewTemplate<'_>,
) -> Result<TemplateRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "INSERT INTO content_templates (id, space_id, key, name, description, category, content_type, document, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING {COLS}"
    ))
    .bind(t.id)
    .bind(space_id)
    .bind(t.key)
    .bind(t.name)
    .bind(t.description)
    .bind(t.category)
    .bind(t.content_type)
    .bind(t.document)
    .bind(t.created_by)
    .fetch_one(db)
    .await
}

pub async fn delete<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM content_templates WHERE space_id = $1 AND id = $2")
        .bind(space_id)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

pub async fn set_space_template<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    is_template: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE spaces SET is_template = $2 WHERE id = $1")
        .bind(space_id)
        .bind(is_template)
        .execute(db)
        .await
        .map(|_| ())
}

/// Serialize quota checks across concurrent inserts in the same space.
pub async fn count_for_insert(
    db: &mut sqlx::PgConnection,
    space_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query("SELECT id FROM spaces WHERE id=$1 FOR UPDATE")
        .bind(space_id)
        .fetch_one(&mut *db)
        .await?;
    sqlx::query_scalar("SELECT count(*) FROM content_templates WHERE space_id=$1")
        .bind(space_id)
        .fetch_one(db)
        .await
}
