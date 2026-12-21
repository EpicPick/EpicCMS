//! Media assets and asset folders.
use crate::cursor::Cursor;
use serde_json::Value;
use sqlx::{FromRow, PgExecutor, Postgres, QueryBuilder};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct AssetRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub folder_id: Option<Uuid>,
    pub object_key: String,
    pub filename: String,
    pub declared_mime: Option<String>,
    pub mime: Option<String>,
    pub size_bytes: Option<i64>,
    pub max_bytes: i64,
    pub sha256: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub variants: Option<Value>,
    pub alt: Value,
    pub focus: Option<Value>,
    pub attribution: Option<String>,
    pub status: String,
    pub rejection_reason: Option<String>,
    pub upload_expires_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

const COLS: &str = "id, space_id, folder_id, object_key, filename, declared_mime, mime, size_bytes, max_bytes, sha256, \
    width, height, variants, alt, focus, attribution, status, rejection_reason, upload_expires_at, created_at, updated_at";

/// Lease one image without holding a connection while encoding. A crashed
/// worker's lease expires and the next attempt can reuse the same objects.
pub async fn claim_image<'e>(
    db: impl PgExecutor<'e>,
    lease: Uuid,
) -> Result<Option<AssetRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "UPDATE assets SET variant_lease=$1, variant_retry_at=now()+interval '10 minutes'
         WHERE (space_id,id) IN (
            SELECT a.space_id,a.id FROM assets a JOIN spaces s ON s.id=a.space_id
            WHERE s.archived_at IS NULL AND a.status='ready' AND a.mime IN ('image/jpeg','image/png')
              AND a.variants IS NULL AND (a.variant_retry_at IS NULL OR a.variant_retry_at<=now())
            ORDER BY a.variant_retry_at NULLS FIRST,a.created_at LIMIT 1 FOR UPDATE OF a SKIP LOCKED
         ) RETURNING {COLS}"
    )).bind(lease).fetch_optional(db).await
}

pub async fn finish_image<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
    lease: Uuid,
    variants: Value,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query(
        "UPDATE assets SET variants=$4, variant_lease=NULL, variant_retry_at=NULL
        WHERE space_id=$1 AND id=$2 AND variant_lease=$3 AND status='ready'",
    )
    .bind(space)
    .bind(id)
    .bind(lease)
    .bind(variants)
    .execute(db)
    .await?
    .rows_affected()
        == 1)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_pending<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    space_id: Uuid,
    folder_id: Option<Uuid>,
    object_key: &str,
    filename: &str,
    declared_mime: Option<&str>,
    max_bytes: i64,
    upload_token_hash: &[u8],
    upload_expires_at: OffsetDateTime,
    created_by: Option<Uuid>,
) -> Result<AssetRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "INSERT INTO assets (id, space_id, folder_id, object_key, filename, declared_mime, max_bytes, status,
            upload_token_hash, upload_expires_at, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'pending', $8, $9, $10) RETURNING {COLS}"
    ))
    .bind(id)
    .bind(space_id)
    .bind(folder_id)
    .bind(object_key)
    .bind(filename)
    .bind(declared_mime)
    .bind(max_bytes)
    .bind(upload_token_hash)
    .bind(upload_expires_at)
    .bind(created_by)
    .fetch_one(db)
    .await
}

pub async fn find<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<AssetRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM assets WHERE space_id = $1 AND id = $2"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn find_many<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<AssetRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM assets WHERE space_id = $1 AND id = ANY($2)"
    ))
    .bind(space_id)
    .bind(ids)
    .fetch_all(db)
    .await
}

/// Validates an upload ticket (pending asset, matching token, not expired).
pub async fn find_by_upload_token<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    token_hash: &[u8],
) -> Result<Option<AssetRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM assets WHERE space_id = $1 AND id = $2 AND upload_token_hash = $3
           AND status IN ('pending', 'uploaded') AND upload_expires_at > now()"
    ))
    .bind(space_id)
    .bind(id)
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn mark_uploaded<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    size: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE assets SET status = 'uploaded', size_bytes = $3, updated_at = now() WHERE space_id = $1 AND id = $2")
        .bind(space_id)
        .bind(id)
        .bind(size)
        .execute(db)
        .await
        .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
