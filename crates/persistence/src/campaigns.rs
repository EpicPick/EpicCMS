//! Campaigns (every query is scoped by `space_id`, except the worker's claim).
use serde_json::Value;
use sqlx::{FromRow, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct CampaignRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub name: String,
    pub starts_at: Option<OffsetDateTime>,
    pub ends_at: Option<OffsetDateTime>,
    pub status: String,
    pub failure: Option<String>,
    pub user_id: Option<Uuid>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ItemRow {
    pub base_revision: Option<i32>,
    pub online_revision: Option<i32>,
    pub confirmed_head: Option<i32>,
    pub confirmed_online: Option<i32>,
    pub campaign_id: Uuid,
    pub item_id: Uuid,
    pub locale: String,
    pub revision: i32,
    pub previous_revision: Option<i32>,
    pub preserved: bool,
    pub workflow_state: String,
    pub name: String,
    pub content_type: String,
    pub path: String,
    pub version: i32,
}

const COLS: &str = "id, space_id, name, starts_at, ends_at, status, failure, user_id";

pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
) -> Result<Vec<CampaignRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM campaigns WHERE space_id = $1 ORDER BY starts_at DESC, id LIMIT 200"
    ))
    .bind(space)
    .fetch_all(db)
    .await
}

/// Locks the campaign: its content and dates never change while it is applied.
pub async fn lock<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
) -> Result<Option<CampaignRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM campaigns WHERE space_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(space)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn save<'e>(db: impl PgExecutor<'e>, c: &CampaignRow) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO campaigns (id, space_id, name, starts_at, ends_at, status, failure, user_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (id) DO UPDATE SET name = $3, starts_at = $4, ends_at = $5, status = $6, failure = $7, user_id = $8
         WHERE campaigns.space_id = $2",
    )
    .bind(c.id)
    .bind(c.space_id)
    .bind(&c.name)
    .bind(c.starts_at)
    .bind(c.ends_at)
    .bind(&c.status)
    .bind(&c.failure)
    .bind(c.user_id)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn delete<'e>(db: impl PgExecutor<'e>, space: Uuid, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM campaigns WHERE space_id = $1 AND id = $2")
        .bind(space)
        .bind(id)
        .execute(db)
        .await
        .map(|_| ())
}

/// Contents of a campaign (or of all). Shared blocks come first: pages need them online.
pub async fn items<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Option<Uuid>,
) -> Result<Vec<ItemRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT ci.campaign_id, ci.item_id, ci.locale, ci.revision, ci.previous_revision,
                ci.base_revision, cl.published_version AS online_revision, ci.confirmed_head, ci.confirmed_online,
                ci.preserved, ci.workflow_state, i.name, d.key AS content_type, cl.path, cl.version
         FROM campaign_items ci
         JOIN content_items i ON i.id = ci.item_id AND i.space_id = ci.space_id
         JOIN component_definitions d ON d.id = i.content_type_id
         JOIN content_locales cl ON cl.item_id = ci.item_id AND cl.locale = ci.locale
         WHERE ci.space_id = $1 AND ($2::uuid IS NULL OR ci.campaign_id = $2)
         ORDER BY (d.key <> 'shared_block'), ci.item_id, ci.locale",
    )
    .bind(space)
    .bind(campaign)
    .fetch_all(db)
    .await
}

pub async fn put_item<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    item: Uuid,
    locale: &str,
    revision: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO campaign_items (campaign_id, space_id, item_id, locale, revision,base_revision)
         SELECT $2,$1,$3,$4,$5,published_version FROM content_locales WHERE space_id=$1 AND item_id=$3 AND locale=$4
          ON CONFLICT (campaign_id, item_id, locale) DO UPDATE SET revision = $5,workflow_state='ready'",
    )
    .bind(space)
    .bind(campaign)
    .bind(item)
    .bind(locale)
    .bind(revision)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn remove_item<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    item: Uuid,
    locale: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "DELETE FROM campaign_items
         WHERE space_id = $1 AND campaign_id = $2 AND item_id = $3 AND locale = $4",
    )
    .bind(space)
    .bind(campaign)
    .bind(item)
    .bind(locale)
    .execute(db)
    .await
    .map(|r| r.rows_affected() > 0)
}

pub async fn confirm<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    item: Uuid,
    locale: &str,
    head: i32,
    online: Option<i32>,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE campaign_items SET confirmed_head=$5, confirmed_online=$6
        WHERE space_id=$1 AND campaign_id=$2 AND item_id=$3 AND locale=$4 AND revision=$5",
    )
    .bind(space)
    .bind(campaign)
    .bind(item)
    .bind(locale)
    .bind(head)
    .bind(online)
    .execute(db)
    .await
    .map(|r| r.rows_affected() == 1)
}

