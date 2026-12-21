//! Campaigns: several exact revisions published together at a date, then the previous
//! versions put back. Start and end each happen in one transaction: all or nothing.
use crate::actor::Actor;
use crate::contents::{self, Publication, publish_locked, resolve_locale, unpublish_locked};
use crate::error::{AppError, AppResult};
use crate::{App, SpaceAccess, audit};
use epiccms_domain::auth::{ActorKind, Scope};
use epiccms_persistence::campaigns::{self as repo, CampaignRow, ItemRow};
use epiccms_persistence::{Tx, contents as content_repo};
use epiccms_shared_contracts::*;
use serde_json::{Value, json};
use sqlx::Acquire;
use std::collections::HashMap;
use time::OffsetDateTime;
use uuid::Uuid;

const MAX_ITEMS: usize = 200;

fn publisher(actor: &Actor, access: &SpaceAccess) -> AppResult<Uuid> {
    access.require(Scope::ContentPublish)?;
    actor
        .user_id
        .filter(|_| actor.kind == ActorKind::User)
        .ok_or_else(|| AppError::forbidden("campaigns require a human publisher"))
}

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn conflict(i: &ItemRow, online: Option<i32>) -> bool {
    online != i.base_revision
        && online != Some(i.revision)
        && (i.confirmed_head != Some(i.revision) || i.confirmed_online != online)
}

fn dto(c: CampaignRow, items: Vec<ItemRow>) -> CampaignDto {
    CampaignDto {
        id: c.id,
        name: c.name,
        starts_at: c.starts_at,
        ends_at: c.ends_at,
        status: c.status,
        failure: c.failure,
        items: items
            .into_iter()
            .map(|i| CampaignItemDto {
                conflict: conflict(&i, i.online_revision),
                base_revision: i.base_revision,
                online_revision: i.online_revision,
                preserved: i.preserved,
                content_id: i.item_id,
                name: i.name,
                content_type: i.content_type,
                locale: i.locale,
                path: i.path,
                revision: i.revision,
                current_revision: i.version,
            })
            .collect(),
    }
}

pub async fn list(app: &App, access: &SpaceAccess) -> AppResult<CampaignsDto> {
    access.require(Scope::ContentRead)?;
    let mut items: HashMap<Uuid, Vec<ItemRow>> = HashMap::new();
    for i in repo::items(&app.db, access.id(), None).await? {
        items.entry(i.campaign_id).or_default().push(i);
    }
    Ok(CampaignsDto {
        campaigns: repo::list(&app.db, access.id())
            .await?
            .into_iter()
            .map(|c| {
                let own = items.remove(&c.id).unwrap_or_default();
                dto(c, own)
            })
            .collect(),
        publications: repo::planned(&app.db, access.id())
            .await?
            .into_iter()
            .map(
                |(content_id, name, locale, publish_at)| PlannedPublication {
                    content_id,
                    name,
                    locale,
                    publish_at,
                },
            )
            .collect(),
    })
}

async fn load(app: &App, access: &SpaceAccess, id: Uuid) -> AppResult<CampaignDto> {
    list(app, access)
        .await?
        .campaigns
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| AppError::not_found("campaign"))
}

pub(crate) async fn lock(
    tx: &mut Tx<'_>,
    space: Uuid,
    id: Uuid,
    status: &[&str],
) -> AppResult<CampaignRow> {
    let c = repo::lock(&mut **tx, space, id)
        .await?
        .ok_or_else(|| AppError::not_found("campaign"))?;
    if status.contains(&c.status.as_str()) {
        return Ok(c);
    }
    Err(AppError::conflict(match c.status.as_str() {
        "live" => "Cette campagne est en ligne : arrêtez-la avant de la modifier.",
        "scheduled" => {
            "Cette campagne est programmée : annulez la programmation avant de la modifier."
        }
        "ended" => "Cette campagne est terminée.",
        _ => "Cette campagne n’est pas programmée.",
    }))
}

