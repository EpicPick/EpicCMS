//! A/B tests: settings changed live, anonymous totals and their reading. The variants are
//! ordinary content; starting, splitting and ending a test need the right to publish.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::outbox::{self, events};
use crate::{App, SpaceAccess, audit};
use epiccms_domain::Document;
use epiccms_domain::auth::{ActorKind, Scope};
use epiccms_domain::experiment::{Counts, Plan, Verdict, analyse, keys, resolve};
use epiccms_persistence::experiments::{self as repo, CountRow, ExperimentRow};
use epiccms_persistence::{contents as content_repo, spaces};
use epiccms_shared_contracts::*;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use time::OffsetDateTime;
use uuid::Uuid;

/// Highest order amount taken into account: one odd order must not decide a test.
const MAX_VALUE: f64 = 5_000.0;

/// Gives each test of the documents the variants visitors must receive.
pub(crate) async fn apply(app: &App, space: Uuid, docs: &mut [Document]) -> AppResult<()> {
    let ids: Vec<Uuid> = docs.iter().flat_map(|d| keys(&d.fields)).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let plans: HashMap<Uuid, Plan> = repo::list(&app.db, space, Some(&ids))
        .await?
        .into_iter()
        .map(|e| {
            let plan = match (e.status.as_str(), e.winner.as_deref()) {
                ("running", _) => Plan::Split {
                    share: e.share,
                    goal: e.goal,
                },
                ("ended", Some("b")) => Plan::Only('b'),
                _ => Plan::Only('a'),
            };
            (e.id, plan)
        })
        .collect();
    for d in docs {
        resolve(&mut d.fields, &|id| {
            plans.get(&id).cloned().unwrap_or(Plan::Only('a'))
        });
    }
    Ok(())
}

fn round(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn dto(
    e: ExperimentRow,
    counts: &[CountRow],
    content: Option<&(String, String, String)>,
) -> ExperimentDto {
    let mut strata: BTreeMap<i32, (Counts, Counts)> = BTreeMap::new();
    let mut days: BTreeMap<String, [i64; 4]> = BTreeMap::new();
    for c in counts.iter().filter(|c| c.experiment_id == e.id) {
        let s = strata.entry(c.phase).or_default();
        let (t, at) = if c.variant == "a" {
            (&mut s.0, 0)
        } else {
            (&mut s.1, 2)
        };
        t.views += c.views as f64;
        t.goals += c.goals as f64;
        t.value += c.value;
        t.value_sq += c.value_sq;
        let day = days.entry(c.day.to_string()).or_default();
        day[at] += c.views;
        day[at + 1] += c.goals;
    }
    let strata: Vec<(Counts, Counts)> = strata.into_values().collect();
    let until = e.ended_at.unwrap_or_else(OffsetDateTime::now_utc);
    let running_days = e.started_at.map(|s| (until - s).whole_days()).unwrap_or(0);
    let r = analyse(&strata, running_days, e.goal == "order");
    let total = |pick: fn(&(Counts, Counts)) -> &Counts, rate: f64| {
        let mut t = VariantResult {
            rate: round(rate),
            ..Default::default()
        };
        for c in strata.iter().map(pick) {
            t.views += c.views as i64;
            t.goals += c.goals as i64;
            t.value += c.value;
        }
        t.value = (t.value * 100.0).round() / 100.0;
        t
    };
    ExperimentDto {
        id: e.id,
        content_id: e.item_id,
        content_name: content.map(|c| c.0.clone()).unwrap_or_default(),
        path: content.map(|c| c.1.clone()).unwrap_or_default(),
        locale: content.map(|c| c.2.clone()).unwrap_or_default(),
        name: e.name,
        goal: e.goal,
        share: e.share,
        status: e.status,
        winner: e.winner,
        note: e.note,
        started_at: e.started_at,
        days: running_days,
        a: total(|s| &s.0, r.a),
        b: total(|s| &s.1, r.b),
        lift: r.lift.map(round),
        confidence: round(r.confidence),
        verdict: match r.verdict {
            Verdict::Collecting => "collecting",
            Verdict::A => "a",
            Verdict::B => "b",
            Verdict::Even => "even",
        }
        .into(),
        needed: r.needed,
        daily: days
            .into_iter()
            .map(|(day, [views_a, goals_a, views_b, goals_b])| DailyResult {
                day,
                views_a,
                goals_a,
                views_b,
                goals_b,
            })
            .collect(),
    }
}

pub async fn list(app: &App, access: &SpaceAccess) -> AppResult<Vec<ExperimentDto>> {
    access.require(Scope::ContentRead)?;
    let rows = repo::list(&app.db, access.id(), None).await?;
    let ids: Vec<Uuid> = rows.iter().map(|e| e.id).collect();
    let counts = repo::counts(&app.db, access.id(), &ids).await?;
    let items: Vec<Uuid> = rows.iter().map(|e| e.item_id).collect();
    let mut contents = HashMap::new();
    for item in content_repo::find_items(&app.db, access.id(), &items).await? {
        let locales = content_repo::list_locales(&app.db, access.id(), item.id).await?;
        let best = locales
            .iter()
            .find(|l| l.locale == access.space.default_locale)
            .or(locales.first());
        if let Some(l) = best {
            contents.insert(
                item.id,
                (item.name.clone(), l.path.clone(), l.locale.clone()),
            );
        }
    }
    Ok(rows
        .into_iter()
        .map(|e| {
            let content = contents.get(&e.item_id).cloned();
            dto(e, &counts, content.as_ref())
        })
        .collect())
}

pub async fn get(app: &App, access: &SpaceAccess, id: Uuid) -> AppResult<ExperimentDto> {
    list(app, access)
        .await?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| AppError::not_found("experiment"))
}

