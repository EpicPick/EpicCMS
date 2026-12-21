//! Organizations, spaces and memberships.
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{FromRow, PgExecutor};
use std::collections::BTreeMap;
use time::OffsetDateTime;
use uuid::Uuid;

type SiteBlocks = Json<BTreeMap<String, Vec<i32>>>;

#[derive(Debug, Clone, FromRow)]
pub struct OrganizationRow {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: OffsetDateTime,
}

pub async fn insert_org<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    name: &str,
    slug: &str,
) -> Result<OrganizationRow, sqlx::Error> {
    sqlx::query_as("INSERT INTO organizations (id, name, slug) VALUES ($1, $2, $3) RETURNING id, name, slug, created_at")
        .bind(id)
        .bind(name)
        .bind(slug)
        .fetch_one(db)
        .await
}

pub async fn find_org_by_slug<'e>(
    db: impl PgExecutor<'e>,
    slug: &str,
) -> Result<Option<OrganizationRow>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, slug, created_at FROM organizations WHERE slug = $1")
        .bind(slug)
        .fetch_optional(db)
        .await
}

pub async fn find_org<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<OrganizationRow>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, slug, created_at FROM organizations WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn list_orgs<'e>(db: impl PgExecutor<'e>) -> Result<Vec<OrganizationRow>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, slug, created_at FROM organizations ORDER BY name")
        .fetch_all(db)
        .await
}

#[derive(Debug, Clone, FromRow)]
pub struct SpaceRow {
    pub site_blocks: Option<SiteBlocks>,
    /// When and by whom sending content to the assistant model was agreed (NULL: never).
    pub assistant_consent_at: Option<OffsetDateTime>,
    pub assistant_consent_by: Option<Uuid>,
    pub id: Uuid,
    pub organization_id: Uuid,
    pub slug: String,
    pub name: String,
    pub locales: Vec<String>,
    pub default_locale: String,
    pub locale_fallbacks: Value,
    pub preview_url: Option<String>,
    pub preview_origins: Vec<String>,
    pub agent_publish_policy: String,
    pub guidelines: String,
    pub delivery_generation: i64,
    pub created_at: OffsetDateTime,
    pub archived_at: Option<OffsetDateTime>,
    pub is_template: bool,
}

const SPACE_COLS: &str = "s.id, s.organization_id, s.slug, s.name, s.locales, s.default_locale, s.locale_fallbacks, \
    s.preview_url, s.preview_origins, s.agent_publish_policy, s.guidelines, s.delivery_generation, s.created_at, s.archived_at, s.is_template, s.site_blocks, s.assistant_consent_at, s.assistant_consent_by";

pub struct NewSpace<'a> {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub slug: &'a str,
    pub name: &'a str,
    pub locales: &'a [String],
    pub default_locale: &'a str,
    pub preview_url: Option<&'a str>,
    pub preview_origins: &'a [String],
}

pub async fn insert_space<'e>(
    db: impl PgExecutor<'e>,
    s: NewSpace<'_>,
) -> Result<SpaceRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "INSERT INTO spaces AS s (id, organization_id, slug, name, locales, default_locale, preview_url, preview_origins)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING {SPACE_COLS}"
    ))
    .bind(s.id)
    .bind(s.organization_id)
    .bind(s.slug)
    .bind(s.name)
    .bind(s.locales)
    .bind(s.default_locale)
    .bind(s.preview_url)
    .bind(s.preview_origins)
    .fetch_one(db)
    .await
}

pub async fn find_space<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<SpaceRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {SPACE_COLS} FROM spaces s WHERE s.id = $1 AND s.archived_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn find_space_by_slug<'e>(
    db: impl PgExecutor<'e>,
    slug: &str,
) -> Result<Option<SpaceRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {SPACE_COLS} FROM spaces s WHERE s.slug = $1 AND s.archived_at IS NULL"
    ))
    .bind(slug)
    .fetch_optional(db)
    .await
}

pub async fn list_all_spaces<'e>(db: impl PgExecutor<'e>) -> Result<Vec<SpaceRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {SPACE_COLS} FROM spaces s WHERE s.archived_at IS NULL ORDER BY s.name"
    ))
    .fetch_all(db)
    .await
}

