//! Content items, per-locale pointers, immutable revisions and references.
use crate::cursor::Cursor;
use serde_json::Value;
use sqlx::{FromRow, PgExecutor, Postgres, QueryBuilder};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct ItemRow {
    pub id: Uuid,
    pub space_id: Uuid,
    pub folder_id: Option<Uuid>,
    pub content_type_id: Uuid,
    pub content_type: String,
    pub name: String,
    pub external_id: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub archived_at: Option<OffsetDateTime>,
}

const ITEM_COLS: &str = "i.id, i.space_id, i.folder_id, i.content_type_id, d.key AS content_type, i.name, i.external_id, \
    i.created_at, i.updated_at, i.archived_at";

#[allow(clippy::too_many_arguments)]
pub async fn insert_item<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    space_id: Uuid,
    folder_id: Option<Uuid>,
    content_type_id: Uuid,
    name: &str,
    external_id: Option<&str>,
    created_by: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO content_items (id, space_id, folder_id, content_type_id, name, external_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(space_id)
    .bind(folder_id)
    .bind(content_type_id)
    .bind(name)
    .bind(external_id)
    .bind(created_by)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn find_item<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<ItemRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {ITEM_COLS} FROM content_items i JOIN component_definitions d ON d.id = i.content_type_id
         WHERE i.space_id = $1 AND i.id = $2"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn find_items<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<ItemRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {ITEM_COLS} FROM content_items i JOIN component_definitions d ON d.id = i.content_type_id
         WHERE i.space_id = $1 AND i.id = ANY($2)"
    ))
    .bind(space_id)
    .bind(ids)
    .fetch_all(db)
    .await
}

pub async fn update_item_meta<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    name: &str,
    folder_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE content_items SET name = $3, folder_id = $4, updated_at = now() WHERE space_id = $1 AND id = $2")
        .bind(space_id)
        .bind(id)
        .bind(name)
        .bind(folder_id)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn touch_item<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    name: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE content_items SET updated_at = now(), name = COALESCE($3, name) WHERE space_id = $1 AND id = $2")
        .bind(space_id)
        .bind(id)
        .bind(name)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn set_archived<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
    archived: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "WITH i AS (UPDATE content_items SET archived_at = CASE WHEN $3 THEN now() ELSE NULL END, updated_at = now()
                    WHERE space_id = $1 AND id = $2)
         UPDATE content_locales SET archived = $3 WHERE space_id = $1 AND item_id = $2",
    )
    .bind(space_id)
    .bind(id)
    .bind(archived)
    .execute(db)
    .await
    .map(|_| ())
}

#[derive(sqlx::FromRow)]
pub struct Schedule {
    pub id: Uuid,
    pub space_id: Uuid,
    pub item_id: Uuid,
    pub locale: String,
    pub revision: i32,
    pub publish_at: OffsetDateTime,
    pub user_id: Uuid,
    pub failure: Option<String>,
}

pub async fn schedule<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    item: Uuid,
    locale: &str,
) -> Result<Option<Schedule>, sqlx::Error> {
    sqlx::query_as(
        "SELECT * FROM publication_schedules WHERE space_id=$1 AND item_id=$2 AND locale=$3",
    )
    .bind(space)
    .bind(item)
    .bind(locale)
    .fetch_optional(db)
    .await
}

pub async fn insert_schedule<'e>(
    db: impl PgExecutor<'e>,
    s: &Schedule,
) -> Result<Schedule, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO publication_schedules (id,space_id,item_id,locale,revision,publish_at,user_id)
        VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING *",
    )
    .bind(s.id)
    .bind(s.space_id)
    .bind(s.item_id)
    .bind(&s.locale)
    .bind(s.revision)
    .bind(s.publish_at)
    .bind(s.user_id)
    .fetch_one(db)
    .await
}

pub async fn remove_schedule<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    item: Uuid,
    locale: Option<&str>,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar("DELETE FROM publication_schedules WHERE space_id=$1 AND item_id=$2 AND ($3::text IS NULL OR locale=$3) RETURNING id")
        .bind(space).bind(item).bind(locale).fetch_all(db).await
}

