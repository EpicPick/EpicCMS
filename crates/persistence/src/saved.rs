//! Saved blocks and synchronised sources (every query is scoped by `space_id`).
use serde_json::Value;
use sqlx::{FromRow, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct SavedRow {
    pub id: Uuid,
    pub name: String,
    pub mode: String,
    pub blocks: Value,
    pub created_at: OffsetDateTime,
}

pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<SavedRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, name, mode, blocks, created_at FROM saved_blocks
         WHERE space_id = $1 ORDER BY lower(name), id",
    )
    .bind(space_id)
    .fetch_all(db)
    .await
}

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    name: &str,
    mode: &str,
    blocks: &Value,
    created_by: Option<Uuid>,
) -> Result<SavedRow, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO saved_blocks (id, space_id, name, mode, blocks, created_by)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, name, mode, blocks, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(name)
    .bind(mode)
    .bind(blocks)
    .bind(created_by)
    .fetch_one(db)
    .await
}

pub async fn delete<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM saved_blocks WHERE space_id = $1 AND id = $2")
        .bind(space_id)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

/// Serialises quota checks across concurrent inserts in the same space.
pub async fn count_for_insert(
    db: &mut sqlx::PgConnection,
    space_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query("SELECT id FROM spaces WHERE id = $1 FOR UPDATE")
        .bind(space_id)
        .fetch_one(&mut *db)
        .await?;
    sqlx::query_scalar("SELECT count(*) FROM saved_blocks WHERE space_id = $1")
        .bind(space_id)
        .fetch_one(db)
        .await
}

#[derive(Debug, Clone, FromRow)]
pub struct SourceRow {
    pub item_id: Uuid,
    pub name: String,
    pub locale: String,
    pub path: String,
    pub published: bool,
    /// The draft is ahead of the published revision.
    pub changed: bool,
    pub content: Value,
    pub updated_at: OffsetDateTime,
}

/// Best translation of each `shared_block`: published first, in the order of `locales`.
/// Drafts are only considered with `drafts` (editor and preview, never Delivery).
pub async fn sources<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    ids: Option<&[Uuid]>,
    locales: &[String],
    drafts: bool,
) -> Result<Vec<SourceRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT DISTINCT ON (cl.item_id) cl.item_id, i.name, cl.locale, cl.path,
                cl.published_revision_id IS NOT NULL AS published,
                cl.published_revision_id IS DISTINCT FROM cl.draft_revision_id AS changed,
                r.content, cl.updated_at
         FROM content_locales cl
         JOIN content_items i ON i.id = cl.item_id
         JOIN component_definitions d ON d.id = i.content_type_id
         JOIN content_revisions r ON r.id = COALESCE(cl.published_revision_id, cl.draft_revision_id)
         WHERE cl.space_id = $1 AND d.key = 'shared_block' AND NOT cl.archived
           AND ($2::uuid[] IS NULL OR cl.item_id = ANY($2))
           AND cl.locale = ANY($3)
           AND ($4 OR cl.published_revision_id IS NOT NULL)
         ORDER BY cl.item_id, (cl.published_revision_id IS NULL), array_position($3, cl.locale)",
    )
    .bind(space_id)
    .bind(ids)
    .bind(locales)
    .bind(drafts)
    .fetch_all(db)
    .await
}

/// Sources without a published translation in `locale` or in the default language.
pub async fn unpublished_sources<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    ids: &[Uuid],
    locale: &str,
    campaign: Option<Uuid>,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT i.name FROM content_items i JOIN spaces s ON s.id = i.space_id
         WHERE i.space_id = $1 AND i.id = ANY($2) AND NOT EXISTS (
             SELECT 1 FROM content_locales cl
             WHERE cl.space_id = i.space_id AND cl.item_id = i.id AND NOT cl.archived
               AND (cl.published_revision_id IS NOT NULL OR EXISTS(
                   SELECT 1 FROM campaign_items ci WHERE ci.space_id=$1 AND ci.campaign_id=$4 AND ci.item_id=cl.item_id AND ci.locale=cl.locale))
               AND cl.locale IN ($3, s.default_locale))
         ORDER BY i.name",
    )
    .bind(space_id)
    .bind(ids)
    .bind(locale)
    .bind(campaign)
    .fetch_all(db)
    .await
}

#[derive(Debug, Clone, FromRow)]
pub struct UsageRow {
    pub source_id: Uuid,
    pub item_id: Uuid,
    pub name: String,
    pub locale: String,
    pub path: String,
    /// The published revision of this page uses the source.
    pub published: bool,
    pub published_version: Option<i32>,
}

/// Pages whose current draft or published revision uses the sources (all when `None`).
pub async fn usages<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    source: Option<Uuid>,
) -> Result<Vec<UsageRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT r.target_id AS source_id, cl.item_id, i.name, cl.locale, cl.path,
                bool_or(COALESCE(cl.published_revision_id = r.source_revision_id, false)) AS published,
                cl.published_version
         FROM relations r
         JOIN content_locales cl ON cl.space_id = r.space_id AND cl.item_id = r.source_item_id
              AND (cl.draft_revision_id = r.source_revision_id OR cl.published_revision_id = r.source_revision_id)
         JOIN content_items i ON i.id = cl.item_id
         JOIN content_items t ON t.id = r.target_id AND t.space_id = r.space_id
         JOIN component_definitions d ON d.id = t.content_type_id AND d.key = 'shared_block'
         WHERE r.space_id = $1 AND r.target_kind = 'content' AND NOT cl.archived
           AND ($2::uuid IS NULL OR r.target_id = $2)
         GROUP BY r.target_id, cl.item_id, i.name, cl.locale, cl.path, cl.published_version
         ORDER BY i.name, cl.locale",
    )
    .bind(space_id)
    .bind(source)
    .fetch_all(db)
    .await
}
