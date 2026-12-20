//! Human conversations are private to a space, item and translation.
use crate::{Actor, App, AppError, AppResult, SpaceAccess, audit, contents};
use epiccms_domain::auth::{ActorKind, Scope};
use epiccms_persistence::{contents as repo, spaces};
use epiccms_shared_contracts::{Discussion, DiscussionEvent, DiscussionRequest};
use serde_json::json;
use uuid::Uuid;

fn human(actor: &Actor, access: &SpaceAccess) -> AppResult<Uuid> {
    access.require(Scope::ContentRead)?;
    actor
        .user_id
        .filter(|_| actor.kind == ActorKind::User && access.role.is_some())
        .ok_or_else(|| AppError::forbidden("Session utilisateur requise."))
}

async fn events(
    app: &App,
    space: Uuid,
    item: Option<Uuid>,
    locale: Option<&str>,
    inbox: Option<Uuid>,
) -> AppResult<Vec<DiscussionEvent>> {
    let rows=sqlx::query_as::<_,(Uuid,Uuid,String,String,i32,String,String,String,Option<String>,time::OffsetDateTime)>(
        "SELECT e.id,e.item_id,l.path,e.locale,e.revision,a.display_name,e.kind,e.message,r.display_name,e.created_at
         FROM editorial_events e JOIN users a ON a.id=e.author_id LEFT JOIN users r ON r.id=e.recipient_id
         JOIN content_locales l ON l.space_id=e.space_id AND l.item_id=e.item_id AND l.locale=e.locale
         WHERE e.space_id=$1 AND NOT l.archived AND
         ((e.item_id=$2 AND e.locale=$3) OR (e.recipient_id=$4 AND e.author_id<>$4 AND NOT EXISTS
            (SELECT 1 FROM editorial_receipts x WHERE x.space_id=e.space_id AND x.user_id=$4 AND x.event_id=e.id)))
         ORDER BY e.created_at DESC,e.id DESC LIMIT 100")
        .bind(space).bind(item).bind(locale).bind(inbox).fetch_all(&app.db).await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                item_id,
                path,
                locale,
                revision,
                author,
                kind,
                message,
                recipient,
                created_at,
            )| DiscussionEvent {
                id,
                item_id,
                path,
                locale,
                revision,
                author,
                kind,
                message,
                recipient,
                created_at,
            },
        )
        .collect())
}

pub async fn inbox(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
) -> AppResult<Vec<DiscussionEvent>> {
    events(app, access.id(), None, None, Some(human(actor, access)?)).await
}

