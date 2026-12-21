//! Client review links and their comments (scoped by `space_id`, except the token lookup).
use sqlx::{FromRow, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct LinkRow {
    pub campaign_id: Option<Uuid>,
    pub group_id: Option<Uuid>,
    pub id: Uuid,
    pub space_id: Uuid,
    pub item_id: Uuid,
    pub locale: String,
    pub label: String,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub decision: Option<String>,
    pub decided_by: Option<String>,
    pub decided_revision: Option<i32>,
    pub decided_at: Option<OffsetDateTime>,
}

const COLS: &str = "id, space_id, item_id, locale, label, created_at, expires_at, decision, decided_by, decided_revision, decided_at,campaign_id,group_id";

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    l: &LinkRow,
    token_hash: &[u8],
    created_by: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO review_links (id, space_id, item_id, locale, label, token_hash, created_by, expires_at,campaign_id,group_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8,$9,$10)",
    )
    .bind(l.id)
    .bind(l.space_id)
    .bind(l.item_id)
    .bind(&l.locale)
    .bind(&l.label)
    .bind(token_hash)
    .bind(created_by)
    .bind(l.expires_at)
    .bind(l.campaign_id).bind(l.group_id)
    .execute(db)
    .await
    .map(|_| ())
}

/// The only query without a space: the token designates it.
pub async fn by_token<'e>(
    db: impl PgExecutor<'e>,
    token_hash: &[u8],
) -> Result<Option<LinkRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM review_links WHERE token_hash = $1 AND expires_at > now()"
    ))
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    item: Uuid,
    locale: &str,
) -> Result<Vec<LinkRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM review_links WHERE space_id = $1 AND item_id = $2 AND locale = $3 AND group_id IS NULL
         ORDER BY created_at DESC LIMIT 50"
    ))
    .bind(space)
    .bind(item)
    .bind(locale)
    .fetch_all(db)
    .await
}

pub async fn delete<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    item: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM review_links WHERE space_id = $1 AND item_id = $2 AND id = $3 AND group_id IS NULL")
        .bind(space)
        .bind(item)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

pub async fn group<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    group: Option<Uuid>,
) -> Result<Vec<LinkRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM review_links WHERE space_id=$1 AND campaign_id=$2
        AND ($3::uuid IS NULL OR group_id=$3) ORDER BY group_id DESC,id"
    ))
    .bind(space)
    .bind(campaign)
    .bind(group)
    .fetch_all(db)
    .await
}

pub async fn revoke_group<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    group: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "DELETE FROM review_links WHERE space_id=$1 AND campaign_id=$2 AND group_id=$3 AND id=$3",
    )
    .bind(space)
    .bind(campaign)
    .bind(group)
    .execute(db)
    .await
    .map(|r| r.rows_affected() == 1)
}

pub async fn decide<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
    decision: &str,
    by: &str,
    revision: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE review_links SET decision = $3, decided_by = $4, decided_revision = $5, decided_at = now()
         WHERE space_id = $1 AND id = $2",
    )
    .bind(space)
    .bind(id)
    .bind(decision)
    .bind(by)
    .bind(revision)
    .execute(db)
    .await
    .map(|_| ())
}

#[derive(Debug, Clone, FromRow)]
pub struct CommentRow {
    pub id: Uuid,
    pub link_id: Uuid,
    pub block_id: Option<Uuid>,
    pub author: String,
    pub message: String,
    pub revision: i32,
    pub created_at: OffsetDateTime,
    pub resolved_at: Option<OffsetDateTime>,
}

pub async fn comments<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    links: &[Uuid],
) -> Result<Vec<CommentRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, link_id, block_id, author, message, revision, created_at, resolved_at
         FROM review_comments WHERE space_id = $1 AND link_id = ANY($2) ORDER BY created_at, id",
    )
    .bind(space)
    .bind(links)
    .fetch_all(db)
    .await
}

pub async fn add_comment<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    c: &CommentRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO review_comments (id, space_id, link_id, block_id, author, message, revision)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(c.id)
    .bind(space)
    .bind(c.link_id)
    .bind(c.block_id)
    .bind(&c.author)
    .bind(&c.message)
    .bind(c.revision)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn resolve<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    item: Uuid,
    id: Uuid,
    resolved: bool,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE review_comments c SET resolved_at = CASE WHEN $4 THEN now() END
         FROM review_links l
         WHERE c.space_id = $1 AND c.id = $3 AND l.id = c.link_id AND l.space_id = $1 AND l.item_id = $2",
    )
    .bind(space)
    .bind(item)
    .bind(id)
    .bind(resolved)
    .execute(db)
    .await
    .map(|r| r.rows_affected() > 0)
}
