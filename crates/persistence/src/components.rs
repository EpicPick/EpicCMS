//! Component definitions and immutable versions.
use serde_json::Value;
use sqlx::{FromRow, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct DefinitionRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub kind: String,
    pub latest_version: i32,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub archived_at: Option<OffsetDateTime>,
    pub category: Option<String>,
    pub icon: Option<String>,
    pub tags: Vec<String>,
}

const DEF_COLS: &str = "id, space_id, key, name, description, kind, latest_version, created_at, updated_at, archived_at, category, icon, tags";

/// A component definition to insert.
pub struct NewDefinition<'a> {
    pub id: Uuid,
    pub key: &'a str,
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub kind: &'a str,
    pub org: Organization<'a>,
}

pub async fn insert_definition<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    d: &NewDefinition<'_>,
) -> Result<DefinitionRow, sqlx::Error> {
    let (id, key, name, description, kind, org) =
        (d.id, d.key, d.name, d.description, d.kind, &d.org);
    sqlx::query_as(crate::sql!(
        "INSERT INTO component_definitions (id, space_id, key, name, description, kind, category, icon, tags)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING {DEF_COLS}"
    ))
    .bind(id)
    .bind(space_id)
    .bind(key)
    .bind(name)
    .bind(description)
    .bind(kind)
    .bind(org.category)
    .bind(org.icon)
    .bind(org.tags)
    .fetch_one(db)
    .await
}

/// Folder, icon and tags of a definition.
pub struct Organization<'a> {
    pub category: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub tags: &'a [String],
}

pub async fn set_organization<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    org: &Organization<'_>,
) -> Result<Option<DefinitionRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "UPDATE component_definitions SET category = $3, icon = $4, tags = $5, updated_at = now()
         WHERE space_id = $1 AND id = $2 RETURNING {DEF_COLS}"
    ))
    .bind(space_id)
    .bind(id)
    .bind(org.category)
    .bind(org.icon)
    .bind(org.tags)
    .fetch_optional(db)
    .await
}

pub async fn find_definition<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<DefinitionRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {DEF_COLS} FROM component_definitions WHERE space_id = $1 AND id = $2"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn find_definition_by_key<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    key: &str,
) -> Result<Option<DefinitionRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {DEF_COLS} FROM component_definitions WHERE space_id = $1 AND key = $2"
    ))
    .bind(space_id)
    .bind(key)
    .fetch_optional(db)
    .await
}

/// Locks the definition row (serialises version creation).
pub async fn lock_definition<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<DefinitionRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {DEF_COLS} FROM component_definitions WHERE space_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn list_definitions<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<DefinitionRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {DEF_COLS} FROM component_definitions WHERE space_id = $1 AND archived_at IS NULL ORDER BY kind, name"
    ))
    .bind(space_id)
    .fetch_all(db)
    .await
}

pub async fn set_latest<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    version: i32,
    name: &str,
    description: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE component_definitions SET latest_version = $3, name = $4, description = $5, updated_at = now()
         WHERE space_id = $1 AND id = $2",
    )
    .bind(space_id)
    .bind(id)
    .bind(version)
    .bind(name)
    .bind(description)
    .execute(db)
    .await
    .map(|_| ())
}

#[derive(Debug, Clone, FromRow)]
pub struct VersionRow {
    pub id: Uuid,
    pub definition_id: Uuid,
    pub version: i32,
    pub schema: Value,
    pub created_by: Option<Uuid>,
    pub created_at: OffsetDateTime,
}

pub async fn insert_version<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    definition_id: Uuid,
    version: i32,
    schema: &Value,
    created_by: Option<Uuid>,
) -> Result<VersionRow, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO component_versions (id, space_id, definition_id, version, schema, created_by)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, definition_id, version, schema, created_by, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(definition_id)
    .bind(version)
    .bind(schema)
    .bind(created_by)
    .fetch_one(db)
    .await
}

pub async fn list_versions<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    definition_id: Uuid,
) -> Result<Vec<VersionRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, definition_id, version, schema, created_by, created_at FROM component_versions
         WHERE space_id = $1 AND definition_id = $2 ORDER BY version DESC",
    )
    .bind(space_id)
    .bind(definition_id)
    .fetch_all(db)
    .await
}

/// All versions of all components of a space: (key, version, schema JSON).
pub async fn all_schemas<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
) -> Result<Vec<(String, i32, Value)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT d.key, v.version, v.schema FROM component_versions v
         JOIN component_definitions d ON d.id = v.definition_id
         WHERE v.space_id = $1",
    )
    .bind(space_id)
    .fetch_all(db)
    .await
}

/// Number of current (draft or published) revisions using `key` at `version`.
pub async fn count_usage<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    key: &str,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(DISTINCT cl.item_id) FROM content_locales cl
         JOIN content_revisions r ON r.id = cl.draft_revision_id OR r.id = cl.published_revision_id
         WHERE cl.space_id = $1 AND NOT cl.archived AND r.schema_versions ? $2",
    )
    .bind(space_id)
    .bind(key)
    .fetch_one(db)
    .await
}

pub async fn insert_migration<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    definition_id: Uuid,
    from: i32,
    to: i32,
    created_by: Option<Uuid>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO component_migrations (id, space_id, definition_id, from_version, to_version, status, created_by)
         VALUES ($1, $2, $3, $4, $5, 'running', $6)",
    )
    .bind(id)
    .bind(space_id)
    .bind(definition_id)
    .bind(from)
    .bind(to)
    .bind(created_by)
    .execute(db)
    .await?;
    Ok(id)
}

pub async fn finish_migration<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    status: &str,
    report: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE component_migrations SET status = $2, report = $3, finished_at = now() WHERE id = $1")
        .bind(id)
        .bind(status)
        .bind(report)
        .execute(db)
        .await
        .map(|_| ())
}
