//! Content folders (tree without cycles, materialised path).
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct FolderRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub slug: String,
    pub path: String,
    pub created_at: DateTime<Utc>,
}

const COLS: &str = "id, space_id, parent_id, name, slug, path, created_at";

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    space_id: Uuid,
    parent_id: Option<Uuid>,
    name: &str,
    slug: &str,
    path: &str,
) -> Result<FolderRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "INSERT INTO folders (id, space_id, parent_id, name, slug, path) VALUES ($1, $2, $3, $4, $5, $6) RETURNING {COLS}"
    ))
    .bind(id)
    .bind(space_id)
    .bind(parent_id)
    .bind(name)
    .bind(slug)
    .bind(path)
    .fetch_one(db)
    .await
}

pub async fn find<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<FolderRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM folders WHERE space_id = $1 AND id = $2"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<FolderRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM folders WHERE space_id = $1 ORDER BY path"
    ))
    .bind(space_id)
    .fetch_all(db)
    .await
}

/// Moves/renames a folder and rewrites the paths of its whole subtree.
#[allow(clippy::too_many_arguments)]
pub async fn update<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    parent_id: Option<Uuid>,
    name: &str,
    slug: &str,
    old_path: &str,
    new_path: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "WITH me AS (UPDATE folders SET parent_id = $3, name = $4, slug = $5, path = $7 WHERE space_id = $1 AND id = $2)
         UPDATE folders SET path = $7 || substr(path, length($6) + 1)
         WHERE space_id = $1 AND id <> $2 AND path LIKE $6 || '/%'",
    )
    .bind(space_id)
    .bind(id)
    .bind(parent_id)
    .bind(name)
    .bind(slug)
    .bind(old_path)
    .bind(new_path)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn is_empty<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM folders WHERE space_id = $1 AND parent_id = $2)
            AND NOT EXISTS (SELECT 1 FROM content_items WHERE space_id = $1 AND folder_id = $2 AND archived_at IS NULL)",
    )
    .bind(space_id)
    .bind(id)
    .fetch_one(db)
    .await
}

pub async fn delete<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM folders WHERE space_id = $1 AND id = $2")
        .bind(space_id)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}
