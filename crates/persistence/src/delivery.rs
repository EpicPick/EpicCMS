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
macro_rules! fields { () => { "SELECT cl.item_id, d.key AS content_type,
        COALESCE(CASE WHEN jsonb_typeof(r.content #> '{fields,title}') = 'string'
            THEN NULLIF(btrim(r.content #>> '{fields,title}'), '') END, cl.path) AS name,
        cl.locale, cl.path, r.id AS revision_id,
        r.revision_number, r.content, r.content_hash, cl.published_at, r.created_at AS updated_at
    FROM content_locales cl" }; }
const PUBLISHED: &str = concat!(
    fields!(),
    "
    JOIN content_revisions r ON r.id = cl.published_revision_id
    JOIN content_items i ON i.id = cl.item_id
    JOIN component_definitions d ON d.id = i.content_type_id
    WHERE cl.published_revision_id IS NOT NULL AND NOT cl.archived AND cl.space_id = "
);

// An inner join excludes unpublished translations outside the campaign.
const SITE: &str = concat!(fields!(),"
    LEFT JOIN campaign_items ci ON ci.space_id=cl.space_id AND ci.item_id=cl.item_id
        AND ci.locale=cl.locale AND ci.campaign_id=$2
    JOIN content_revisions r ON r.space_id=cl.space_id AND r.item_id=cl.item_id AND r.locale=cl.locale
        AND CASE WHEN ci.revision IS NULL THEN r.id=cl.published_revision_id ELSE r.revision_number=ci.revision END
    JOIN content_items i ON i.id=cl.item_id AND i.space_id=cl.space_id
    JOIN component_definitions d ON d.id=i.content_type_id
    WHERE cl.space_id=$1 AND NOT cl.archived");

pub async fn site_rows<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    ids: Option<&[Uuid]>,
    path: Option<&str>,
    locale: Option<&str>,
) -> Result<Vec<ResolvedRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "{SITE} AND ($3::uuid[] IS NULL OR cl.item_id=ANY($3))
        AND ($4::text IS NULL OR cl.path=$4) AND ($5::text IS NULL OR cl.locale=$5)"
    ))
    .bind(space)
    .bind(campaign)
    .bind(ids)
    .bind(path)
    .bind(locale)
    .fetch_all(db)
    .await
}

pub async fn site_map<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
) -> Result<Vec<SitemapRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!("SELECT item_id, locale, path, published_at, content #>> '{{seo,robots}}' AS robots FROM ({SITE}) site WHERE content_type <> 'shared_block' ORDER BY path, locale LIMIT 50000"))
        .bind(space).bind(campaign).fetch_all(db).await
}

pub struct SiteList<'a> {
    pub locale: &'a str,
    pub kind: Option<&'a str>,
    pub prefix: Option<&'a str>,
    pub cursor: Option<Cursor>,
    pub limit: i64,
}
pub async fn site_list<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    q: SiteList<'_>,
) -> Result<Vec<ResolvedRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "{SITE} AND cl.locale=$3 AND ($4::text IS NULL OR d.key=$4)
        AND ($5::text IS NULL OR starts_with(cl.path,$5))
        AND ($6::timestamptz IS NULL OR (r.created_at,cl.item_id)<($6,$7))
        ORDER BY r.created_at DESC,cl.item_id DESC LIMIT $8"
    ))
    .bind(space)
    .bind(campaign)
    .bind(q.locale)
    .bind(q.kind)
    .bind(q.prefix)
    .bind(q.cursor.as_ref().map(|c| c.ts))
    .bind(q.cursor.map(|c| c.id))
    .bind(q.limit)
    .fetch_all(db)
    .await
}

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