fn check(req: &SaveCampaignRequest) -> AppResult<String> {
    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-120 characters",
        ));
    }
    if req.ends_at.zip(req.starts_at).is_some_and(|(e, s)| e <= s) {
        return Err(AppError::invalid(
            "/endsAt",
            "invalid_period",
            "La fin doit être après le début.",
        ));
    }
    Ok(name)
}

async fn record(
    tx: &mut Tx<'_>,
    actor: &Actor,
    c: &CampaignRow,
    action: &str,
    mut changes: Value,
) -> AppResult<()> {
    changes["name"] = json!(c.name);
    audit::record(
        &mut **tx,
        actor,
        Some(c.space_id),
        action,
        Some(("campaign", c.id)),
        changes,
    )
    .await?;
    Ok(())
}

pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: SaveCampaignRequest,
) -> AppResult<CampaignDto> {
    access.require(Scope::ContentWrite)?;
    let c = CampaignRow {
        id: Uuid::now_v7(),
        space_id: access.id(),
        name: check(&req)?,
        starts_at: req.starts_at,
        ends_at: req.ends_at,
        status: "draft".into(),
        failure: None,
        user_id: None,
    };
    let mut tx = app.db.begin().await?;
    repo::save(&mut *tx, &c).await?;
    record(&mut tx, actor, &c, "campaign.created", json!({})).await?;
    tx.commit().await?;
    Ok(dto(c, vec![]))
}

pub async fn update(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: SaveCampaignRequest,
) -> AppResult<CampaignDto> {
    access.require(Scope::ContentWrite)?;
    let name = check(&req)?;
    let mut tx = app.db.begin().await?;
    // the end of a running campaign can still move
    let mut c = lock(&mut tx, access.id(), id, &["draft", "failed", "live"]).await?;
    let live = c.status == "live";
    if live {
        publisher(actor, access)?;
        if req.starts_at != c.starts_at || req.ends_at.is_some_and(|e| e <= now()) {
            return Err(AppError::conflict(
                "Seule la fin d’une campagne en ligne peut changer, vers une date future.",
            ));
        }
    }
    c.name = name;
    c.starts_at = req.starts_at;
    c.ends_at = req.ends_at;
    if live && let Some((other, content)) = repo::overlap(&mut *tx, &c).await? {
        return Err(overlapping(&other, &content));
    }
    repo::save(&mut *tx, &c).await?;
    let changes = json!({"status": c.status});
    record(&mut tx, actor, &c, "campaign.updated", changes).await?;
    tx.commit().await?;
    load(app, access, id).await
}

pub async fn delete(app: &App, actor: &Actor, access: &SpaceAccess, id: Uuid) -> AppResult<()> {
    access.require(Scope::ContentWrite)?;
    let mut tx = app.db.begin().await?;
    let c = lock(&mut tx, access.id(), id, &["draft", "failed", "ended"]).await?;
    repo::delete(&mut *tx, access.id(), id).await?;
    record(&mut tx, actor, &c, "campaign.deleted", json!({})).await?;
    tx.commit().await?;
    Ok(())
}

/// Pins a revision (the current draft by default). With `reset_draft`, the draft goes back
/// to the version online, so that ordinary work on the page continues meanwhile.
pub async fn put_item(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: CampaignItemRequest,
) -> AppResult<CampaignDto> {
    access.require(Scope::ContentWrite)?;
    let locale = resolve_locale(access, req.locale.as_deref())?;
    let (space, content) = (access.id(), req.content_id);
    let mut tx = app.db.begin().await?;
    let c = lock(&mut tx, space, id, &["draft", "failed"]).await?;
    let loc = content_repo::lock_locale(&mut *tx, space, content, &locale)
        .await?
        .filter(|l| !l.archived)
        .ok_or_else(|| AppError::not_found("content"))?;
    let revision = req.revision.unwrap_or(loc.version);
    if let Some((_, head, _)) = repo::head(&mut *tx, space, id, content, &locale).await?
        && head != revision
    {
        return Err(AppError::conflict(
            "Cette page est déjà dans la campagne. Modifiez-la dans l’éditeur.",
        ));
    }
    let rev = content_repo::find_revision_by_number(&mut *tx, space, content, &locale, revision)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    // with a review workflow, only a validated version enters a campaign
    crate::editorial::check_publish(&mut tx, space, &loc, rev.id).await?;
    repo::put_item(&mut *tx, space, id, content, &locale, revision).await?;
    if repo::items(&mut *tx, space, Some(id)).await?.len() > MAX_ITEMS {
        return Err(AppError::invalid(
            "/",
            "too_many_items",
            format!("at most {MAX_ITEMS} contents per campaign"),
        ));
    }
    let changes = json!({"content": content, "locale": locale, "revision": revision});
    record(&mut tx, actor, &c, "campaign.item_set", changes).await?;
    tx.commit().await?;
    if req.reset_draft
        && let Some(online) = loc.published_version.filter(|v| *v != loc.version)
    {
        contents::restore(
            app,
            actor,
            access,
            content,
            RestoreRequest {
                locale: Some(locale),
                revision: online,
                expected_version: Some(loc.version),
            },
        )
        .await?;
    }
    load(app, access, id).await
}

