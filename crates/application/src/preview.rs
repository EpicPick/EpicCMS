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
    access.require(Scope::PreviewRead)?;
    access.require(Scope::ContentRead)?;
    let locale = contents::resolve_locale(access, req.locale.as_deref())?;
    let loc = content_repo::find_locale(&app.db, access.id(), req.content_id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    let token = security::new_token(TOKEN_PREFIX);
    let id = Uuid::now_v7();
    let expires_at = OffsetDateTime::now_utc() + Duration::minutes(app.config.preview_ttl_minutes);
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
    if space.id != grant.space_id || item_id != grant.item_id {
        return Err(AppError::not_found("content"));
    }
    let locale = locale
        .map(str::to_string)
        .unwrap_or_else(|| grant.locale.clone());
    if locale != grant.locale {
        return Err(AppError::forbidden(
            "the preview session is bound to another locale",
        ));
    }
    epiccms_persistence::select_space(space.id);
    let row = repo::draft_by_id(&app.db, space.id, item_id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    let access = SpaceAccess {
        space,
        role: None,
        scopes: [Scope::ContentRead].into_iter().collect(),
    };
    let cands = delivery::candidates(&access, Some(&locale), delivery::Fallback::Chain)?;
    let draft_hash = row.content_hash.clone();
    let dto = delivery::build_content(app, &access, row, &cands, 1, true).await?;
    Ok(json!({ "data": dto, "draft": true, "contentHash": draft_hash }))
}
