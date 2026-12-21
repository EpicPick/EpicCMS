//! Space-wide editorial policy. Only human members can configure or advance it.
use crate::{Actor, App, AppError, AppResult, SpaceAccess, audit, contents};
use epiccms_domain::auth::{ActorKind, Role, Scope};
use epiccms_persistence::{contents as repo, workflow};
use epiccms_shared_contracts::{ContentDto, TransitionRequest, Workflow};
use serde_json::json;
use uuid::Uuid;

fn member(actor: &Actor, access: &SpaceAccess) -> AppResult<Role> {
    access
        .role
        .filter(|_| actor.kind == ActorKind::User && actor.user_id.is_some())
        .ok_or_else(|| AppError::forbidden("Une session utilisateur est requise."))
}

async fn load<'e>(
    db: impl sqlx::PgExecutor<'e>,
    space: Uuid,
    exclusive: bool,
) -> AppResult<Workflow> {
    let (version, value) = workflow::editorial(db, space, exclusive)
        .await
        .map_err(|e| {
            if e.as_database_error().and_then(|d| d.code()).as_deref() == Some("55P03") {
                AppError::conflict("Le circuit de validation est en cours de modification.")
            } else {
                e.into()
            }
        })?;
    let steps = serde_json::from_value(value).map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Workflow { version, steps })
}

pub async fn get(app: &App, access: &SpaceAccess) -> AppResult<Workflow> {
    access.require(Scope::ContentRead)?;
    load(&app.db, access.id(), false).await
}

pub async fn configure(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    mut req: Workflow,
) -> AppResult<Workflow> {
    access.require(Scope::SettingsWrite)?;
    if !matches!(member(actor, access)?, Role::Owner | Role::Admin) {
        return Err(AppError::forbidden(
            "Configuration réservée aux administrateurs et propriétaires.",
        ));
    }
    for step in &mut req.steps {
        step.label = step.label.trim().to_owned();
    }
    req.validate()
        .map_err(|m| AppError::invalid("/steps", "invalid_workflow", m))?;
    let mut tx = app.db.begin().await?;
    let current = load(&mut *tx, access.id(), true).await?;
    if current.version != req.version {
        return Err(AppError::conflict(
            "Le circuit a changé. Rechargez les paramètres.",
        ));
    }
    if current.steps != req.steps {
        let pending:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM publication_schedules WHERE space_id=$1 AND failure IS NULL)")
            .bind(access.id()).fetch_one(&mut *tx).await?;
        if pending {
            return Err(AppError::conflict(
                "Annulez les publications programmées avant de modifier le circuit.",
            ));
        }
        req.version = workflow::replace_editorial(&mut tx, access.id(), json!(req.steps)).await?;
        audit::record(
            &mut *tx,
            actor,
            Some(access.id()),
            "workflow.configured",
            Some(("space", access.id())),
            json!(req),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(req)
}

pub(crate) async fn enabled(db: &mut sqlx::PgConnection, space: Uuid) -> AppResult<bool> {
    Ok(!load(db, space, false).await?.steps.is_empty())
}

pub(crate) async fn check_publish(
    db: &mut sqlx::PgConnection,
    space: Uuid,
    loc: &repo::LocaleRow,
    revision: Uuid,
) -> AppResult<()> {
    if enabled(db, space).await?
        && (loc.workflow_state != "ready" || loc.draft_revision_id != revision)
    {
        return Err(AppError::conflict(
            "La révision courante de cette langue doit être validée avant publication.",
        ));
    }
    Ok(())
}

pub async fn transition(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: TransitionRequest,
    campaign: Option<Uuid>,
) -> AppResult<ContentDto> {
    access.require(Scope::ContentWrite)?;
    let role = member(actor, access)?;
    let locale = contents::resolve_locale(access, Some(&req.locale))?;
    let mut tx = app.db.begin().await?;
    let loc = contents::locked_head(&mut tx, access.id(), id, &locale, campaign).await?;
    let flow = load(&mut *tx, access.id(), false).await?;
    if loc.archived
        || flow.steps.is_empty()
        || flow.version != req.workflow_version
        || loc.version != req.expected_version
        || loc.workflow_state != req.from
    {
        return Err(AppError::conflict(
            "Circuit, étape ou révision obsolète. Rechargez le contenu.",
        ));
    }
    if !flow
        .targets(&req.from, role)
        .iter()
        .any(|s| s.key == req.to)
    {
        return Err(AppError::forbidden(
            "Transition non autorisée pour ce rôle ou cette étape.",
        ));
    }
    if req.to == "ready" {
        access.require(Scope::ContentPublish)?;
        let rev = repo::find_revision(&mut *tx, access.id(), loc.draft_revision_id)
            .await?
            .ok_or_else(|| AppError::not_found("revision"))?;
        contents::validate_for_campaign(app, &mut tx, access.id(), &locale, rev.content, campaign)
            .await?;
    }
    if let Some(c) = campaign {
        epiccms_persistence::campaigns::move_head(
            &mut *tx,
            access.id(),
            c,
            id,
            &locale,
            loc.version,
            &req.to,
        )
        .await?;
    } else {
        repo::set_workflow_state(&mut *tx, access.id(), id, &locale, &req.to).await?;
    }
    crate::discussion::record(
        &mut tx,
        actor,
        access.id(),
        &loc,
        "transition",
        &format!("{} → {}", req.from, req.to),
        None,
    )
    .await?;
    audit::record(&mut *tx,actor,Some(access.id()),"workflow.transitioned",Some(("content",id)),json!({"locale":locale,"revision":loc.version,"from":req.from,"to":req.to,"workflowVersion":flow.version})).await?;
    tx.commit().await?;
    contents::get_head(app, access, id, Some(&locale), campaign).await
}