pub async fn read(app: &App, actor: &Actor, access: &SpaceAccess, event: Uuid) -> AppResult<()> {
    let uid = human(actor, access)?;
    sqlx::query("INSERT INTO editorial_receipts(space_id,user_id,event_id)
        SELECT space_id,recipient_id,id FROM editorial_events WHERE space_id=$1 AND recipient_id=$2 AND id=$3
        ON CONFLICT DO NOTHING").bind(access.id()).bind(uid).bind(event).execute(&app.db).await?;
    Ok(())
}

pub async fn get(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    locale: Option<&str>,
) -> AppResult<Discussion> {
    human(actor, access)?;
    let space = access.id();
    let locale = contents::resolve_locale(access, locale)?;
    repo::find_locale(&app.db, space, id, &locale)
        .await?
        .filter(|l| !l.archived)
        .ok_or_else(|| AppError::not_found("translation"))?;
    let members = spaces::list_members(&app.db, space)
        .await?
        .into_iter()
        .map(|m| (m.user_id, m.display_name))
        .collect();
    let (assignee,correction_pending)=sqlx::query_as(
        "SELECT (SELECT u.display_name FROM editorial_events e LEFT JOIN memberships m ON m.space_id=e.space_id AND m.user_id=e.recipient_id
         LEFT JOIN users u ON u.id=m.user_id WHERE e.space_id=$1 AND e.item_id=$2 AND e.locale=$3 AND e.kind='assign' ORDER BY e.created_at DESC,e.id DESC LIMIT 1),
         COALESCE((SELECT kind='correction' FROM editorial_events WHERE space_id=$1 AND item_id=$2 AND locale=$3 AND kind IN ('correction','resolved') ORDER BY created_at DESC,id DESC LIMIT 1),false)")
        .bind(space).bind(id).bind(&locale).fetch_one(&app.db).await?;
    Ok(Discussion {
        members,
        assignee,
        correction_pending,
        events: events(app, space, Some(id), Some(&locale), None).await?,
    })
}

pub(crate) async fn record(
    db: &mut sqlx::PgConnection,
    actor: &Actor,
    space: Uuid,
    loc: &repo::LocaleRow,
    kind: &str,
    message: &str,
    target: Option<Uuid>,
) -> AppResult<()> {
    let recipient = if kind == "assign" || target.is_some() {
        target
    } else {
        sqlx::query_scalar("SELECT recipient_id FROM editorial_events WHERE space_id=$1 AND item_id=$2 AND locale=$3 AND kind='assign' ORDER BY created_at DESC,id DESC LIMIT 1")
            .bind(space).bind(loc.item_id).bind(&loc.locale).fetch_optional(&mut *db).await?.flatten()
    };
    sqlx::query("INSERT INTO editorial_events(id,space_id,item_id,locale,revision,author_id,kind,message,recipient_id,created_at)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,clock_timestamp())")
        .bind(Uuid::now_v7()).bind(space).bind(loc.item_id).bind(&loc.locale).bind(loc.version)
        .bind(actor.user_id).bind(kind).bind(message).bind(recipient).execute(db).await?;
    Ok(())
}

pub async fn post(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: DiscussionRequest,
) -> AppResult<()> {
    human(actor, access)?;
    access.require(Scope::ContentWrite)?;
    let locale = contents::resolve_locale(access, Some(&req.locale))?;
    let space = access.id();
    let msg = req.message.trim();
    let kind = req.kind.as_str();
    if !matches!(kind, "comment" | "assign" | "correction" | "resolved")
        || msg.chars().count() > 2000
        || (matches!(kind, "comment" | "correction") && msg.is_empty())
    {
        return Err(AppError::invalid(
            "/message",
            "invalid_discussion",
            "Action invalide ou message manquant ou trop long (2 000 caractères).",
        ));
    }
    let mut tx = app.db.begin().await?;
    let loc = repo::lock_locale(&mut *tx, space, id, &locale)
        .await?
        .filter(|l| !l.archived)
        .ok_or_else(|| AppError::not_found("translation"))?;
    let last:Option<Uuid>=sqlx::query_scalar("SELECT id FROM editorial_events WHERE space_id=$1 AND item_id=$2 AND locale=$3 ORDER BY created_at DESC,id DESC LIMIT 1")
        .bind(space).bind(id).bind(&locale).fetch_optional(&mut *tx).await?;
    if loc.version != req.expected_version || last != req.expected_event {
        return Err(AppError::conflict(
            "Contenu ou discussion modifiés. Actualisez avant de réessayer.",
        ));
    }
    if let Some(user) = req.recipient_id
        && spaces::find_role(&mut *tx, space, user).await?.is_none()
    {
        return Err(AppError::not_found("member"));
    }
    if kind == "resolved" {
        let last:Option<String>=sqlx::query_scalar("SELECT kind FROM editorial_events WHERE space_id=$1 AND item_id=$2 AND locale=$3 AND kind IN ('correction','resolved') ORDER BY created_at DESC,id DESC LIMIT 1")
            .bind(space).bind(id).bind(&locale).fetch_optional(&mut *tx).await?;
        if last.as_deref() != Some("correction") {
            return Err(AppError::conflict("Aucune correction en attente."));
        }
    }
    record(&mut tx, actor, space, &loc, kind, msg, req.recipient_id).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(space),
        "discussion.posted",
        Some(("content", id)),
        json!({"kind":kind,"locale":locale,"version":loc.version,"recipient":req.recipient_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