// Workers and editors serialize on the same locale row, always before modifying the job.
pub async fn claim_schedule<'e>(db: impl PgExecutor<'e>) -> Result<Option<Schedule>, sqlx::Error> {
    sqlx::query_as("SELECT s.* FROM publication_schedules s
        JOIN content_locales l ON l.space_id=s.space_id AND l.item_id=s.item_id AND l.locale=s.locale
        WHERE s.failure IS NULL AND s.publish_at <= now()
        ORDER BY s.publish_at LIMIT 1 FOR UPDATE OF l, s SKIP LOCKED")
        .fetch_optional(db).await
}

pub async fn fail_schedule<'e>(
    db: impl PgExecutor<'e>,
    s: &Schedule,
    code: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE publication_schedules SET failure=$3 WHERE space_id=$1 AND id=$2")
        .bind(s.space_id)
        .bind(s.id)
        .bind(code)
        .execute(db)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------- revisions

#[derive(Debug, Clone, FromRow)]
pub struct RevisionRow {
    pub id: Uuid,
    pub item_id: Uuid,
    pub locale: String,
    pub revision_number: i32,
    pub schema_versions: Value,
    pub content: Value,
    pub content_hash: String,
    pub author_kind: String,
    pub author_id: Option<Uuid>,
    pub author_label: String,
    pub message: Option<String>,
    pub created_at: OffsetDateTime,
}

const REV_COLS: &str = "id, item_id, locale, revision_number, schema_versions, content, content_hash, author_kind, \
    author_id, author_label, message, created_at";

pub struct NewRevision<'a> {
    pub id: Uuid,
    pub space_id: Uuid,
    pub item_id: Uuid,
    pub locale: &'a str,
    pub revision_number: i32,
    pub schema_versions: &'a Value,
    pub content: &'a Value,
    pub content_hash: &'a str,
    pub author_kind: &'a str,
    pub author_id: Option<Uuid>,
    pub author_label: &'a str,
    pub message: Option<&'a str>,
}

pub async fn insert_revision<'e>(
    db: impl PgExecutor<'e>,
    r: NewRevision<'_>,
) -> Result<RevisionRow, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "INSERT INTO content_revisions (id, space_id, item_id, locale, revision_number, schema_versions, content,
            content_hash, author_kind, author_id, author_label, message)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING {REV_COLS}"
    ))
    .bind(r.id)
    .bind(r.space_id)
    .bind(r.item_id)
    .bind(r.locale)
    .bind(r.revision_number)
    .bind(r.schema_versions)
    .bind(r.content)
    .bind(r.content_hash)
    .bind(r.author_kind)
    .bind(r.author_id)
    .bind(r.author_label)
    .bind(r.message)
    .fetch_one(db)
    .await
}

pub async fn find_revision<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    id: Uuid,
) -> Result<Option<RevisionRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {REV_COLS} FROM content_revisions WHERE space_id = $1 AND id = $2"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn find_revision_by_number<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    number: i32,
) -> Result<Option<RevisionRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {REV_COLS} FROM content_revisions WHERE space_id = $1 AND item_id = $2 AND locale = $3 AND revision_number = $4"
    ))
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .bind(number)
    .fetch_optional(db)
    .await
}

#[derive(Debug, Clone, FromRow)]
pub struct RevisionSummaryRow {
    pub id: Uuid,
    pub revision_number: i32,
    pub content_hash: String,
    pub author_kind: String,
    pub author_label: String,
    pub message: Option<String>,
    pub created_at: OffsetDateTime,
}

pub async fn list_revisions<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    limit: i64,
) -> Result<Vec<RevisionSummaryRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, revision_number, content_hash, author_kind, author_label, message, created_at
         FROM content_revisions WHERE space_id = $1 AND item_id = $2 AND locale = $3
         ORDER BY revision_number DESC LIMIT $4",
    )
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn max_revision_number<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    item_id: Uuid,
    locale: &str,
) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar("SELECT COALESCE(max(revision_number), 0) FROM content_revisions WHERE space_id=$3 AND item_id = $1 AND locale = $2")
        .bind(item_id)
        .bind(locale)
        .bind(space)
        .fetch_one(db)
        .await
}

// ---------------------------------------------------------------- locales

#[derive(Debug, Clone, FromRow)]
pub struct LocaleRow {
    pub item_id: Uuid,
    pub locale: String,
    pub path: String,
    pub archived: bool,
    pub draft_revision_id: Uuid,
    pub published_revision_id: Option<Uuid>,
    pub version: i32,
    pub workflow_state: String,
    pub published_at: Option<OffsetDateTime>,
    pub published_version: Option<i32>,
    pub updated_at: OffsetDateTime,
}

const LOC_COLS: &str = "item_id, locale, path, archived, draft_revision_id, published_revision_id, version, \
    workflow_state, published_at, published_version, updated_at";