/// Creates or changes a test. Absent values are kept. Anything visitors would notice
/// needs a person with the right to publish, and applies at once.
pub async fn save(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: SaveExperimentRequest,
) -> AppResult<ExperimentDto> {
    access.require(Scope::ContentWrite)?;
    let space = access.id();
    let mut tx = app.db.begin().await?;
    repo::serialize(&mut *tx, id).await?;
    let before = repo::lock(&mut *tx, space, id).await?;
    let mut e = match (&before, req.content_id) {
        (Some(e), _) => e.clone(),
        (None, Some(content)) => {
            content_repo::find_item(&mut *tx, space, content)
                .await?
                .ok_or_else(|| AppError::not_found("content"))?;
            ExperimentRow {
                id,
                item_id: content,
                name: "Test A/B".into(),
                goal: "click".into(),
                share: 50,
                status: "draft".into(),
                winner: None,
                note: String::new(),
                phase: 1,
                started_at: None,
                ended_at: None,
            }
        }
        (None, None) => return Err(AppError::not_found("experiment")),
    };
    if e.status == "ended" {
        return Err(AppError::conflict(
            "Ce test est terminé. Créez-en un nouveau pour comparer à nouveau.",
        ));
    }
    if let Some(name) = req.name {
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > 120 {
            return Err(AppError::invalid(
                "/name",
                "invalid_name",
                "name must be 1-120 characters",
            ));
        }
        e.name = name;
    }
    if let Some(note) = req.note {
        e.note = note.trim().chars().take(1000).collect();
    }
    if let Some(goal) = req.goal {
        if !matches!(goal.as_str(), "click" | "form" | "cart" | "order") {
            return Err(AppError::invalid(
                "/goal",
                "invalid_goal",
                "goal must be click, form, cart or order",
            ));
        }
        if e.started_at.is_some() && goal != e.goal {
            return Err(AppError::conflict(
                "L’objectif ne peut plus changer : les résultats déjà comptés n’auraient plus de sens.",
            ));
        }
        e.goal = goal;
    }
    if let Some(share) = req.share {
        if !(1..=99).contains(&share) {
            return Err(AppError::invalid(
                "/share",
                "invalid_share",
                "Choisissez entre 1 et 99 % des visiteurs pour B.",
            ));
        }
        if share != e.share && e.started_at.is_some() {
            e.phase += 1;
        }
        e.share = share;
    }
    let now = OffsetDateTime::now_utc();
    match req.action.as_deref() {
        None => {}
        Some("start") if e.status != "running" => {
            if !repo::online(&mut *tx, space, e.item_id, id).await? {
                return Err(AppError::conflict(
                    "Publiez d’abord la page qui contient ce test.",
                ));
            }
            e.status = "running".into();
            e.started_at.get_or_insert(now);
        }
        Some("pause") if e.status == "running" => e.status = "paused".into(),
        Some("finish") if e.started_at.is_some() => {
            let winner = req
                .winner
                .filter(|w| matches!(w.as_str(), "a" | "b"))
                .ok_or_else(|| {
                    AppError::invalid("/winner", "invalid_winner", "winner must be a or b")
                })?;
            e.status = "ended".into();
            e.winner = Some(winner);
            e.ended_at = Some(now);
        }
        Some(_) => {
            return Err(AppError::conflict(
                "Cette action n’est pas possible dans l’état actuel du test.",
            ));
        }
    }
    let visible = |e: &ExperimentRow| {
        (
            e.status.clone(),
            e.winner.clone(),
            (e.status == "running").then_some(e.share),
        )
    };
    let changed = before
        .as_ref()
        .map(visible)
        .unwrap_or_else(|| ("draft".into(), None, None))
        != visible(&e);
    if changed {
        access.require(Scope::ContentPublish)?;
        if actor.kind != ActorKind::User {
            return Err(AppError::forbidden(
                "changing what visitors see requires a person",
            ));
        }
    }
    repo::save(&mut *tx, space, &e).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(space),
        "experiment.saved",
        Some(("experiment", id)),
        json!({"content": e.item_id, "status": e.status, "share": e.share, "goal": e.goal, "winner": e.winner}),
    )
    .await?;
    let mut generation = None;
    if changed {
        let g = spaces::bump_generation(&mut *tx, space).await?;
        // caches of the sites are keyed by page: tell them about each one
        for (locale, path, revision) in repo::published(&mut *tx, space, e.item_id).await? {
            outbox::emit(
                &mut *tx,
                space,
                events::CONTENT_PUBLISHED,
                json!({"contentId": e.item_id, "locale": locale, "revision": revision, "path": path,
                    "generation": g, "cause": {"experiment": id}}),
            )
            .await?;
        }
        crate::saved::notify_pages(&mut tx, space, e.item_id, g).await?;
        generation = Some(g);
    }
    tx.commit().await?;
    if let Some(g) = generation {
        app.cache.set_generation(space, g).await;
    }
    get(app, access, id).await
}