pub async fn mark_ready<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    mime: &str,
    size: i64,
    sha256: &str,
    width: Option<i32>,
    height: Option<i32>,
) -> Result<AssetRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "UPDATE assets SET status = 'ready', mime = $3, size_bytes = $4, sha256 = $5, width = $6, height = $7,
            upload_token_hash = NULL, upload_expires_at = NULL, updated_at = now()
         WHERE space_id = $1 AND id = $2 RETURNING {COLS}"
    ))
    .bind(space_id)
    .bind(id)
    .bind(mime)
    .bind(size)
    .bind(sha256)
    .bind(width)
    .bind(height)
    .fetch_one(db)
    .await
}

pub async fn mark_rejected<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    reason: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE assets SET status = 'rejected', rejection_reason = $3, upload_token_hash = NULL, updated_at = now()
         WHERE space_id = $1 AND id = $2",
    )
    .bind(space_id)
    .bind(id)
    .bind(reason)
    .execute(db)
    .await
    .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
pub async fn update_meta<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    alt: &Value,
    focus: Option<&Value>,
    attribution: Option<&str>,
    folder_id: Option<Uuid>,
    filename: &str,
) -> Result<AssetRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "UPDATE assets SET alt = $3, attribution = $4, folder_id = $5, filename = $6, focus = $7, updated_at = now()
         WHERE space_id = $1 AND id = $2 RETURNING {COLS}"
    ))
    .bind(space_id)
    .bind(id)
    .bind(alt)
    .bind(attribution)
    .bind(folder_id)
    .bind(filename)
    .bind(focus)
    .fetch_one(db)
    .await
}

pub async fn archive<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("UPDATE assets SET status = 'archived', updated_at = now() WHERE space_id = $1 AND id = $2 AND status <> 'archived'")
        .bind(space_id)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

#[derive(Debug, Default, Clone)]
pub struct AssetFilter {
    pub folder_id: Option<Uuid>,
    pub query: Option<String>,
    pub mime_prefix: Option<String>,
    pub cursor: Option<Cursor>,
    pub limit: i64,
}

pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    f: &AssetFilter,
) -> Result<Vec<AssetRow>, sqlx::Error> {
    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(format!(
        "SELECT {COLS} FROM assets WHERE status = 'ready' AND space_id = "
    ));
    qb.push_bind(space_id);
    if let Some(fid) = f.folder_id {
        qb.push(" AND folder_id = ").push_bind(fid);
    }
    if let Some(q) = &f.query {
        let like = format!(
            "%{}%",
            q.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        qb.push(" AND (filename ILIKE ")
            .push_bind(like.clone())
            .push(" OR alt::text ILIKE ")
            .push_bind(like)
            .push(")");
    }
    if let Some(m) = &f.mime_prefix {
        qb.push(" AND mime LIKE ").push_bind(format!("{m}%"));
    }
    if let Some(c) = f.cursor {
        qb.push(" AND (created_at, id) < (")
            .push_bind(c.ts)
            .push(", ")
            .push_bind(c.id)
            .push(")");
    }
    qb.push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(f.limit);
    qb.build_query_as().fetch_all(db).await
}

#[derive(Debug, Clone, FromRow)]
pub struct AssetFolderRow {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub created_at: OffsetDateTime,
}

pub async fn insert_folder<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    parent_id: Option<Uuid>,
    name: &str,
) -> Result<AssetFolderRow, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO asset_folders (id, space_id, parent_id, name) VALUES ($1, $2, $3, $4)
         RETURNING id, parent_id, name, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(parent_id)
    .bind(name)
    .fetch_one(db)
    .await
}

pub async fn list_folders<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<AssetFolderRow>, sqlx::Error> {
    sqlx::query_as("SELECT id, parent_id, name, created_at FROM asset_folders WHERE space_id = $1 ORDER BY name")
        .bind(space_id)
        .fetch_all(db)
        .await
}

/// True when a currently published revision references the asset (public exposure rule).
pub async fn is_publicly_referenced<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM relations r JOIN content_locales cl
            ON cl.published_revision_id = r.source_revision_id AND NOT cl.archived
         WHERE r.space_id = $1 AND r.target_kind = 'asset' AND r.target_id = $2)",
    )
    .bind(space_id)
    .bind(id)
    .fetch_one(db)
    .await
}
