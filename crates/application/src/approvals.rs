//! Publication requests: an agent proposes a revision, a human approves (bound to the
//! revision id and its SHA-256), the approval expires and cannot authorise another revision.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::outbox::{self, events};
use crate::{App, SpaceAccess, audit, contents, mappers};
use epiccms_domain::auth::Scope;
use epiccms_persistence::contents as content_repo;
use epiccms_persistence::workflow::{self as repo, NewPublicationRequest};
use epiccms_shared_contracts::*;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

pub async fn request(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreatePublicationRequest,
) -> AppResult<PublicationRequestDto> {
    access.require(Scope::ContentWrite)?;
    let locale = contents::resolve_locale(access, req.locale.as_deref())?;
    let rev = content_repo::find_revision_by_number(
        &app.db,
        access.id(),
        req.content_id,
        &locale,
        req.revision,
    )
    .await?
    .ok_or_else(|| AppError::not_found("revision"))?;
    if let Some(n) = &req.note
        && n.chars().count() > 1000
    {
        return Err(AppError::invalid(
            "/note",
            "too_long",
            "note is limited to 1000 characters",
        ));
    }
    let report = contents::validate(
        app,
        access,
        req.content_id,
        Some(&locale),
        Some(
            epiccms_domain::Document::from_value(rev.content.clone())
                .map_err(AppError::Internal)?,
        ),
    )
    .await?;
    if !report.valid {
        return Err(AppError::Validation(report.issues));
    }
    let mut tx = app.db.begin().await?;
    let id = repo::insert_publication_request(
        &mut *tx,
        NewPublicationRequest {
            space_id: access.id(),
            item_id: req.content_id,
            locale: &locale,
            revision_id: rev.id,
            revision_number: rev.revision_number,
            content_hash: &rev.content_hash,
            requested_by_kind: actor.kind.as_str(),
            requested_by: actor.id,
            requested_label: &actor.label,
            note: req.note.as_deref(),
            expires_at: OffsetDateTime::now_utc() + Duration::hours(app.config.approval_ttl_hours),
        },
    )
    .await?;
    if !crate::editorial::enabled(&mut tx, access.id()).await? {
        content_repo::set_workflow_state(&mut *tx, access.id(), req.content_id, &locale, "ready")
            .await?;
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "publication.requested",
        Some(("content", req.content_id)),
        json!({"request": id, "revision": rev.revision_number, "hash": rev.content_hash}),
    )
    .await?;
    outbox::emit(&mut *tx, access.id(), events::PUBLICATION_REQUESTED, json!({"requestId": id, "contentId": req.content_id, "locale": locale, "revision": rev.revision_number})).await?;
    tx.commit().await?;
    get(app, access, id).await
}

pub async fn get(app: &App, access: &SpaceAccess, id: Uuid) -> AppResult<PublicationRequestDto> {
    access.require(Scope::ContentRead)?;
    repo::find_publication_request(&app.db, access.id(), id)
        .await?
        .map(mappers::publication_request)
        .ok_or_else(|| AppError::not_found("publication request"))
}

pub async fn list(
    app: &App,
    access: &SpaceAccess,
    status: Option<&str>,
) -> AppResult<Vec<PublicationRequestDto>> {
    access.require(Scope::ContentRead)?;
    Ok(
        repo::list_publication_requests(&app.db, access.id(), status, 100)
            .await?
            .into_iter()
            .map(mappers::publication_request)
            .collect(),
    )
}

/// Human decision. Approval requires `content:publish`; agents can never approve.
pub async fn decide(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: DecidePublicationRequest,
) -> AppResult<PublicationRequestDto> {
    access.require(Scope::ContentPublish)?;
    if actor.is_agent() || actor.token.is_some() {
        return Err(AppError::forbidden(
            "publication requests must be decided by a human user",
        ));
    }
    let pr = repo::find_publication_request(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("publication request"))?;
    if pr.status != "pending" {
        return Err(AppError::conflict(format!("request is {}", pr.status)));
    }
    let status = match req.decision.as_str() {
        "approve" => "approved",
        "reject" => "rejected",
        _ => {
            return Err(AppError::invalid(
                "/decision",
                "invalid_decision",
                "decision must be approve or reject",
            ));
        }
    };
    let mut tx = app.db.begin().await?;
    if !repo::decide_publication_request(&mut *tx, access.id(), id, status, actor.user_id).await? {
        return Err(AppError::conflict("request expired or already decided"));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        &format!("publication.{status}"),
        Some(("content", pr.item_id)),
        json!({"request": id, "revision": pr.revision_number, "hash": pr.content_hash}),
    )
    .await?;
    tx.commit().await?;
    if status == "approved" && req.publish {
        contents::publish(
            app,
            actor,
            access,
            pr.item_id,
            PublishRequest {
                locale: Some(pr.locale.clone()),
                revision: pr.revision_number,
                idempotency_key: Some(format!("approval-{id}")),
            },
        )
        .await?;
        repo::decide_publication_request(&app.db, access.id(), id, "published", actor.user_id)
            .await?;
    }
    get(app, access, id).await
}
