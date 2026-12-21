//! Client reviews: a secret link shows one draft on the real site, lets its reader comment
//! on blocks and answer "approved" or "changes". It never publishes, and never changes the
//! content: the team stays in control.
use crate::actor::Actor;
use crate::contents::resolve_locale;
use crate::error::{AppError, AppResult};
use crate::outbox::{self, events};
use crate::{App, SpaceAccess, audit, preview, security};
use epiccms_domain::auth::Scope;
use epiccms_persistence::campaigns as lots;
use epiccms_persistence::contents as content_repo;
use epiccms_persistence::reviews::{self as repo, CommentRow, LinkRow};
use epiccms_shared_contracts::*;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

pub const TOKEN_PREFIX: &str = "ecms_lnk_";
const MAX_LINKS: usize = 20;
const MAX_COMMENTS: usize = 300;

fn comment_dto(c: CommentRow) -> ReviewCommentDto {
    ReviewCommentDto {
        id: c.id,
        block_id: c.block_id,
        author: c.author,
        message: c.message,
        revision: c.revision,
        created_at: c.created_at,
        resolved: c.resolved_at.is_some(),
    }
}

fn link_dto(l: LinkRow, comments: Vec<ReviewCommentDto>, url: Option<String>) -> ReviewLinkDto {
    ReviewLinkDto {
        id: l.id,
        label: l.label,
        expired: l.expires_at <= OffsetDateTime::now_utc(),
        expires_at: l.expires_at,
        decision: l.decision.zip(l.decided_by).zip(l.decided_revision).map(
            |((decision, by), revision)| ReviewDecision {
                decision,
                by,
                revision,
            },
        ),
        comments,
        url,
    }
}

pub async fn list(
    app: &App,
    access: &SpaceAccess,
    content: Uuid,
    locale: Option<&str>,
) -> AppResult<Vec<ReviewLinkDto>> {
    access.require(Scope::ContentRead)?;
    let locale = resolve_locale(access, locale)?;
    let links = repo::list(&app.db, access.id(), content, &locale).await?;
    let ids: Vec<Uuid> = links.iter().map(|l| l.id).collect();
    let mut comments = repo::comments(&app.db, access.id(), &ids).await?;
    Ok(links
        .into_iter()
        .map(|l| {
            let (own, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut comments)
                .into_iter()
                .partition(|c| c.link_id == l.id);
            comments = rest;
            link_dto(l, own.into_iter().map(comment_dto).collect(), None)
        })
        .collect())
}

/// The address is only returned here: the token is stored hashed.
pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content: Uuid,
    req: CreateReviewLinkRequest,
) -> AppResult<ReviewLinkDto> {
    access.require(Scope::ContentWrite)?;
    access.require(Scope::PreviewRead)?;
    if access.space.preview_url.is_none() {
        return Err(AppError::conflict(
            "Configurez d’abord l’URL d’aperçu du site dans Paramètres → Aperçu.",
        ));
    }
    let locale = resolve_locale(access, req.locale.as_deref())?;
    let label = req.label.trim().to_string();
    if label.is_empty() || label.chars().count() > 120 {
        return Err(AppError::invalid(
            "/label",
            "invalid_label",
            "label must be 1-120 characters",
        ));
    }
    if !(1..=90).contains(&req.days) {
        return Err(AppError::invalid(
            "/days",
            "invalid_days",
            "1 to 90 days expected",
        ));
    }
    content_repo::find_locale(&app.db, access.id(), content, &locale)
        .await?
        .filter(|l| !l.archived)
        .ok_or_else(|| AppError::not_found("content"))?;
    if repo::list(&app.db, access.id(), content, &locale)
        .await?
        .len()
        >= MAX_LINKS
    {
        return Err(AppError::conflict(
            "Trop de liens pour cette page : supprimez-en avant d’en créer un autre.",
        ));
    }
    let token = security::new_token(TOKEN_PREFIX);
    let now = OffsetDateTime::now_utc();
    let link = LinkRow {
        group_id: None,
        campaign_id: None,
        id: Uuid::now_v7(),
        space_id: access.id(),
        item_id: content,
        locale,
        label,
        created_at: now,
        expires_at: now + Duration::days(i64::from(req.days)),
        decision: None,
        decided_by: None,
        decided_revision: None,
        decided_at: None,
    };
    let mut tx = app.db.begin().await?;
    repo::insert(
        &mut *tx,
        &link,
        &security::token_hash(&token),
        actor.user_id,
    )
    .await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "review.link_created",
        Some(("content", content)),
        json!({"link": link.id, "locale": link.locale, "days": req.days}),
    )
    .await?;
    tx.commit().await?;
    // the fragment never reaches a server log
    let url = app.url(&format!("/relecture#{token}"));
    Ok(link_dto(link, vec![], Some(url)))
}