pub async fn insert_locale<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    path: &str,
    draft_revision_id: Uuid,
    version: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO content_locales (item_id, space_id, locale, path, draft_revision_id, version)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(item_id)
    .bind(space_id)
    .bind(locale)
    .bind(path)
    .bind(draft_revision_id)
    .bind(version)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn active_path(
    db: impl PgExecutor<'_>,
    space_id: Uuid,
    locale: &str,
    path: &str,
) -> Result<Option<(Uuid, i32)>, sqlx::Error> {
    sqlx::query_as("SELECT item_id, version FROM content_locales WHERE space_id=$1 AND locale=$2 AND path=$3 AND NOT archived")
        .bind(space_id).bind(locale).bind(path).fetch_optional(db).await
}

pub async fn find_locale<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
) -> Result<Option<LocaleRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {LOC_COLS} FROM content_locales WHERE space_id = $1 AND item_id = $2 AND locale = $3"
    ))
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .fetch_optional(db)
    .await
}

/// Row lock used to serialise writers of one (item, locale).
pub async fn lock_locale<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
) -> Result<Option<LocaleRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {LOC_COLS} FROM content_locales WHERE space_id = $1 AND item_id = $2 AND locale = $3 FOR UPDATE"
    ))
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .fetch_optional(db)
    .await
}

pub async fn list_locales<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
) -> Result<Vec<LocaleRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {LOC_COLS} FROM content_locales WHERE space_id = $1 AND item_id = $2 ORDER BY locale"
    ))
    .bind(space_id)
    .bind(item_id)
    .fetch_all(db)
    .await
}

/// Advances the draft pointer only if the stored version matches (optimistic control).
pub async fn advance_draft<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    revision_id: Uuid,
    new_version: i32,
    expected_version: i32,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE content_locales SET draft_revision_id = $4, version = $5, workflow_state = 'draft', updated_at = now()
         WHERE space_id = $1 AND item_id = $2 AND locale = $3 AND version = $6",
    )
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .bind(revision_id)
    .bind(new_version)
    .bind(expected_version)
    .execute(db)
    .await
    .map(|r| r.rows_affected() == 1)
}

pub async fn set_path<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    path: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE content_locales SET path = $4, updated_at = now() WHERE space_id = $1 AND item_id = $2 AND locale = $3")
        .bind(space_id)
        .bind(item_id)
        .bind(locale)
        .bind(path)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn set_workflow_state<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    state: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE content_locales SET workflow_state = $4 WHERE space_id = $1 AND item_id = $2 AND locale = $3")
        .bind(space_id)
        .bind(item_id)
        .bind(locale)
        .bind(state)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn set_published<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    revision_id: Option<Uuid>,
    revision_number: Option<i32>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE content_locales SET published_revision_id = $4, published_version = $5,
            published_at = CASE WHEN $4::uuid IS NULL THEN NULL ELSE now() END, updated_at = now()
         WHERE space_id = $1 AND item_id = $2 AND locale = $3",
    )
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .bind(revision_id)
    .bind(revision_number)
    .execute(db)
    .await
    .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_publication_event<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    item_id: Uuid,
    locale: &str,
    revision_id: Option<Uuid>,
    action: &str,
    actor_kind: &str,
    actor_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO publication_events (id, space_id, item_id, locale, revision_id, action, actor_kind, actor_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(item_id)
    .bind(locale)
    .bind(revision_id)
    .bind(action)
    .bind(actor_kind)
    .bind(actor_id)
    .execute(db)
    .await
    .map(|_| ())
}

// ---------------------------------------------------------------- references

pub struct NewRelation<'a> {
    pub field: &'a str,
    pub target_kind: &'a str,
    pub target_id: Uuid,
}

pub async fn insert_relations<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    revision_id: Uuid,
    item_id: Uuid,
    rels: &[NewRelation<'_>],
) -> Result<(), sqlx::Error> {
    if rels.is_empty() {
        return Ok(());
    }
    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
        "INSERT INTO relations (space_id, source_revision_id, source_item_id, source_field, target_kind, target_id) ",
    );
    qb.push_values(rels, |mut b, r| {
        b.push_bind(space_id)
            .push_bind(revision_id)
            .push_bind(item_id)
            .push_bind(r.field)
            .push_bind(r.target_kind)
            .push_bind(r.target_id);
    });
    qb.build().execute(db).await.map(|_| ())
}

/// Items whose *current* draft or published revision references the target.
pub async fn referencing_items<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    target_kind: &str,
    target_id: Uuid,
) -> Result<Vec<(Uuid, String, bool)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT DISTINCT cl.item_id, cl.locale, COALESCE(cl.published_revision_id = r.source_revision_id, false) AS published
         FROM relations r
         JOIN content_locales cl ON cl.space_id = r.space_id
              AND (cl.draft_revision_id = r.source_revision_id OR cl.published_revision_id = r.source_revision_id)
         WHERE r.space_id = $1 AND r.target_kind = $2 AND r.target_id = $3 AND NOT cl.archived",
    )
    .bind(space_id)
    .bind(target_kind)
    .bind(target_id)
    .fetch_all(db)
    .await
}

