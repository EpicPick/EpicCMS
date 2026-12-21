//! Preview sessions and the Preview API (drafts, short-lived dedicated tokens).
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::{App, SpaceAccess, audit, contents, delivery, security};
use epiccms_domain::auth::Scope;
use epiccms_persistence::{contents as content_repo, delivery as repo, workflow};
use epiccms_shared_contracts::*;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

pub const TOKEN_PREFIX: &str = "ecms_prv_";

pub async fn create_session(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreatePreviewSessionRequest,
) -> AppResult<PreviewSessionDto> {
    session(app, actor, access, req, None).await
}

pub(crate) async fn session(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreatePreviewSessionRequest,
    review: Option<(Uuid, OffsetDateTime)>,
) -> AppResult<PreviewSessionDto> {
    access.require(Scope::PreviewRead)?;
    access.require(Scope::ContentRead)?;
    let locale = contents::resolve_locale(access, req.locale.as_deref())?;
    let loc = content_repo::find_locale(&app.db, access.id(), req.content_id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    if let Some(c) = req.campaign_id
        && !epiccms_persistence::campaigns::documents(&app.db, access.id(), c)
            .await?
            .iter()
            .any(|(item, l, ..)| *item == req.content_id && *l == locale)
    {
        return Err(AppError::not_found("campaign content"));
    }
    let token = security::new_token(TOKEN_PREFIX);
    let id = Uuid::now_v7();
    let expires_at = OffsetDateTime::now_utc() + Duration::minutes(app.config.preview_ttl_minutes);
    let expires_at = review.map_or(expires_at, |(_, end)| end.min(expires_at));
    workflow::insert_preview_session(
        &app.db,
        id,
        access.id(),
        req.content_id,
        &locale,
        &security::token_hash(&token),
        actor.kind.as_str(),
        actor.id,
        expires_at,
        req.campaign_id,
        review.map(|(id, _)| id),
    )
    .await?;
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "preview.session_created",
        Some(("content", req.content_id)),
        json!({"session": id, "locale": locale}),
    )
    .await?;
    let preview_url = access.space.preview_url.as_ref().map(|base| {
        let sep = if base.contains('?') { '&' } else { '?' };
        format!(
            "{base}{sep}epic_preview={id}&path={}&locale={locale}",
            urlencode(&loc.path)
        )
    });
    Ok(PreviewSessionDto {
        session_id: id,
        token,
        expires_at,
        space_id: access.id(),
        space: access.space.slug.clone(),
        content_id: req.content_id,
        locale,
        path: loc.path,
        preview_url,
        allowed_origins: access.space.preview_origins.clone(),
    })
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Validated preview grant.
#[derive(Debug, Clone)]
pub struct PreviewGrant {
    pub session_id: Uuid,
    pub space_id: Uuid,
    pub item_id: Uuid,
    pub locale: String,
    pub campaign_id: Option<Uuid>,
}

pub async fn authenticate(app: &App, raw: &str) -> AppResult<PreviewGrant> {
    let reject = || AppError::Unauthorized("invalid or expired preview token".into());
    if !raw.starts_with(TOKEN_PREFIX) {
        return Err(reject());
    }
    let s = workflow::find_preview_session(&app.db, &security::token_hash(raw))
        .await?
        .ok_or_else(reject)?;
    Ok(PreviewGrant {
        session_id: s.id,
        space_id: s.space_id,
        item_id: s.item_id,
        locale: s.locale,
        campaign_id: s.campaign_id,
    })
}

/// Draft of the content bound to the session. Referenced contents stay published-only;
/// asset URLs are signed and expire.
pub async fn draft(
    app: &App,
    grant: &PreviewGrant,
    space_ref: &str,
    item_id: Uuid,
    locale: Option<&str>,
) -> AppResult<serde_json::Value> {
    let space = app.cached_space(space_ref).await?;
    if space.id != grant.space_id || (grant.campaign_id.is_none() && item_id != grant.item_id) {
        return Err(AppError::not_found("content"));
    }
    let locale = locale
        .map(str::to_string)
        .unwrap_or_else(|| grant.locale.clone());
    if locale != grant.locale && grant.campaign_id.is_none() {
        return Err(AppError::forbidden(
            "the preview session is bound to another locale",
        ));
    }
    epiccms_persistence::select_space(space.id);
    let row = match grant.campaign_id {
        Some(c) => repo::site_rows(&app.db, space.id, c, Some(&[item_id]), None, Some(&locale))
            .await?
            .pop(),
        None => repo::draft_by_id(&app.db, space.id, item_id, &locale).await?,
    }
    .ok_or_else(|| AppError::not_found("content"))?;
    let access = SpaceAccess {
        space,
        role: None,
        scopes: [Scope::ContentRead].into_iter().collect(),
    };
    let cands = delivery::candidates(&access, Some(&locale), delivery::Fallback::Chain)?;
    let sources = sources(app, grant, &cands).await?;
    let draft_hash = row.content_hash.clone();
    let dto = delivery::build_preview(app, &access, row, &cands, &sources).await?;
    Ok(
        json!({ "data": dto, "draft": true, "contentHash": draft_hash, "campaign":grant.campaign_id.is_some() }),
    )
}

async fn sources(
    app: &App,
    grant: &PreviewGrant,
    cands: &[String],
) -> AppResult<delivery::PreviewSources> {
    let mut sources = delivery::PreviewSources {
        campaign: grant.campaign_id,
        ..Default::default()
    };
    if let Some(c) = grant.campaign_id {
        let docs = epiccms_persistence::campaigns::documents(&app.db, grant.space_id, c).await?;
        for l in cands {
            for (item, _, _, content) in docs.iter().filter(|d| d.1 == *l) {
                sources
                    .blocks
                    .entry(*item)
                    .or_insert_with(|| content.clone());
            }
        }
    }
    Ok(sources)
}

pub enum SiteRequest {
    Map,
    Path(String),
    List(delivery::ListQuery),
}

pub async fn site(
    app: &App,
    grant: &PreviewGrant,
    space_ref: &str,
    locale: Option<&str>,
    request: SiteRequest,
) -> AppResult<serde_json::Value> {
    use epiccms_domain::text::normalize_path;
    use epiccms_persistence::cursor::{Cursor, page_size};
    let space = app.cached_space(space_ref).await?;
    let id = space.id;
    let c = grant
        .campaign_id
        .filter(|_| id == grant.space_id)
        .ok_or_else(|| AppError::not_found("campaign"))?;
    epiccms_persistence::select_space(id);
    let access = SpaceAccess {
        space,
        role: None,
        scopes: [Scope::ContentRead].into_iter().collect(),
    };
    let locale = locale.unwrap_or(&grant.locale);
    let cands = delivery::candidates(&access, Some(locale), delivery::Fallback::Chain)?;
    let path = |p: &str| normalize_path(p).ok_or_else(|| AppError::bad("invalid path"));
    match request {
        SiteRequest::Map => Ok(delivery::map_entries(repo::site_map(&app.db, id, c).await?)),
        SiteRequest::Path(p) => {
            let row = repo::site_rows(&app.db, id, c, None, Some(&path(&p)?), Some(locale))
                .await?
                .pop()
                .ok_or_else(|| AppError::not_found("content"))?;
            let data = delivery::build_preview(
                app,
                &access,
                row,
                &cands,
                &sources(app, grant, &cands).await?,
            )
            .await?;
            Ok(json!({"data":data}))
        }
        SiteRequest::List(q) => {
            let limit = page_size(q.limit, 20, 100);
            let prefix = q
                .path_prefix
                .as_deref()
                .map(path)
                .transpose()?
                .map(|p| format!("{}/", p.trim_end_matches('/')));
            let cursor = q
                .cursor
                .as_deref()
                .map(|s| Cursor::decode(s).ok_or_else(|| AppError::bad("invalid cursor")))
                .transpose()?;
            let mut rows = repo::site_list(
                &app.db,
                id,
                c,
                repo::SiteList {
                    locale,
                    kind: q.content_type.as_deref(),
                    prefix: prefix.as_deref(),
                    cursor,
                    limit: limit + 1,
                },
            )
            .await?;
            let next = if rows.len() > limit as usize {
                rows.pop();
                rows.last().map(|r| {
                    Cursor {
                        ts: r.updated_at,
                        id: r.item_id,
                    }
                    .encode()
                })
            } else {
                None
            };
            let sources = sources(app, grant, &cands).await?;
            let mut data = Vec::new();
            for row in rows {
                data.push(delivery::build_preview(app, &access, row, &cands, &sources).await?);
            }
            Ok(json!({"data":data,"nextCursor":next}))
        }
    }
}
