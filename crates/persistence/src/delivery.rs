//! Read models for the Content Delivery API (published only) and the Preview API (drafts).
use crate::cursor::Cursor;
use serde_json::Value;
use sqlx::{FromRow, PgExecutor, Postgres, QueryBuilder};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct ResolvedRow {
    pub item_id: Uuid,
    pub content_type: String,
    pub name: String,
    pub locale: String,
    pub path: String,
    pub revision_id: Uuid,
    pub revision_number: i32,
    pub content: Value,
    pub content_hash: String,
    pub published_at: Option<OffsetDateTime>,
    pub updated_at: OffsetDateTime,
}

/// The internal item name tracks the latest draft. Derive public names from
/// the published translation, including for embedded references and lists.
const PUBLISHED: &str = "SELECT cl.item_id, d.key AS content_type,
        COALESCE(CASE WHEN jsonb_typeof(r.content #> '{fields,title}') = 'string'
            THEN NULLIF(btrim(r.content #>> '{fields,title}'), '') END, cl.path) AS name,
        cl.locale, cl.path, r.id AS revision_id,
        r.revision_number, r.content, r.content_hash, cl.published_at, r.created_at AS updated_at
    FROM content_locales cl
    JOIN content_revisions r ON r.id = cl.published_revision_id
    JOIN content_items i ON i.id = cl.item_id
    JOIN component_definitions d ON d.id = i.content_type_id
    WHERE cl.published_revision_id IS NOT NULL AND NOT cl.archived AND cl.space_id = ";

pub async fn published_by_path<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    locale: &str,
    path: &str,
) -> Result<Option<ResolvedRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "{PUBLISHED} $1 AND cl.locale = $2 AND cl.path = $3"
    ))
    .bind(space_id)
    .bind(locale)
    .bind(path)
    .fetch_optional(db)
    .await
}

pub async fn published_by_id<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
) -> Result<Option<ResolvedRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "{PUBLISHED} $1 AND cl.item_id = $2 AND cl.locale = $3"
    ))
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .fetch_optional(db)
    .await
}

/// Published rows for several items in several candidate locales (relation resolution).
pub async fn published_many<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_ids: &[Uuid],
    locales: &[String],
) -> Result<Vec<ResolvedRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "{PUBLISHED} $1 AND cl.item_id = ANY($2) AND cl.locale = ANY($3)"
    ))
    .bind(space_id)
    .bind(item_ids)
    .bind(locales)
    .fetch_all(db)
    .await
}

pub async fn published_list<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    locale: &str,
    content_type: Option<&str>,
    path_prefix: Option<&str>,
    cursor: Option<Cursor>,
    limit: i64,
) -> Result<Vec<ResolvedRow>, sqlx::Error> {
    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(PUBLISHED);
    qb.push_bind(space_id)
        .push(" AND cl.locale = ")
        .push_bind(locale.to_string());
    if let Some(t) = content_type {
        qb.push(" AND d.key = ").push_bind(t.to_string());
    }
    if let Some(p) = path_prefix {
        qb.push(" AND cl.path LIKE ")
            .push_bind(format!("{}/%", p.trim_end_matches('/')));
    }
    if let Some(c) = cursor {
        qb.push(" AND (cl.published_at, cl.item_id) < (")
            .push_bind(c.ts)
            .push(", ")
            .push_bind(c.id)
            .push(")");
    }
    qb.push(" ORDER BY cl.published_at DESC, cl.item_id DESC LIMIT ")
        .push_bind(limit);
    qb.build_query_as().fetch_all(db).await
}

#[derive(Debug, Clone, FromRow)]
pub struct SitemapRow {
    pub item_id: Uuid,
    pub locale: String,
    pub path: String,
    pub published_at: Option<OffsetDateTime>,
    pub robots: Option<String>,
}

pub async fn sitemap<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<SitemapRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT cl.item_id, cl.locale, cl.path, cl.published_at, r.content #>> '{seo,robots}' AS robots
         FROM content_locales cl JOIN content_revisions r ON r.id = cl.published_revision_id
         WHERE cl.space_id = $1 AND cl.published_revision_id IS NOT NULL AND NOT cl.archived
           AND r.content->>'component' <> 'shared_block'
         ORDER BY cl.path, cl.locale LIMIT 50000",
    )
    .bind(space_id)
    .fetch_all(db)
    .await
}

/// Draft projection for the Preview API (never used by Delivery).
pub async fn draft_by_id<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
) -> Result<Option<ResolvedRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT cl.item_id, d.key AS content_type, i.name, cl.locale, cl.path, r.id AS revision_id,
                r.revision_number, r.content, r.content_hash, cl.published_at, cl.updated_at
         FROM content_locales cl
         JOIN content_revisions r ON r.id = cl.draft_revision_id
         JOIN content_items i ON i.id = cl.item_id
         JOIN component_definitions d ON d.id = i.content_type_id
         WHERE cl.space_id = $1 AND cl.item_id = $2 AND cl.locale = $3",
    )
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .fetch_optional(db)
    .await
}