// ---------------------------------------------------------------- search

#[derive(Debug, Clone, FromRow)]
pub struct ContentSummaryRow {
    pub block_versions: sqlx::types::Json<std::collections::BTreeMap<String, Vec<i32>>>,
    pub id: Uuid,
    pub name: String,
    pub folder_id: Option<Uuid>,
    pub content_type: String,
    pub locale: String,
    pub path: String,
    pub version: i32,
    pub workflow_state: String,
    pub published_version: Option<i32>,
    pub published_at: Option<OffsetDateTime>,
    pub updated_at: OffsetDateTime,
    pub archived: bool,
    pub author_label: String,
    pub author_kind: String,
}

#[derive(Debug, Default, Clone)]
pub struct SearchFilter {
    pub locale: String,
    pub folder_id: Option<Uuid>,
    pub content_type: Option<String>,
    pub query: Option<String>,
    /// draft | published | changed | unpublished
    pub status: Option<String>,
    pub path_prefix: Option<String>,
    pub include_archived: bool,
    pub cursor: Option<Cursor>,
    pub limit: i64,
}

pub async fn search<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    f: &SearchFilter,
) -> Result<Vec<ContentSummaryRow>, sqlx::Error> {
    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
        "SELECT i.id, i.name, i.folder_id, d.key AS content_type, cl.locale, cl.path, cl.version, cl.workflow_state,
                cl.published_version, cl.published_at, cl.updated_at, cl.archived, r.author_label, r.author_kind,
                r.schema_versions - d.key AS block_versions
         FROM content_locales cl
         JOIN content_items i ON i.id = cl.item_id
         JOIN component_definitions d ON d.id = i.content_type_id
         JOIN content_revisions r ON r.id = cl.draft_revision_id
         WHERE cl.space_id = ",
    );
    qb.push_bind(space_id)
        .push(" AND cl.locale = ")
        .push_bind(f.locale.clone());
    if !f.include_archived {
        qb.push(" AND NOT cl.archived");
    }
    if let Some(folder) = f.folder_id {
        qb.push(" AND i.folder_id = ").push_bind(folder);
    }
    if let Some(t) = &f.content_type {
        qb.push(" AND d.key = ").push_bind(t.clone());
    }
    if let Some(q) = &f.query {
        let like = format!(
            "%{}%",
            q.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        qb.push(" AND (i.name ILIKE ")
            .push_bind(like.clone())
            .push(" OR cl.path ILIKE ")
            .push_bind(like)
            .push(")");
    }
    if let Some(p) = &f.path_prefix {
        qb.push(" AND (cl.path = ")
            .push_bind(p.clone())
            .push(" OR cl.path LIKE ")
            .push_bind(format!("{}/%", p.trim_end_matches('/')))
            .push(")");
    }
    match f.status.as_deref() {
        Some("draft") | Some("unpublished") => {
            qb.push(" AND cl.published_revision_id IS NULL");
        }
        Some("published") => {
            qb.push(" AND cl.published_revision_id IS NOT NULL");
        }
        Some("changed") => {
            qb.push(" AND cl.published_revision_id IS NOT NULL AND cl.published_revision_id <> cl.draft_revision_id");
        }
        _ => {}
    }
    if let Some(c) = f.cursor {
        qb.push(" AND (cl.updated_at, i.id) < (")
            .push_bind(c.ts)
            .push(", ")
            .push_bind(c.id)
            .push(")");
    }
    qb.push(" ORDER BY cl.updated_at DESC, i.id DESC LIMIT ")
        .push_bind(f.limit);
    qb.build_query_as().fetch_all(db).await
}

#[derive(Debug, Clone, FromRow, Default)]
pub struct SpaceStats {
    pub contents: i64,
    pub drafts: i64,
    pub changed: i64,
    pub published_week: i64,
}

pub async fn stats<'e>(db: impl PgExecutor<'e>, space_id: Uuid) -> Result<SpaceStats, sqlx::Error> {
    sqlx::query_as(
        "SELECT count(DISTINCT item_id) AS contents,
                count(*) FILTER (WHERE published_revision_id IS NULL) AS drafts,
                count(*) FILTER (WHERE published_revision_id IS NOT NULL AND published_revision_id <> draft_revision_id) AS changed,
                count(*) FILTER (WHERE published_at > now() - interval '7 days') AS published_week
         FROM content_locales WHERE space_id = $1 AND NOT archived",
    )
    .bind(space_id)
    .fetch_one(db)
    .await
}
