//! One job per translation. The locale lock serializes scheduling, cancellation
//! and publication; a worker crash rolls back both publication and job removal.
use super::*;
use epiccms_domain::auth::ActorKind;

fn publisher(actor: &Actor, access: &SpaceAccess) -> AppResult<Uuid> {
    access.require(Scope::ContentPublish)?;
    actor
        .user_id
        .filter(|_| actor.kind == ActorKind::User)
        .ok_or_else(|| AppError::forbidden("scheduling requires a human publisher"))
}

fn dto(s: repo::Schedule) -> PublicationSchedule {
    PublicationSchedule {
        id: s.id,
        locale: s.locale,
        revision: s.revision,
        publish_at: s.publish_at,
        failure: s.failure,
    }
}

pub async fn get(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    requested: Option<&str>,
) -> AppResult<Option<PublicationSchedule>> {
    publisher(actor, access)?;
    let locale = resolve_locale(access, requested)?;
    repo::find_locale(&app.db, access.id(), id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    Ok(repo::schedule(&app.db, access.id(), id, &locale)
        .await?
        .map(dto))
}

pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: ScheduleRequest,
) -> AppResult<PublicationSchedule> {
    let user_id = publisher(actor, access)?;
    let locale = resolve_locale(access, req.locale.as_deref())?;
    let space = access.id();
    let mut tx = app.db.begin().await?;
    let loc = repo::lock_locale(&mut *tx, space, id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    check_expected(Some(req.revision), &loc)?;
    crate::editorial::check_publish(&mut tx, space, &loc, loc.draft_revision_id).await?;
    if loc.archived || loc.published_version == Some(req.revision) {
        return Err(AppError::conflict("a new, active draft is required"));
    }
    if epiccms_persistence::campaigns::reserved(&mut *tx, space, id, &locale).await? {
        return Err(AppError::conflict(
            "Cette page fait partie d’une campagne programmée ou temporaire.",
        ));
    }
    if repo::schedule(&mut *tx, space, id, &locale)
        .await?
        .is_some()
    {
        return Err(AppError::conflict("cancel the existing schedule first"));
    }
    let rev = repo::find_revision(&mut *tx, space, loc.draft_revision_id)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    validate_publication(app, &mut tx, space, &locale, rev.content).await?;
    if req.publish_at <= time::OffsetDateTime::now_utc() {
        return Err(AppError::invalid(
            "/publishAt",
            "past",
            "choose a future date",
        ));
    }
    let job = dto(repo::insert_schedule(
        &mut *tx,
        &repo::Schedule {
            id: Uuid::now_v7(),
            space_id: space,
            item_id: id,
            locale,
            user_id,
            revision: req.revision,
            publish_at: req.publish_at,
            failure: None,
        },
    )
    .await?);
    audit::record(
        &mut *tx,
        actor,
        Some(space),
        "content.scheduled",
        Some(("content", id)),
        json!(job),
    )
    .await?;
    tx.commit().await?;
    Ok(job)
}

pub async fn cancel(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    requested: Option<&str>,
    job: Uuid,
) -> AppResult<()> {
    publisher(actor, access)?;
    let locale = resolve_locale(access, requested)?;
    let space = access.id();
    let mut tx = app.db.begin().await?;
    repo::lock_locale(&mut *tx, space, id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    let current = repo::schedule(&mut *tx, space, id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("schedule"))?;
    if current.id != job {
        return Err(AppError::conflict("schedule changed"));
    }
    repo::remove_schedule(&mut *tx, space, id, Some(&locale)).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(space),
        "content.schedule_cancelled",
        Some(("content", id)),
        json!(dto(current)),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn execute(app: &App, tx: &mut Tx<'_>, job: &repo::Schedule) -> AppResult<i64> {
    let user = epiccms_persistence::identity::find_user(&mut **tx, job.user_id)
        .await?
        .filter(|u| u.status == "active")
        .ok_or_else(|| AppError::forbidden("inactive publisher"))?;
    let actor = crate::auth::user_actor(&user);
    let access = app.access(&actor, &job.space_id.to_string()).await?;
    resolve_locale(&access, Some(&job.locale))?;
    publish_locked(
        app,
        tx,
        &actor,
        &access,
        job.item_id,
        &job.locale,
        job.revision,
        Publication::Checked,
    )
    .await
}

pub async fn run_due(app: &App, limit: i64) -> AppResult<()> {
    for _ in 0..limit {
        let mut tx = app.db.begin().await?;
        let Some(job) = repo::claim_schedule(&mut *tx).await? else {
            break;
        };
        match execute(app, &mut tx, &job).await {
            Ok(generation) => {
                tx.commit().await?;
                app.cache.set_generation(job.space_id, generation).await;
            }
            Err(e) if e.status() < 500 && e.status() != 429 => {
                repo::fail_schedule(&mut *tx, &job, e.code()).await?;
                audit::record(&mut *tx,&Actor::system("scheduler"),Some(job.space_id),"content.schedule_failed",Some(("content",job.item_id)),
                    json!({"schedule":job.id,"reason":e.code(),"revision":job.revision,"locale":job.locale})).await?;
                tx.commit().await?;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
