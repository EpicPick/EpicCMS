//! Transactional outbox: events are written in the same transaction as the change.
use crate::error::AppResult;
use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

/// Event names (also the webhook event names).
pub mod events {
    pub const CONTENT_CREATED: &str = "content.created";
    pub const CONTENT_SAVED: &str = "content.saved";
    pub const CONTENT_PUBLISHED: &str = "content.published";
    pub const CONTENT_UNPUBLISHED: &str = "content.unpublished";
    pub const CONTENT_ARCHIVED: &str = "content.archived";
    pub const ASSET_READY: &str = "asset.ready";
    pub const ASSET_VARIANTS_READY: &str = "asset.variants_ready";
    pub const ASSET_ARCHIVED: &str = "asset.archived";
    pub const COMPONENT_CHANGED: &str = "component.changed";
    pub const PUBLICATION_REQUESTED: &str = "publication.requested";
    pub const FORM_SUBMITTED: &str = "form.submitted";
    pub const REVIEW_UPDATED: &str = "review.updated";
    pub const ALL: [&str; 12] = [
        CONTENT_CREATED,
        CONTENT_SAVED,
        CONTENT_PUBLISHED,
        CONTENT_UNPUBLISHED,
        CONTENT_ARCHIVED,
        ASSET_READY,
        ASSET_VARIANTS_READY,
        ASSET_ARCHIVED,
        COMPONENT_CHANGED,
        PUBLICATION_REQUESTED,
        FORM_SUBMITTED,
        REVIEW_UPDATED,
    ];
}

pub async fn emit<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    event: &str,
    payload: Value,
) -> AppResult<Uuid> {
    Ok(epiccms_persistence::outbox::enqueue(db, Some(space_id), event, &payload).await?)
}