pub async fn list_spaces_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Vec<SpaceRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {SPACE_COLS} FROM spaces s JOIN memberships m ON m.space_id = s.id
         WHERE m.user_id = $1 AND s.archived_at IS NULL ORDER BY s.name"
    ))
    .bind(user_id)
    .fetch_all(db)
    .await
}

pub struct SpaceUpdate<'a> {
    pub site_blocks: Option<&'a SiteBlocks>,
    pub update_blocks: bool,
    pub name: &'a str,
    pub locales: &'a [String],
    pub default_locale: &'a str,
    pub locale_fallbacks: &'a Value,
    pub preview_url: Option<&'a str>,
    pub preview_origins: &'a [String],
    pub agent_publish_policy: &'a str,
    pub guidelines: &'a str,
}

pub async fn update_space<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    u: SpaceUpdate<'_>,
) -> Result<SpaceRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "UPDATE spaces AS s SET name = $2, locales = $3, default_locale = $4, locale_fallbacks = $5,
           preview_url = $6, preview_origins = $7, agent_publish_policy = $8, guidelines = $9,
           site_blocks = CASE WHEN $10 THEN $11 WHEN preview_url IS DISTINCT FROM $6 THEN NULL ELSE site_blocks END,
           delivery_generation = delivery_generation + 1
         WHERE s.id = $1 RETURNING {SPACE_COLS}"
    ))
    .bind(id)
    .bind(u.name)
    .bind(u.locales)
    .bind(u.default_locale)
    .bind(u.locale_fallbacks)
    .bind(u.preview_url)
    .bind(u.preview_origins)
    .bind(u.agent_publish_policy)
    .bind(u.guidelines)
    .bind(u.update_blocks)
    .bind(u.site_blocks)
    .fetch_one(db)
    .await
}

pub async fn site_blocks(
    db: impl PgExecutor<'_>,
    space_id: Uuid,
) -> Result<Option<SiteBlocks>, sqlx::Error> {
    sqlx::query_scalar("SELECT site_blocks FROM spaces WHERE id=$1")
        .bind(space_id)
        .fetch_one(db)
        .await
}

/// Invalidates every delivery cache key of the space (keys embed the generation).
pub async fn bump_generation<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("UPDATE spaces SET delivery_generation = delivery_generation + 1 WHERE id = $1 RETURNING delivery_generation")
        .bind(id)
        .fetch_one(db)
        .await
}

pub async fn generation<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT delivery_generation FROM spaces WHERE id = $1")
        .bind(id)
        .fetch_one(db)
        .await
}

// ---------------------------------------------------------------- memberships

pub async fn grants<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    user: Uuid,
) -> Result<Option<(String, Option<Vec<String>>)>, sqlx::Error> {
    sqlx::query_as("SELECT coalesce(r.name,m.role),r.scopes FROM memberships m LEFT JOIN custom_roles r ON r.space_id=m.space_id AND r.id=m.custom_role_id WHERE m.space_id=$1 AND m.user_id=$2")
        .bind(space).bind(user).fetch_optional(db).await
}

pub async fn lock_members<'e>(db: impl PgExecutor<'e>, space: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT id FROM spaces WHERE id=$1 FOR UPDATE")
        .bind(space)
        .fetch_one(db)
        .await?;
    Ok(())
}

pub async fn assign_custom<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    user: Uuid,
    name: &str,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query("UPDATE memberships m SET custom_role_id=r.id FROM custom_roles r WHERE m.space_id=$1 AND m.user_id=$2 AND r.space_id=$1 AND r.name=$3")
        .bind(space).bind(user).bind(name).execute(db).await?.rows_affected()==1)
}

pub async fn custom_roles<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
) -> Result<Vec<(Uuid, String, Vec<String>, i32)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,name,scopes,version FROM custom_roles WHERE space_id=$1 ORDER BY name",
    )
    .bind(space)
    .fetch_all(db)
    .await
}

pub async fn save_role<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
    name: &str,
    scopes: &[String],
    version: i32,
) -> Result<Option<i32>, sqlx::Error> {
    if version == 0 {
        return sqlx::query_scalar("INSERT INTO custom_roles(space_id,id,name,scopes) VALUES ($1,$2,$3,$4) RETURNING version")
            .bind(space).bind(id).bind(name).bind(scopes).fetch_optional(db).await;
    }
    sqlx::query_scalar("UPDATE custom_roles SET name=$3, scopes=$4,version=version+1 WHERE space_id=$1 AND id=$2 AND version=$5 RETURNING version")
        .bind(space).bind(id).bind(name).bind(scopes).bind(version).fetch_optional(db).await
}