pub async fn revoke(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content: Uuid,
    id: Uuid,
) -> AppResult<()> {
    access.require(Scope::ContentWrite)?;
    let mut tx = app.db.begin().await?;
    if !repo::delete(&mut *tx, access.id(), content, id).await? {
        return Err(AppError::not_found("review link"));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "review.link_revoked",
        Some(("content", content)),
        json!({"link": id}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn resolve(
    app: &App,
    access: &SpaceAccess,
    content: Uuid,
    comment: Uuid,
    resolved: bool,
) -> AppResult<()> {
    access.require(Scope::ContentWrite)?;
    if repo::resolve(&app.db, access.id(), content, comment, resolved).await? {
        Ok(())
    } else {
        Err(AppError::not_found("comment"))
    }
}

pub async fn create_group(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: CreateReviewLinkRequest,
) -> AppResult<ReviewLinkDto> {
    access.require(Scope::ContentWrite)?;
    access.require(Scope::PreviewRead)?;
    let label = req.label.trim();
    if label.is_empty() || label.chars().count() > 120 || !(1..=90).contains(&req.days) {
        return Err(AppError::bad(
            "Nom de 1 à 120 caractères et durée de 1 à 90 jours requis.",
        ));
    }
    if access.space.preview_url.is_none() {
        return Err(AppError::conflict("Configurez l’URL d’aperçu du site."));
    }
    let space = access.id();
    let mut tx = app.db.begin().await?;
    crate::campaigns::lock(&mut tx, space, id, &["draft", "failed", "scheduled"]).await?;
    let items = lots::items(&mut *tx, space, Some(id)).await?;
    if items.is_empty() {
        return Err(AppError::conflict("Ajoutez au moins une page."));
    }
    if repo::group(&mut *tx, space, id, None)
        .await?
        .iter()
        .filter(|l| Some(l.id) == l.group_id)
        .count()
        >= MAX_LINKS
    {
        return Err(AppError::conflict(
            "Supprimez un ancien lien avant de continuer.",
        ));
    }
    let group = Uuid::now_v7();
    let now = OffsetDateTime::now_utc();
    let mut root = None;
    for (n, item) in items.into_iter().enumerate() {
        let token = security::new_token(TOKEN_PREFIX);
        let link = LinkRow {
            id: if n == 0 { group } else { Uuid::now_v7() },
            space_id: space,
            item_id: item.item_id,
            locale: item.locale,
            label: label.into(),
            created_at: now,
            expires_at: now + Duration::days(i64::from(req.days)),
            decision: None,
            decided_by: None,
            decided_revision: None,
            decided_at: None,
            campaign_id: Some(id),
            group_id: Some(group),
        };
        repo::insert(
            &mut *tx,
            &link,
            &security::token_hash(&token),
            actor.user_id,
        )
        .await?;
        if n == 0 {
            root = Some(link_dto(
                link,
                vec![],
                Some(app.url(&format!("/relecture#{token}"))),
            ));
        }
    }
    audit::record(
        &mut *tx,
        actor,
        Some(space),
        "review.group_created",
        Some(("campaign", id)),
        json!({"group":group,"days":req.days}),
    )
    .await?;
    tx.commit().await?;
    root.ok_or_else(|| AppError::not_found("campaign"))
}

pub async fn revoke_group(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    group: Uuid,
) -> AppResult<()> {
    access.require(Scope::ContentWrite)?;
    let mut tx = app.db.begin().await?;
    if !repo::revoke_group(&mut *tx, access.id(), id, group).await? {
        return Err(AppError::not_found("review"));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "review.group_revoked",
        Some(("campaign", id)),
        json!({"group":group}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

fn page(link: &LinkRow, items: &[lots::ItemRow]) -> Option<ReviewPage> {
    items
        .iter()
        .find(|i| i.item_id == link.item_id && i.locale == link.locale)
        .map(|i| ReviewPage {
            id: link.id,
            path: i.path.clone(),
            locale: i.locale.clone(),
        })
}

pub async fn groups(app: &App, access: &SpaceAccess, id: Uuid) -> AppResult<Vec<CampaignReview>> {
    access.require(Scope::ContentRead)?;
    let links = repo::group(&app.db, access.id(), id, None).await?;
    let items = lots::items(&app.db, access.id(), Some(id)).await?;
    let ids = links.iter().map(|l| l.id).collect::<Vec<_>>();
    let mut comments = std::collections::HashMap::<Uuid, Vec<ReviewCommentDto>>::new();
    for c in repo::comments(&app.db, access.id(), &ids).await? {
        comments.entry(c.link_id).or_default().push(comment_dto(c));
    }
    Ok(links
        .into_iter()
        .filter_map(|l| {
            let group = l.group_id?;
            let page = page(&l, &items).unwrap_or_else(|| ReviewPage {
                id: l.id,
                path: "Page retirée".into(),
                locale: l.locale.clone(),
            });
            let own = comments.remove(&l.id).unwrap_or_default();
            Some(CampaignReview {
                group,
                page,
                review: link_dto(l, own, None),
            })
        })
        .collect())
}

// ---------------------------------------------------------------- the client's side

async fn authenticate(
    app: &App,
    token: &str,
    selected: Option<Uuid>,
) -> AppResult<(LinkRow, SpaceAccess, Vec<ReviewPage>)> {
    let reject = || AppError::NotFound("Ce lien de relecture n’existe plus ou a expiré.".into());
    if !token.starts_with(TOKEN_PREFIX) {
        return Err(reject());
    }
    let link = repo::by_token(&app.db, &security::token_hash(token))
        .await?
        .ok_or_else(reject)?;
    let space = app
        .cached_space(&link.space_id.to_string())
        .await
        .map_err(|_| reject())?;
    epiccms_persistence::select_space(space.id);
    let access = SpaceAccess {
        custom_role: None,
        space,
        role: None,
        scopes: [Scope::ContentRead, Scope::PreviewRead]
            .into_iter()
            .collect(),
    };
    if let Some(c) = link.campaign_id {
        if link.group_id != Some(link.id) {
            return Err(reject());
        }
        let items = lots::items(&app.db, link.space_id, Some(c)).await?;
        let links = repo::group(&app.db, link.space_id, c, Some(link.id)).await?;
        let pages: Vec<_> = links.iter().filter_map(|l| page(l, &items)).collect();
        let target = selected
            .or_else(|| pages.first().map(|p| p.id))
            .ok_or_else(reject)?;
        let chosen = links
            .into_iter()
            .find(|l| l.id == target && page(l, &items).is_some())
            .ok_or_else(reject)?;
        return Ok((chosen, access, pages));
    }
    if selected.is_some_and(|id| id != link.id) {
        return Err(reject());
    }
    Ok((link, access, vec![]))
}

async fn current(app: &App, link: &LinkRow) -> AppResult<content_repo::LocaleRow> {
    let mut loc = content_repo::find_locale(&app.db, link.space_id, link.item_id, &link.locale)
        .await?
        .filter(|l| !l.archived)
        .ok_or_else(|| AppError::not_found("content"))?;
    if let Some(c) = link.campaign_id {
        loc.version = lots::head(&app.db, link.space_id, c, link.item_id, &link.locale)
            .await?
            .ok_or_else(|| AppError::not_found("campaign item"))?
            .1;
    }
    Ok(loc)
}

/// Opens the review: a short preview session of this draft only, and what was said.
pub async fn open(app: &App, token: &str, selected: Option<Uuid>) -> AppResult<ClientReviewDto> {
    let (link, access, pages) = authenticate(app, token, selected).await?;
    let loc = current(app, &link).await?;
    let session = preview::session(
        app,
        &Actor::system("client-review"),
        &access,
        CreatePreviewSessionRequest {
            content_id: link.item_id,
            locale: Some(link.locale.clone()),
            campaign_id: link.campaign_id,
        },
        Some((link.id, link.expires_at)),
    )
    .await?;
    let comments = repo::comments(&app.db, link.space_id, &[link.id]).await?;
    let dto = link_dto(link, comments.into_iter().map(comment_dto).collect(), None);
    Ok(ClientReviewDto {
        pages,
        space_name: access.space.name.clone(),
        path: loc.path,
        revision: loc.version,
        review: dto,
        session,
    })
}

fn person(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::invalid(
            "/author",
            "invalid_author",
            "Indiquez votre nom.",
        ));
    }
    Ok(name.to_string())
}

pub async fn comment(
    app: &App,
    token: &str,
    req: ClientCommentRequest,
    selected: Option<Uuid>,
) -> AppResult<ReviewCommentDto> {
    let (link, _, _) = authenticate(app, token, selected).await?;
    let author = person(&req.author)?;
    let message = req.message.trim().to_string();
    if message.is_empty() || message.chars().count() > 2000 {
        return Err(AppError::invalid(
            "/message",
            "invalid_message",
            "Écrivez un message de 2 000 caractères au plus.",
        ));
    }
    let known = repo::comments(&app.db, link.space_id, &[link.id]).await?;
    if known.len() >= MAX_COMMENTS {
        return Err(AppError::QuotaExceeded(
            "Ce lien a reçu trop de commentaires.".into(),
        ));
    }
    let c = CommentRow {
        id: Uuid::now_v7(),
        link_id: link.id,
        block_id: req.block_id,
        author,
        message,
        revision: current(app, &link).await?.version,
        created_at: OffsetDateTime::now_utc(),
        resolved_at: None,
    };
    let mut tx = app.db.begin().await?;
    repo::add_comment(&mut *tx, link.space_id, &c).await?;
    notify(&mut tx, &link, "comment").await?;
    tx.commit().await?;
    Ok(comment_dto(c))
}

pub async fn decide(
    app: &App,
    token: &str,
    req: ClientDecisionRequest,
    selected: Option<Uuid>,
) -> AppResult<ReviewDecision> {
    let (link, access, _) = authenticate(app, token, selected).await?;
    let by = person(&req.author)?;
    if !matches!(req.decision.as_str(), "approved" | "changes") {
        return Err(AppError::bad("decision must be `approved` or `changes`"));
    }
    // the answer is about the version that was read
    let version = current(app, &link).await?.version;
    if version != req.revision {
        return Err(AppError::Conflict {
            message: "La page a changé depuis votre lecture. Rechargez-la avant de répondre."
                .into(),
            current_version: Some(version),
        });
    }
    let mut tx = app.db.begin().await?;
    repo::decide(
        &mut *tx,
        link.space_id,
        link.id,
        &req.decision,
        &by,
        version,
    )
    .await?;
    audit::record(
        &mut *tx,
        &Actor::system("client-review"),
        Some(access.id()),
        "review.decided",
        Some(("content", link.item_id)),
        json!({"link": link.id, "decision": req.decision, "revision": version}),
    )
    .await?;
    notify(&mut tx, &link, &req.decision).await?;
    tx.commit().await?;
    Ok(ReviewDecision {
        decision: req.decision,
        by,
        revision: version,
    })
}

async fn notify(tx: &mut sqlx::PgConnection, link: &LinkRow, what: &str) -> AppResult<()> {
    outbox::emit(
        tx,
        link.space_id,
        events::REVIEW_UPDATED,
        json!({"contentId": link.item_id, "locale": link.locale, "reviewId": link.id, "what": what}),
    )
    .await?;
    Ok(())
}
