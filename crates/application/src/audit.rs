//! Audit trail (append-only) — every mutation records actor, action, target and request id.
use crate::actor::Actor;
use crate::error::AppResult;
use crate::mappers;
use crate::{App, SpaceAccess};
use epiccms_domain::auth::Scope;
use epiccms_persistence::audit::{self, AuditFilter, NewAudit};
use epiccms_persistence::cursor::{Cursor, page_size};
use epiccms_shared_contracts::{AuditEventDto, Page};
use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

pub async fn record<'e>(
    db: impl PgExecutor<'e>,
    actor: &Actor,
    space_id: Option<Uuid>,
    action: &str,
    target: Option<(&str, Uuid)>,
    changes: Value,
) -> AppResult<()> {
    audit::insert(
        db,
        NewAudit {
            space_id,
            actor_kind: actor.kind.as_str(),
            actor_id: actor.id,
            actor_label: &actor.label,
            action,
            target_type: target.map(|t| t.0),
            target_id: target.map(|t| t.1),
            request_id: actor.request_id.as_deref(),
            changes,
        },
    )
    .await?;
    metrics::counter!("epiccms_mutations_total", "action" => action.to_string(), "actor" => actor.kind.as_str()).increment(1);
    Ok(())
}

#[derive(Debug, Default, Clone)]
pub struct AuditQuery {
    pub actor_kind: Option<String>,
    pub action: Option<String>,
    pub target_id: Option<Uuid>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

pub async fn list(
    app: &App,
    access: &SpaceAccess,
    q: AuditQuery,
) -> AppResult<Page<AuditEventDto>> {
    access.require(Scope::AuditRead)?;
    let limit = page_size(q.limit, 50, 200);
    let rows = audit::list(
        &app.db,
        access.id(),
        &AuditFilter {
            actor_kind: q.actor_kind,
            action_prefix: q.action,
            target_id: q.target_id,
            cursor: q.cursor.as_deref().and_then(Cursor::decode),
            limit: limit + 1,
        },
    )
    .await?;
    Ok(mappers::page(
        rows,
        limit,
        |r| Cursor {
            ts: r.created_at,
            id: r.id,
        },
        mappers::audit,
    ))
}