pub async fn delete_role<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query("DELETE FROM custom_roles WHERE space_id=$1 AND id=$2 AND NOT EXISTS(SELECT 1 FROM memberships WHERE space_id=$1 AND custom_role_id=$2)")
        .bind(space).bind(id).execute(db).await?.rows_affected()==1)
}

#[derive(Debug, Clone, FromRow)]
pub struct MemberRow {
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub created_at: OffsetDateTime,
}

pub async fn upsert_membership<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    user_id: Uuid,
    role: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO memberships (id, space_id, user_id, role) VALUES ($1, $2, $3, $4)
         ON CONFLICT (space_id, user_id) DO UPDATE SET role = EXCLUDED.role, custom_role_id=NULL",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(user_id)
    .bind(role)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn find_role<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    user_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT coalesce(r.name,m.role) FROM memberships m LEFT JOIN custom_roles r ON r.space_id=m.space_id AND r.id=m.custom_role_id WHERE m.space_id = $1 AND m.user_id = $2")
        .bind(space_id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}

pub async fn list_members<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<MemberRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT u.id AS user_id, u.email, u.display_name, coalesce(r.name,m.role) AS role, m.created_at
         FROM memberships m JOIN users u ON u.id = m.user_id LEFT JOIN custom_roles r ON r.space_id=m.space_id AND r.id=m.custom_role_id WHERE m.space_id = $1 ORDER BY u.email",
    )
    .bind(space_id)
    .fetch_all(db)
    .await
}

pub async fn delete_membership<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM memberships WHERE space_id = $1 AND user_id = $2")
        .bind(space_id)
        .bind(user_id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

pub async fn count_owners<'e>(db: impl PgExecutor<'e>, space_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM memberships WHERE space_id = $1 AND role = 'owner'")
        .bind(space_id)
        .fetch_one(db)
        .await
}

// ---------------------------------------------------------------- redirects

#[derive(Debug, Clone, FromRow)]
pub struct RedirectRow {
    pub id: Uuid,
    pub from_path: String,
    pub to_path: String,
    pub status_code: i32,
    pub created_at: OffsetDateTime,
}

pub async fn insert_redirect<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    from: &str,
    to: &str,
    status: i32,
) -> Result<RedirectRow, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO redirects (id, space_id, from_path, to_path, status_code) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (space_id, from_path) DO UPDATE SET to_path = EXCLUDED.to_path, status_code = EXCLUDED.status_code
         RETURNING id, from_path, to_path, status_code, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(from)
    .bind(to)
    .bind(status)
    .fetch_one(db)
    .await
}

pub async fn list_redirects<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<RedirectRow>, sqlx::Error> {
    sqlx::query_as("SELECT id, from_path, to_path, status_code, created_at FROM redirects WHERE space_id = $1 ORDER BY from_path")
        .bind(space_id)
        .fetch_all(db)
        .await
}

pub async fn delete_redirect<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM redirects WHERE space_id = $1 AND id = $2")
        .bind(space_id)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

/// Records (or withdraws, with `None`) the agreement to send content to the model.
pub async fn set_assistant_consent<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    consent: Option<(OffsetDateTime, Uuid)>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE spaces SET assistant_consent_at = $2, assistant_consent_by = $3 WHERE id = $1",
    )
    .bind(space_id)
    .bind(consent.map(|c| c.0))
    .bind(consent.map(|c| c.1))
    .execute(db)
    .await?;
    Ok(())
}

/// Shop connected to the space (ADR-010), as stored.
pub async fn commerce<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Option<serde_json::Value>, sqlx::Error> {
    sqlx::query_scalar::<_, Option<serde_json::Value>>("SELECT commerce FROM spaces WHERE id = $1")
        .bind(space_id)
        .fetch_optional(db)
        .await
        .map(Option::flatten)
}

/// Connects (or, with `None`, disconnects) the space's shop.
pub async fn set_commerce<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    commerce: Option<&serde_json::Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE spaces SET commerce = $2 WHERE id = $1")
        .bind(space_id)
        .bind(commerce)
        .execute(db)
        .await?;
    Ok(())
}