pub async fn delete(app: &App, actor: &Actor, access: &SpaceAccess, id: Uuid) -> AppResult<()> {
    access.require(Scope::ContentPublish)?;
    let mut tx = app.db.begin().await?;
    if !repo::delete(&mut *tx, access.id(), id).await? {
        return Err(AppError::conflict(
            "Mettez le test en pause avant de supprimer ses résultats.",
        ));
    }
    // a finished test left in a page shows A again without its settings
    let g = spaces::bump_generation(&mut *tx, access.id()).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "experiment.deleted",
        Some(("experiment", id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    app.cache.set_generation(access.id(), g).await;
    Ok(())
}

/// Anonymous count sent by a page: a visitor saw a variant, or reached the goal.
pub async fn count(app: &App, space_ref: &str, id: Uuid, event: ExperimentEvent) -> AppResult<()> {
    let space = app.cached_space(space_ref).await?;
    epiccms_persistence::select_space(space.id);
    if !matches!(event.variant.as_str(), "a" | "b") {
        return Err(AppError::bad("invalid variant"));
    }
    let goal = match event.event.as_str() {
        "view" => None,
        g @ ("click" | "form" | "cart" | "order") => Some(g),
        _ => return Err(AppError::bad("invalid event")),
    };
    let value = event
        .value
        .filter(|v| goal == Some("order") && v.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, MAX_VALUE);
    let counted = repo::count(&app.db, space.id, id, &event.variant, goal, value).await?;
    metrics::counter!("epiccms_experiment_events_total", "counted" => counted.to_string())
        .increment(1);
    Ok(())
}
