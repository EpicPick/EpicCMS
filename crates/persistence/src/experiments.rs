//! A/B tests and their totals (every query is scoped by `space_id`).
use sqlx::{FromRow, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct ExperimentRow {
    pub id: Uuid,
    pub item_id: Uuid,
    pub name: String,
    pub goal: String,
    pub share: i32,
    pub status: String,
    pub winner: Option<String>,
    pub note: String,
    pub phase: i32,
    pub started_at: Option<OffsetDateTime>,
    pub ended_at: Option<OffsetDateTime>,
}

const COLS: &str =
    "id, item_id, name, goal, share, status, winner, note, phase, started_at, ended_at";

/// Tests of the space, or only `ids`.
pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    ids: Option<&[Uuid]>,
) -> Result<Vec<ExperimentRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM experiments WHERE space_id = $1 AND ($2::uuid[] IS NULL OR id = ANY($2))
         ORDER BY (status = 'ended'), COALESCE(started_at, created_at) DESC LIMIT 500"
    ))
    .bind(space)
    .bind(ids)
    .fetch_all(db)
    .await
}

/// Serialises the changes of one test, its creation included: there is no row to lock yet.
pub async fn serialize<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(id)
        .execute(db)
        .await
        .map(|_| ())
}

pub async fn lock<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
) -> Result<Option<ExperimentRow>, sqlx::Error> {
    sqlx::query_as(crate::sql!(
        "SELECT {COLS} FROM experiments WHERE space_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(space)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn save<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    e: &ExperimentRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO experiments (space_id, id, item_id, name, goal, share, status, winner, note, phase, started_at, ended_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         ON CONFLICT (space_id, id) DO UPDATE SET name = $4, goal = $5, share = $6, status = $7, winner = $8,
             note = $9, phase = $10, started_at = $11, ended_at = $12",
    )
    .bind(space)
    .bind(e.id)
    .bind(e.item_id)
    .bind(&e.name)
    .bind(&e.goal)
    .bind(e.share)
    .bind(&e.status)
    .bind(&e.winner)
    .bind(&e.note)
    .bind(e.phase)
    .bind(e.started_at)
    .bind(e.ended_at)
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn delete<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query("DELETE FROM experiments WHERE space_id = $1 AND id = $2 AND status <> 'running'")
        .bind(space)
        .bind(id)
        .execute(db)
        .await
        .map(|r| r.rows_affected() > 0)
}

/// Whether a published revision of the content holds the test.
pub async fn online<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    item: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM content_locales cl
             JOIN content_revisions r ON r.id = cl.published_revision_id
             WHERE cl.space_id = $1 AND cl.item_id = $2 AND NOT cl.archived
               AND r.content::text LIKE '%' || $3 || '%')",
    )
    .bind(space)
    .bind(item)
    .bind(id.to_string())
    .fetch_one(db)
    .await
}

/// Published translations of a content: (locale, path, revision).
pub async fn published<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    item: Uuid,
) -> Result<Vec<(String, String, Option<i32>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT locale, path, published_version FROM content_locales
         WHERE space_id = $1 AND item_id = $2 AND NOT archived AND published_revision_id IS NOT NULL",
    )
    .bind(space)
    .bind(item)
    .fetch_all(db)
    .await
}

/// Adds one visitor or one result to a running test. False when it does not run, or when
/// the result is not its goal.
#[allow(clippy::too_many_arguments)]
pub async fn count<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    id: Uuid,
    variant: &str,
    goal: Option<&str>,
    value: f64,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "INSERT INTO experiment_counts (space_id, experiment_id, phase, variant, views, goals, value, value_sq)
         SELECT space_id, id, phase, $3, CASE WHEN $4::text IS NULL THEN 1 ELSE 0 END,
                CASE WHEN $4::text IS NULL THEN 0 ELSE 1 END, $5, $5 * $5
         FROM experiments WHERE space_id = $1 AND id = $2 AND status = 'running' AND ($4::text IS NULL OR goal = $4)
         ON CONFLICT (space_id, experiment_id, phase, day, variant) DO UPDATE SET
             views = experiment_counts.views + EXCLUDED.views, goals = experiment_counts.goals + EXCLUDED.goals,
             value = experiment_counts.value + EXCLUDED.value, value_sq = experiment_counts.value_sq + EXCLUDED.value_sq",
    )
    .bind(space)
    .bind(id)
    .bind(variant)
    .bind(goal)
    .bind(value)
    .execute(db)
    .await
    .map(|r| r.rows_affected() > 0)
}

#[derive(Debug, Clone, FromRow)]
pub struct CountRow {
    pub experiment_id: Uuid,
    pub phase: i32,
    pub day: Date,
    pub variant: String,
    pub views: i64,
    pub goals: i64,
    pub value: f64,
    pub value_sq: f64,
}

pub async fn counts<'e>(
    db: impl PgExecutor<'e>,
    space: Uuid,
    ids: &[Uuid],
) -> Result<Vec<CountRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT experiment_id, phase, day, variant, views, goals, value, value_sq FROM experiment_counts
         WHERE space_id = $1 AND experiment_id = ANY($2) ORDER BY day",
    )
    .bind(space)
    .bind(ids)
    .fetch_all(db)
    .await
}