pub async fn head<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    item: Uuid,
    locale: &str,
) -> Result<Option<(Uuid, i32, String)>, sqlx::Error> {
    sqlx::query_as("SELECT r.id,ci.revision,ci.workflow_state FROM campaign_items ci
        JOIN content_revisions r ON r.space_id=ci.space_id AND r.item_id=ci.item_id AND r.locale=ci.locale AND r.revision_number=ci.revision
        WHERE ci.space_id=$1 AND ci.campaign_id=$2 AND ci.item_id=$3 AND ci.locale=$4")
        .bind(space).bind(campaign).bind(item).bind(locale).fetch_optional(db).await
}

pub async fn move_head<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    item: Uuid,
    locale: &str,
    number: i32,
    state: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE campaign_items SET revision=$5,workflow_state=$6
        WHERE space_id=$1 AND campaign_id=$2 AND item_id=$3 AND locale=$4",
    )
    .bind(space)
    .bind(campaign)
    .bind(item)
    .bind(locale)
    .bind(number)
    .bind(state)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_previous<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
    item: Uuid,
    locale: &str,
    previous: Option<i32>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE campaign_items SET previous_revision = $5
         WHERE space_id = $1 AND campaign_id = $2 AND item_id = $3 AND locale = $4",
    )
    .bind(space)
    .bind(campaign)
    .bind(item)
    .bind(locale)
    .bind(previous)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn preserve<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    i: &ItemRow,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE campaign_items SET preserved = true WHERE space_id=$1 AND campaign_id=$2 AND item_id=$3 AND locale=$4")
        .bind(space).bind(i.campaign_id).bind(i.item_id).bind(&i.locale).execute(db).await?;
    Ok(())
}

/// Another planned or running campaign changing one of the same contents during the same
/// period: putting back "what was there before" would be ambiguous. A running campaign
/// without an end never puts anything back.
pub async fn overlap<'e>(
    db: impl PgExecutor<'e>,
    c: &CampaignRow,
) -> Result<Option<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT o.name, i.name FROM campaigns o
         JOIN campaign_items oi ON oi.campaign_id = o.id
         JOIN campaign_items ci ON ci.item_id = oi.item_id AND ci.locale = oi.locale AND ci.campaign_id = $2
         JOIN content_items i ON i.id = ci.item_id
         WHERE o.space_id = $1 AND o.id <> $2 AND o.status IN ('scheduled', 'live')
           AND o.starts_at < COALESCE($4, 'infinity'::timestamptz)
           AND COALESCE(o.ends_at, 'infinity'::timestamptz) > $3
           AND NOT (o.status = 'live' AND o.ends_at IS NULL)
         LIMIT 1",
    )
    .bind(c.space_id)
    .bind(c.id)
    .bind(c.starts_at)
    .bind(c.ends_at)
    .fetch_optional(db)
    .await
}

/// Next campaign to end or to start, locked for this worker.
pub async fn claim_due<'e>(db: impl PgExecutor<'e>) -> Result<Option<CampaignRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM campaigns
         WHERE (status = 'scheduled' AND starts_at <= now()) OR (status = 'live' AND ends_at <= now())
         ORDER BY (status = 'scheduled'), starts_at LIMIT 1 FOR UPDATE SKIP LOCKED"
    ))
    .fetch_optional(db)
    .await
}

/// Campaign versions as (content, locale, revision, document), for previews.
pub async fn documents<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    campaign: Uuid,
) -> Result<Vec<(Uuid, String, i32, Value)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT ci.item_id, ci.locale, ci.revision, r.content FROM campaign_items ci
         JOIN content_revisions r
           ON r.item_id = ci.item_id AND r.locale = ci.locale AND r.revision_number = ci.revision
         WHERE ci.space_id = $1 AND ci.campaign_id = $2",
    )
    .bind(space)
    .bind(campaign)
    .fetch_all(db)
    .await
}

/// Single-page publications planned in the space, for the calendar.
pub async fn planned<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
) -> Result<Vec<(Uuid, String, String, OffsetDateTime)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT s.item_id, i.name, s.locale, s.publish_at FROM publication_schedules s
         JOIN content_items i ON i.id = s.item_id
         WHERE s.space_id = $1 AND s.failure IS NULL ORDER BY s.publish_at LIMIT 500",
    )
    .bind(space)
    .fetch_all(db)
    .await
}