pub async fn remove_item(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    content: Uuid,
    locale: Option<&str>,
) -> AppResult<CampaignDto> {
    access.require(Scope::ContentWrite)?;
    let locale = resolve_locale(access, locale)?;
    let mut tx = app.db.begin().await?;
    let c = lock(&mut tx, access.id(), id, &["draft", "failed"]).await?;
    if !repo::remove_item(&mut *tx, access.id(), id, content, &locale).await? {
        return Err(AppError::not_found("campaign content"));
    }
    let changes = json!({"content": content, "locale": locale});
    record(&mut tx, actor, &c, "campaign.item_removed", changes).await?;
    tx.commit().await?;
    load(app, access, id).await
}

fn overlapping(other: &str, content: &str) -> AppError {
    AppError::conflict(format!(
        "« {content} » fait déjà partie de la campagne « {other} » sur la même période."
    ))
}

pub async fn confirm(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: ConfirmCampaignRequest,
) -> AppResult<CampaignDto> {
    publisher(actor, access)?;
    let space = access.id();
    let mut tx = app.db.begin().await?;
    let c = lock(&mut tx, space, id, &["draft", "failed"]).await?;
    let loc = content_repo::lock_locale(&mut *tx, space, req.content_id, &req.locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    if loc.published_version != req.online_revision
        || !repo::confirm(
            &mut *tx,
            space,
            id,
            req.content_id,
            &req.locale,
            req.revision,
            req.online_revision,
        )
        .await?
    {
        return Err(AppError::conflict(
            "La comparaison a changé. Rechargez la campagne.",
        ));
    }
    record(
        &mut tx,
        actor,
        &c,
        "campaign.overwrite_confirmed",
        json!(req),
    )
    .await?;
    tx.commit().await?;
    load(app, access, id).await
}

/// Checks everything that can be checked today, by rehearsing the start in a savepoint
/// that is rolled back, then leaves the campaign to the worker.
pub async fn schedule(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    immediate: bool,
) -> AppResult<CampaignDto> {
    let user = publisher(actor, access)?;
    let mut tx = app.db.begin().await?;
    let mut c = lock(&mut tx, access.id(), id, &["draft", "failed"]).await?;
    if immediate {
        c.starts_at = Some(now());
    } else if c.starts_at.is_none() {
        return Err(AppError::invalid(
            "/startsAt",
            "missing",
            "Choisissez une date de début.",
        ));
    }
    if c.ends_at.is_some_and(|e| e <= now()) {
        return Err(AppError::invalid(
            "/endsAt",
            "past",
            "La fin de la campagne est déjà passée.",
        ));
    }
    let items = repo::items(&mut *tx, access.id(), Some(id)).await?;
    if items.is_empty() {
        return Err(AppError::invalid(
            "/items",
            "empty",
            "Ajoutez au moins un contenu à la campagne.",
        ));
    }
    // Keep these locks across the rehearsal rollback. Single-page scheduling
    // and other campaigns must see this reservation before making their checks.
    for i in &items {
        content_repo::lock_locale(&mut *tx, access.id(), i.item_id, &i.locale)
            .await?
            .ok_or_else(|| AppError::not_found("content"))?;
    }
    if let Some((other, content)) = repo::overlap(&mut *tx, &c).await? {
        return Err(overlapping(&other, &content));
    }
    for i in &items {
        let planned = content_repo::schedule(&mut *tx, access.id(), i.item_id, &i.locale).await?;
        if planned.is_some() {
            return Err(AppError::conflict(format!(
                "« {} » a déjà une publication programmée. Annulez-la d’abord.",
                i.name
            )));
        }
    }
    let generation = if immediate {
        c.status = "live".into();
        start(app, &mut tx, actor, access, &c).await?
    } else {
        let mut rehearsal = tx.begin().await?;
        start(app, &mut rehearsal, actor, access, &c).await?;
        rehearsal.rollback().await?;
        c.status = "scheduled".into();
        None
    };
    c.failure = None;
    c.user_id = Some(user);
    repo::save(&mut *tx, &c).await?;
    let changes = json!({"items": items.len()});
    record(
        &mut tx,
        actor,
        &c,
        if immediate {
            "campaign.started"
        } else {
            "campaign.scheduled"
        },
        changes,
    )
    .await?;
    tx.commit().await?;
    if let Some(g) = generation {
        app.cache.set_generation(access.id(), g).await;
    }
    load(app, access, id).await
}

/// Cancels a planned campaign, or ends a running one now.
pub async fn stop(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
) -> AppResult<CampaignDto> {
    publisher(actor, access)?;
    let mut tx = app.db.begin().await?;
    let mut c = lock(&mut tx, access.id(), id, &["scheduled", "live"]).await?;
    let mut generation = None;
    if c.status == "live" {
        generation = end(app, &mut tx, actor, access, &c).await?;
        c.status = "ended".into();
        c.ends_at = c
            .starts_at
            .map(|s| now().max(s + time::Duration::seconds(1)));
    } else {
        c.status = "draft".into();
    }
    repo::save(&mut *tx, &c).await?;
    let changes = json!({"status": c.status});
    record(&mut tx, actor, &c, "campaign.stopped", changes).await?;
    tx.commit().await?;
    if let Some(g) = generation {
        app.cache.set_generation(access.id(), g).await;
    }
    load(app, access, id).await
}

async fn start(
    app: &App,
    tx: &mut Tx<'_>,
    actor: &Actor,
    access: &SpaceAccess,
    c: &CampaignRow,
) -> AppResult<Option<i64>> {
    let space = access.id();
    let mut generation = None;
    for i in repo::items(&mut **tx, space, Some(c.id)).await? {
        if i.workflow_state != "ready" && crate::editorial::enabled(tx, space).await? {
            return Err(AppError::conflict(format!(
                "{} : validation requise.",
                i.name
            )));
        }
        let loc = content_repo::lock_locale(&mut **tx, space, i.item_id, &i.locale)
            .await?
            .ok_or_else(|| AppError::not_found("content"))?;
        let before = loc.published_version;
        if conflict(&i, before) {
            return Err(AppError::conflict(format!(
                "{} : la publication a changé. Comparez et confirmez le remplacement.",
                i.name
            )));
        }
        repo::set_previous(&mut **tx, space, c.id, i.item_id, &i.locale, before).await?;
        let published = publish_locked(
            app,
            tx,
            actor,
            access,
            i.item_id,
            &i.locale,
            i.revision,
            Publication::Reviewed,
        )
        .await;
        generation = Some(published.map_err(|e| name_issue(e, &i.name))?);
    }
    Ok(generation)
}

/// Tells which content of the campaign is not ready.
fn name_issue(e: AppError, name: &str) -> AppError {
    match e {
        AppError::Validation(mut issues) => {
            for i in &mut issues {
                i.message = format!("{name} : {}", i.message);
            }
            AppError::Validation(issues)
        }
        AppError::Conflict { message, .. } => AppError::conflict(format!("{name} : {message}")),
        other => other,
    }
}

async fn end(
    app: &App,
    tx: &mut Tx<'_>,
    actor: &Actor,
    access: &SpaceAccess,
    c: &CampaignRow,
) -> AppResult<Option<i64>> {
    let space = access.id();
    let mut generation = None;
    for i in repo::items(&mut **tx, space, Some(c.id)).await? {
        let loc = content_repo::lock_locale(&mut **tx, space, i.item_id, &i.locale).await?;
        // someone published another version, or took the page offline: that choice stays
        let Some(loc) = loc.filter(|l| l.published_version == Some(i.revision)) else {
            repo::preserve(&mut **tx, space, &i).await?;
            continue;
        };
        generation = match i.previous_revision {
            Some(previous) if previous == i.revision => continue,
            Some(previous) => Some(
                publish_locked(
                    app,
                    tx,
                    actor,
                    access,
                    i.item_id,
                    &i.locale,
                    previous,
                    Publication::Restored,
                )
                .await?,
            ),
            None => {
                Some(unpublish_locked(tx, actor, access, i.item_id, &i.locale, &loc.path).await?)
            }
        };
    }
    Ok(generation)
}

/// Rights of the person who planned the campaign, checked again at the start.
async fn starter(app: &App, tx: &mut Tx<'_>, c: &CampaignRow) -> AppResult<(Actor, SpaceAccess)> {
    let user = match c.user_id {
        Some(id) => epiccms_persistence::identity::find_user(&mut **tx, id).await?,
        None => None,
    }
    .filter(|u| u.status == "active")
    .ok_or_else(|| AppError::forbidden("Le compte qui a programmé la campagne est inactif."))?;
    let actor = crate::auth::user_actor(&user);
    let access = app.access(&actor, &c.space_id.to_string()).await?;
    access.require(Scope::ContentPublish)?;
    Ok((actor, access))
}

async fn apply(
    app: &App,
    tx: &mut Tx<'_>,
    c: &CampaignRow,
    system: &Actor,
) -> AppResult<Option<i64>> {
    if c.status == "scheduled" {
        let (actor, access) = starter(app, tx, c).await?;
        return start(app, tx, &actor, &access, c).await;
    }
    // the end never depends on the account that planned it
    let access = SpaceAccess {
        custom_role: None,
        space: app.cached_space(&c.space_id.to_string()).await?,
        role: None,
        scopes: [Scope::ContentRead, Scope::ContentPublish]
            .into_iter()
            .collect(),
    };
    end(app, tx, system, &access, c).await
}

/// Worker: starts and ends campaigns whose time has come.
pub async fn run_due(app: &App, limit: i64) -> AppResult<()> {
    let system = Actor::system("campaigns");
    for _ in 0..limit {
        let mut tx = app.db.begin().await?;
        let Some(mut c) = repo::claim_due(&mut *tx).await? else {
            break;
        };
        let starting = c.status == "scheduled";
        let mut step = tx.begin().await?;
        match apply(app, &mut step, &c, &system).await {
            Ok(generation) => {
                step.commit().await?;
                let (status, action) = if starting {
                    ("live", "campaign.started")
                } else {
                    ("ended", "campaign.ended")
                };
                c.status = status.into();
                repo::save(&mut *tx, &c).await?;
                record(&mut tx, &system, &c, action, json!({})).await?;
                tx.commit().await?;
                if let Some(g) = generation {
                    app.cache.set_generation(c.space_id, g).await;
                }
            }
            Err(e) if starting && e.status() < 500 && e.status() != 429 => {
                step.rollback().await?;
                c.status = "failed".into();
                c.failure = Some(match &e {
                    AppError::Validation(issues) => issues
                        .iter()
                        .take(3)
                        .map(|i| i.message.clone())
                        .collect::<Vec<_>>()
                        .join(" · "),
                    other => other.to_string(),
                });
                repo::save(&mut *tx, &c).await?;
                let changes = json!({"reason": e.code()});
                record(&mut tx, &system, &c, "campaign.failed", changes).await?;
                tx.commit().await?;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
