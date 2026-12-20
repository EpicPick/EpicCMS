//! Append-only audit log.
use crate::cursor::Cursor;
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgExecutor, Postgres, QueryBuilder};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct AuditRow {
    pub id: Uuid,
    pub space_id: Option<Uuid>,
    pub actor_kind: String,
    pub actor_id: Option<Uuid>,
    pub actor_label: String,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub request_id: Option<String>,
    pub changes: Value,
    pub created_at: DateTime<Utc>,
}

pub struct NewAudit<'a> {
    pub space_id: Option<Uuid>,
    pub actor_kind: &'a str,
    pub actor_id: Option<Uuid>,
    pub actor_label: &'a str,
    pub action: &'a str,
    pub target_type: Option<&'a str>,
    pub target_id: Option<Uuid>,
    pub request_id: Option<&'a str>,
    pub changes: Value,
}

pub async fn insert<'e>(db: impl PgExecutor<'e>, a: NewAudit<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_events (id, space_id, actor_kind, actor_id, actor_label, action, target_type, target_id, request_id, changes)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(Uuid::now_v7())
    .bind(a.space_id)
    .bind(a.actor_kind)
    .bind(a.actor_id)
    .bind(a.actor_label)
    .bind(a.action)
    .bind(a.target_type)
    .bind(a.target_id)
    .bind(a.request_id)
    .bind(a.changes)
    .execute(db)
    .await
    .map(|_| ())
}

#[derive(Debug, Default, Clone)]
pub struct AuditFilter {
    pub actor_kind: Option<String>,
    pub action_prefix: Option<String>,
    pub target_id: Option<Uuid>,
    pub cursor: Option<Cursor>,
    pub limit: i64,
}

pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    space_id: Uuid,
    f: &AuditFilter,
) -> Result<Vec<AuditRow>, sqlx::Error> {
    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
        "SELECT id, space_id, actor_kind, actor_id, actor_label, action, target_type, target_id, request_id, changes, created_at
         FROM audit_events WHERE space_id = ",
    );
    qb.push_bind(space_id);
    if let Some(k) = &f.actor_kind {
        qb.push(" AND actor_kind = ").push_bind(k.clone());
    }
    if let Some(p) = &f.action_prefix {
        qb.push(" AND action LIKE ").push_bind(format!("{p}%"));
    }
    if let Some(t) = f.target_id {
        qb.push(" AND target_id = ").push_bind(t);
    }
    if let Some(c) = f.cursor {
        qb.push(" AND (created_at, id) < (")
            .push_bind(c.ts)
            .push(", ")
            .push_bind(c.id)
            .push(")");
    }
    qb.push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(f.limit);
    qb.build_query_as().fetch_all(db).await
}

/// Assistant requests (chat turns and editor suggestions) of an actor since `since`.
pub async fn count_assistant_requests<'e>(
    db: impl PgExecutor<'e>,
    actor_id: Uuid,
    since: chrono::DateTime<chrono::Utc>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE actor_id = $1 AND created_at >= $2 \
         AND action IN ('assistant.chat', 'assistant.proposed')",
    )
    .bind(actor_id)
    .bind(since)
    .fetch_one(db)
    .await
}
