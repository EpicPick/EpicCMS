//! Spaces, memberships, API tokens, redirects and dashboard.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::{App, SpaceAccess, audit, mappers, security};
use epiccms_domain::auth::{AgentPublishPolicy, Role, Scope, TokenKind};
use epiccms_domain::text::{normalize_email, normalize_locale, normalize_path, slugify};
use epiccms_persistence::spaces::{self as repo, NewSpace, SpaceRow, SpaceUpdate};
use epiccms_persistence::{contents, identity, outbox, workflow};
use epiccms_shared_contracts::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::RwLock;
use std::time::Instant;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// Small in-process cache of space rows by slug/id for the read-heavy Delivery API.
#[derive(Default)]
pub struct SpaceCache {
    entries: RwLock<HashMap<String, (Instant, SpaceRow)>>,
}

const SPACE_CACHE_TTL_SECS: u64 = 5;

impl SpaceCache {
    pub fn get(&self, key: &str) -> Option<SpaceRow> {
        let map = self.entries.read().ok()?;
        let (at, row) = map.get(key)?;
        (at.elapsed().as_secs() < SPACE_CACHE_TTL_SECS).then(|| row.clone())
    }
    pub fn put(&self, key: &str, row: &SpaceRow) {
        if let Ok(mut map) = self.entries.write() {
            if map.len() > 10_000 {
                map.clear();
            }
            map.insert(key.to_string(), (Instant::now(), row.clone()));
        }
    }
    pub fn invalidate(&self) {
        if let Ok(mut map) = self.entries.write() {
            map.clear();
        }
    }
}

impl App {
    /// Cached space resolution (Delivery/Preview only; management reads the database).
    pub async fn cached_space(&self, space_ref: &str) -> AppResult<SpaceRow> {
        if let Some(s) = self.spaces_cache.get(space_ref) {
            return Ok(s);
        }
        let s = self
            .resolve_space(space_ref)
            .await?
            .ok_or_else(|| AppError::not_found("space"))?;
        self.spaces_cache.put(space_ref, &s);
        Ok(s)
    }
}

pub async fn list(app: &App, actor: &Actor) -> AppResult<Vec<SpaceDto>> {
    let rows = if let Some(grant) = &actor.token {
        repo::find_space(&app.db, grant.space_id)
            .await?
            .into_iter()
            .collect()
    } else if actor.is_instance_admin {
        repo::list_all_spaces(&app.db).await?
    } else if let Some(uid) = actor.user_id {
        repo::list_spaces_for_user(&app.db, uid).await?
    } else {
        vec![]
    };
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let access = app.access_to(actor, row).await?;
        if access.can(Scope::SpacesRead) {
            out.push(to_dto(&access));
        }
    }
    Ok(out)
}

pub fn to_dto(access: &SpaceAccess) -> SpaceDto {
    mappers::space(
        &access.space,
        access
            .custom_role
            .clone()
            .or_else(|| access.role.map(|r| r.as_str().to_string())),
        access.scope_strings(),
    )
}

pub async fn get(app: &App, actor: &Actor, space_ref: &str) -> AppResult<SpaceDto> {
    let access = app.access(actor, space_ref).await?;
    access.require(Scope::SpacesRead)?;
    Ok(to_dto(&access))
}

fn normalize_locales(list: &[String]) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for (i, l) in list.iter().enumerate() {
        let n = normalize_locale(l).ok_or_else(|| {
            AppError::invalid(
                &format!("/locales/{i}"),
                "invalid_locale",
                format!("`{l}` is not a valid BCP 47 locale"),
            )
        })?;
        if !out.contains(&n) {
            out.push(n);
        }
    }
    if out.is_empty() || out.len() > 50 {
        return Err(AppError::invalid(
            "/locales",
            "invalid_locales",
            "between 1 and 50 locales are required",
        ));
    }
    Ok(out)
}

/// Origin (scheme://host[:port]) of an http(s) URL.
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?;
    if host.is_empty() || host.contains('@') || host.contains(' ') {
        return None;
    }
    Some(format!("{scheme}://{}", host.to_ascii_lowercase()))
}

pub async fn create(app: &App, actor: &Actor, req: CreateSpaceRequest) -> AppResult<SpaceDto> {
    if !actor.is_instance_admin || actor.token.is_some() {
        return Err(AppError::forbidden(
            "only instance administrators can create spaces",
        ));
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-120 characters",
        ));
    }
    let slug = slugify(req.slug.as_deref().unwrap_or(name));
    if slug.is_empty() || slug.len() > 64 {
        return Err(AppError::invalid(
            "/slug",
            "invalid_slug",
            "slug must contain letters or digits (max 64)",
        ));
    }
    let locales = normalize_locales(&req.locales)?;
    let default_locale = match &req.default_locale {
        Some(d) => normalize_locale(d).ok_or_else(|| {
            AppError::invalid("/defaultLocale", "invalid_locale", "invalid default locale")
        })?,
        None => locales[0].clone(),
    };
    if !locales.contains(&default_locale) {
        return Err(AppError::invalid(
            "/defaultLocale",
            "invalid_locale",
            "default locale must be one of the locales",
        ));
    }
    let preview_origins: Vec<String> = match &req.preview_url {
        Some(u) => vec![origin_of(u).ok_or_else(|| {
            AppError::invalid("/previewUrl", "invalid_url", "preview URL must be http(s)")
        })?],
        None => vec![],
    };
    let org_slug = slugify(&req.organization);
    if org_slug.is_empty() {
        return Err(AppError::invalid(
            "/organization",
            "invalid_slug",
            "organization is required",
        ));
    }
    let id = Uuid::now_v7();
    epiccms_persistence::select_space(id);
    let mut tx = app.db.begin().await?;
    let org = match repo::find_org_by_slug(&mut *tx, &org_slug).await? {
        Some(o) => o,
        None => repo::insert_org(&mut *tx, Uuid::now_v7(), &req.organization, &org_slug).await?,
    };
    let row = repo::insert_space(
        &mut *tx,
        NewSpace {
            id,
            organization_id: org.id,
            slug: &slug,
            name,
            locales: &locales,
            default_locale: &default_locale,
            preview_url: req.preview_url.as_deref(),
            preview_origins: &preview_origins,
        },
    )
    .await
    .map_err(|e| {
        if epiccms_persistence::is_unique_violation(&e) {
            AppError::conflict(format!("space slug `{slug}` is already used"))
        } else {
            e.into()
        }
    })?;
    if let Some(uid) = actor.user_id {
        repo::upsert_membership(&mut *tx, row.id, uid, "owner").await?;
    }
    audit::record(
        &mut *tx,
        actor,
        Some(row.id),
        "space.created",
        Some(("space", row.id)),
        json!({"slug": slug}),
    )
    .await?;
    tx.commit().await?;
    let access = app.access_to(actor, row).await?;
    Ok(to_dto(&access))
}

pub async fn update(
    app: &App,
    actor: &Actor,
    space_ref: &str,
    req: UpdateSpaceRequest,
) -> AppResult<SpaceDto> {
    let access = app.access(actor, space_ref).await?;
    access.require(Scope::SettingsWrite)?;
    let s = &access.space;
    let locales = match &req.locales {
        Some(l) => normalize_locales(l)?,
        None => s.locales.clone(),
    };
    let default_locale = match &req.default_locale {
        Some(d) => normalize_locale(d).ok_or_else(|| {
            AppError::invalid("/defaultLocale", "invalid_locale", "invalid locale")
        })?,
        None => s.default_locale.clone(),
    };
    if !locales.contains(&default_locale) {
        return Err(AppError::invalid(
            "/defaultLocale",
            "invalid_locale",
            "default locale must be one of the locales",
        ));
    }
    let fallbacks: BTreeMap<String, String> = match &req.locale_fallbacks {
        Some(f) => {
            let mut m = BTreeMap::new();
            for (k, v) in f {
                let (k2, v2) = (normalize_locale(k), normalize_locale(v));
                match (k2, v2) {
                    (Some(k2), Some(v2))
                        if locales.contains(&k2) && locales.contains(&v2) && k2 != v2 =>
                    {
                        m.insert(k2, v2);
                    }
                    _ => {
                        return Err(AppError::invalid(
                            "/localeFallbacks",
                            "invalid_fallback",
                            format!("invalid fallback {k} -> {v}"),
                        ));
                    }
                }
            }
            // reject cycles
            for start in m.keys() {
                let mut seen = BTreeSet::new();
                let mut cur = start.clone();
                while let Some(next) = m.get(&cur) {
                    if !seen.insert(cur.clone()) {
                        return Err(AppError::invalid(
                            "/localeFallbacks",
                            "fallback_cycle",
                            "locale fallbacks contain a cycle",
                        ));
                    }
                    cur = next.clone();
                }
            }
            m
        }
        None => serde_json::from_value(s.locale_fallbacks.clone()).unwrap_or_default(),
    };
    let preview_url = match &req.preview_url {
        Some(Some(u)) if !u.trim().is_empty() => {
            origin_of(u).ok_or_else(|| {
                AppError::invalid("/previewUrl", "invalid_url", "preview URL must be http(s)")
            })?;
            Some(u.trim().to_string())
        }
        Some(_) => None,
        None => s.preview_url.clone(),
    };
    let mut origins = match &req.preview_origins {
        Some(list) => {
            let mut out = Vec::new();
            for (i, o) in list.iter().enumerate() {
                let n = origin_of(o).ok_or_else(|| {
                    AppError::invalid(
                        &format!("/previewOrigins/{i}"),
                        "invalid_origin",
                        "origin must be http(s)://host[:port]",
                    )
                })?;
                if !out.contains(&n) {
                    out.push(n);
                }
            }
            out
        }
        None => s.preview_origins.clone(),
    };
    if let Some(o) = preview_url.as_deref().and_then(origin_of)
        && !origins.contains(&o)
    {
        origins.push(o);
    }
    let policy = match &req.agent_publish_policy {
        Some(p) => p
            .parse::<AgentPublishPolicy>()
            .map_err(|m| AppError::invalid("/agentPublishPolicy", "invalid_policy", m))?,
        None => s
            .agent_publish_policy
            .parse()
            .unwrap_or(AgentPublishPolicy::Forbidden),
    };
    if req.agent_publish_policy.is_some() && !access.can(Scope::MembersWrite) {
        return Err(AppError::forbidden(
            "changing the agent publication policy requires `members:write`",
        ));
    }
    let name = req
        .name
        .as_deref()
        .map(str::trim)
        .unwrap_or(&s.name)
        .to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-120 characters",
        ));
    }
    let guidelines = req
        .guidelines
        .clone()
        .unwrap_or_else(|| s.guidelines.clone());
    if guidelines.len() > 20_000 {
        return Err(AppError::invalid(
            "/guidelines",
            "too_long",
            "guidelines are limited to 20000 bytes",
        ));
    }
    let update_blocks = req.site_blocks.is_some();
    let mut blocks = req.site_blocks.flatten();
    if let Some(b) = blocks.as_mut() {
        if !epiccms_domain::compatibility::valid(b) {
            return Err(AppError::invalid(
                "/siteBlocks",
                "invalid_site_blocks",
                "Expected up to 500 valid keys with 1–64 positive schema versions each",
            ));
        }
        for versions in b.values_mut() {
            versions.sort_unstable();
            versions.dedup();
        }
    }
    let blocks = blocks.map(sqlx::types::Json);
    let fallbacks_json = serde_json::to_value(&fallbacks).unwrap_or_default();
    let mut tx = app.db.begin().await?;
    let row = repo::update_space(
        &mut *tx,
        s.id,
        SpaceUpdate {
            update_blocks,
            site_blocks: blocks.as_ref(),
            name: &name,
            locales: &locales,
            default_locale: &default_locale,
            locale_fallbacks: &fallbacks_json,
            preview_url: preview_url.as_deref(),
            preview_origins: &origins,
            agent_publish_policy: policy.as_str(),
            guidelines: &guidelines,
        },
    )
    .await?;
    audit::record(
        &mut *tx,
        actor,
        Some(s.id),
        "space.updated",
        Some(("space", s.id)),
        json!({"locales": locales, "previewOrigins": origins, "agentPublishPolicy": policy.as_str(),"siteBlocksChanged":s.site_blocks!=row.site_blocks,"siteBlockCount":row.site_blocks.as_ref().map(|b|b.len())}),
    )
    .await?;
    tx.commit().await?;
    app.spaces_cache.invalidate();
    app.cache
        .set_generation(row.id, row.delivery_generation)
        .await;
    let access = SpaceAccess {
        space: row,
        ..access
    };
    Ok(to_dto(&access))
}

pub async fn search(app: &App, actor: &Actor, space: &str, q: &str) -> AppResult<Vec<SearchHit>> {
    let access = app.access(actor, space).await?;
    let q = q.trim();
    if !(2..=100).contains(&q.chars().count()) {
        return Err(AppError::invalid(
            "/q",
            "length",
            "Saisissez entre 2 et 100 caractères.",
        ));
    }
    let content = access.can(Scope::ContentRead);
    let assets = access.can(Scope::AssetsRead);
    let schemas = access.can(Scope::SchemasRead);
    if !(content || assets || schemas) {
        return Err(AppError::forbidden("missing read permission"));
    }
    let hits = epiccms_persistence::search::find(&app.db, access.id(), q, content, assets, schemas)
        .await?;
    Ok(hits
        .into_iter()
        .map(|h| SearchHit {
            kind: h.kind,
            id: h.id,
            title: h.title,
            detail: h.detail,
            locale: h.locale,
            block_id: h.block_id.and_then(|id| id.parse().ok()),
            campaign_id: h.campaign_id,
        })
        .collect())
}

// ---------------------------------------------------------------- members

pub async fn roles(app: &App, actor: &Actor, space: &str) -> AppResult<Vec<CustomRoleDto>> {
    let access = app.access(actor, space).await?;
    access.require(Scope::MembersWrite)?;
    repo::custom_roles(&app.db, access.id())
        .await?
        .into_iter()
        .map(|(id, name, raw, version)| {
            let scopes = raw
                .iter()
                .map(|s| s.parse())
                .collect::<Result<_, String>>()
                .map_err(AppError::Internal)?;
            Ok(CustomRoleDto {
                id: Some(id),
                name,
                scopes,
                version,
            })
        })
        .collect()
}

pub async fn save_role(
    app: &App,
    actor: &Actor,
    space: &str,
    mut req: CustomRoleDto,
) -> AppResult<CustomRoleDto> {
    let access = app.access(actor, space).await?;
    access.require(Scope::MembersWrite)?;
    req.name = req.name.trim().to_owned();
    if req.name.is_empty()
        || req.name.chars().count() > 60
        || req.name.chars().any(char::is_control)
        || req.name.to_lowercase().parse::<Role>().is_ok()
    {
        return Err(AppError::invalid(
            "/name",
            "invalid_role",
            "Nom vide, réservé ou trop long.",
        ));
    }
    let id = match (req.id, req.version) {
        (None, 0) => Uuid::now_v7(),
        (Some(id), 1..) => id,
        _ => {
            return Err(AppError::invalid(
                "/version",
                "invalid_version",
                "Indiquez la version du rôle à modifier.",
            ));
        }
    };
    req.scopes = Scope::custom(&req.scopes)
        .map_err(|m| AppError::invalid("/scopes", "invalid_scope", m))?
        .into_iter()
        .collect();
    let raw = req
        .scopes
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    let mut tx = app.db.begin().await?;
    repo::lock_members(&mut *tx, access.id()).await?;
    req.version = repo::save_role(&mut *tx, access.id(), id, &req.name, &raw, req.version)
        .await?
        .ok_or_else(|| AppError::conflict("Rôle modifié ou supprimé."))?;
    req.id = Some(id);
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "role.saved",
        Some(("role", id)),
        json!(req),
    )
    .await?;
    tx.commit().await?;
    Ok(req)
}

pub async fn delete_role(app: &App, actor: &Actor, space: &str, id: Uuid) -> AppResult<()> {
    let access = app.access(actor, space).await?;
    access.require(Scope::MembersWrite)?;
    let mut tx = app.db.begin().await?;
    repo::lock_members(&mut *tx, access.id()).await?;
    if !repo::delete_role(&mut *tx, access.id(), id).await? {
        return Err(AppError::conflict("Rôle introuvable ou encore attribué."));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "role.deleted",
        Some(("role", id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn members(app: &App, actor: &Actor, space_ref: &str) -> AppResult<Vec<MemberDto>> {
    let access = app.access(actor, space_ref).await?;
    access.require(Scope::SpacesRead)?;
    Ok(repo::list_members(&app.db, access.id())
        .await?
        .into_iter()
        .map(|m| MemberDto {
            user_id: m.user_id,
            email: m.email,
            display_name: m.display_name,
            role: m.role,
        })
        .collect())
}

pub async fn upsert_member(
    app: &App,
    actor: &Actor,
    space_ref: &str,
    req: UpsertMemberRequest,
) -> AppResult<MemberDto> {
    let access = app.access(actor, space_ref).await?;
    access.require(Scope::MembersWrite)?;
    let builtin = req.role.parse::<Role>().ok();
    let role = builtin.unwrap_or(Role::Viewer);
    if role == Role::Owner && access.role != Some(Role::Owner) {
        return Err(AppError::forbidden("only owners can grant the owner role"));
    }
    let email = normalize_email(&req.email)
        .ok_or_else(|| AppError::invalid("/email", "invalid_email", "invalid e-mail"))?;
    let user = identity::find_user_by_email(&app.db, &email)
        .await?
        .ok_or_else(|| {
            AppError::invalid(
                "/email",
                "unknown_user",
                "no account exists for this e-mail; an instance administrator must create it first",
            )
        })?;
    let mut tx = app.db.begin().await?;
    repo::lock_members(&mut *tx, access.id()).await?;
    let previous = repo::find_role(&mut *tx, access.id(), user.id).await?;
    if previous.as_deref() == Some("owner") && access.role != Some(Role::Owner) {
        return Err(AppError::forbidden("only owners can change an owner"));
    }
    if previous.as_deref() == Some("owner")
        && role != Role::Owner
        && repo::count_owners(&mut *tx, access.id()).await? <= 1
    {
        return Err(AppError::conflict("a space must keep at least one owner"));
    }
    repo::upsert_membership(&mut *tx, access.id(), user.id, role.as_str()).await?;
    if builtin.is_none() && !repo::assign_custom(&mut *tx, access.id(), user.id, &req.role).await? {
        return Err(AppError::invalid(
            "/role",
            "invalid_role",
            "Rôle inconnu dans cet espace.",
        ));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "member.upserted",
        Some(("user", user.id)),
        json!({"role": req.role, "previous": previous}),
    )
    .await?;
    tx.commit().await?;
    Ok(MemberDto {
        user_id: user.id,
        email: user.email,
        display_name: user.display_name,
        role: req.role,
    })
}

pub async fn remove_member(
    app: &App,
    actor: &Actor,
    space_ref: &str,
    user_id: Uuid,
) -> AppResult<()> {
    let access = app.access(actor, space_ref).await?;
    access.require(Scope::MembersWrite)?;
    let mut tx = app.db.begin().await?;
    repo::lock_members(&mut *tx, access.id()).await?;
    let role = repo::find_role(&mut *tx, access.id(), user_id)
        .await?
        .ok_or_else(|| AppError::not_found("member"))?;
    if role == "owner" {
        if access.role != Some(Role::Owner) {
            return Err(AppError::forbidden("only owners can remove an owner"));
        }
        if repo::count_owners(&mut *tx, access.id()).await? <= 1 {
            return Err(AppError::conflict("a space must keep at least one owner"));
        }
    }
    repo::delete_membership(&mut *tx, access.id(), user_id).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "member.removed",
        Some(("user", user_id)),
        json!({"role": role}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------- tokens

pub async fn tokens(app: &App, actor: &Actor, space_ref: &str) -> AppResult<Vec<TokenDto>> {
    let access = app.access(actor, space_ref).await?;
    access.require(Scope::SettingsWrite)?;
    Ok(identity::list_credentials(&app.db, access.id())
        .await?
        .into_iter()
        .map(mappers::token)
        .collect())
}

pub async fn create_token(
    app: &App,
    actor: &Actor,
    space_ref: &str,
    req: CreateTokenRequest,
) -> AppResult<CreatedToken> {
    let access = app.access(actor, space_ref).await?;
    access.require(Scope::SettingsWrite)?;
    if actor.token.is_some() {
        return Err(AppError::forbidden("tokens cannot create other tokens"));
    }
    let kind: TokenKind = req
        .kind
        .parse()
        .map_err(|m: String| AppError::invalid("/kind", "invalid_kind", m))?;
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-80 characters",
        ));
    }
    let mut scopes: BTreeSet<Scope> = BTreeSet::new();
    if kind != TokenKind::Delivery {
        for (i, s) in req.scopes.iter().enumerate() {
            let sc: Scope = s.parse().map_err(|m: String| {
                AppError::invalid(&format!("/scopes/{i}"), "invalid_scope", m)
            })?;
            if !access.can(sc) {
                return Err(AppError::forbidden(format!(
                    "you cannot grant `{sc}` which you do not hold"
                )));
            }
            scopes.insert(sc);
        }
        if scopes.is_empty() {
            return Err(AppError::invalid(
                "/scopes",
                "missing_scopes",
                "at least one scope is required",
            ));
        }
        if scopes.contains(&Scope::MembersWrite) {
            return Err(AppError::invalid(
                "/scopes",
                "invalid_scope",
                "`members:write` cannot be granted to tokens",
            ));
        }
    }
    let expires_at = match req.expires_in_days {
        Some(d) if (1..=3650).contains(&d) => Some(OffsetDateTime::now_utc() + Duration::days(d)),
        Some(_) => {
            return Err(AppError::invalid(
                "/expiresInDays",
                "invalid_expiry",
                "expiry must be between 1 and 3650 days",
            ));
        }
        None if kind == TokenKind::Delivery => None,
        None => Some(OffsetDateTime::now_utc() + Duration::days(90)),
    };
    let secret = security::new_token(kind.prefix());
    let prefix: String = if req.oauth.is_some() {
        "OAuth 2.1".into()
    } else {
        secret.chars().take(kind.prefix().len() + 6).collect()
    };
    let scope_strings: Vec<String> = scopes.iter().map(|s| s.as_str().to_string()).collect();
    let mut tx = app.db.begin().await?;
    let row = identity::insert_credential(
        &mut *tx,
        Uuid::now_v7(),
        access.id(),
        kind.as_str(),
        name,
        &security::token_hash(&secret),
        &prefix,
        &scope_strings,
        actor.user_id,
        expires_at,
    )
    .await?;
    if let Some(binding) = &req.oauth {
        let provider = app
            .federation
            .oauth
            .as_ref()
            .ok_or_else(|| AppError::bad("OAuth MCP is disabled"))?;
        if kind != TokenKind::Mcp
            || [&binding.client_id, &binding.subject]
                .iter()
                .any(|v| v.trim().is_empty() || v.len() > 255)
        {
            return Err(AppError::invalid(
                "/oauth",
                "invalid_binding",
                "MCP, client ID and subject required",
            ));
        }
        sqlx::query("UPDATE api_credentials SET oauth_issuer=$3,oauth_client=$4,oauth_subject=$5 WHERE space_id=$1 AND id=$2")
            .bind(access.id()).bind(row.id).bind(&provider.issuer).bind(&binding.client_id).bind(&binding.subject)
            .execute(&mut *tx).await.map_err(|e|if epiccms_persistence::is_unique_violation(&e){
                AppError::conflict("Révoquez d’abord l’autorisation existante.")
            }else{e.into()})?;
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "token.created",
        Some(("token", row.id)),
        json!({"kind": kind.as_str(), "scopes": scope_strings,"oauth":req.oauth}),
    )
    .await?;
    tx.commit().await?;
    Ok(CreatedToken {
        token: mappers::token(row),
        secret: if req.oauth.is_some() {
            String::new()
        } else {
            secret
        },
    })
}

pub async fn revoke_token(
    app: &App,
    actor: &Actor,
    space_ref: &str,
    token_id: Uuid,
) -> AppResult<()> {
    let access = app.access(actor, space_ref).await?;
    access.require(Scope::SettingsWrite)?;
    let mut tx = app.db.begin().await?;
    if !identity::revoke_credential(&mut *tx, access.id(), token_id).await? {
        return Err(AppError::not_found("token"));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "token.revoked",
        Some(("token", token_id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------- redirects

pub async fn redirects(app: &App, access: &SpaceAccess) -> AppResult<Vec<RedirectDto>> {
    access.require(Scope::ContentRead)?;
    Ok(repo::list_redirects(&app.db, access.id())
        .await?
        .into_iter()
        .map(|r| RedirectDto {
            id: r.id,
            from: r.from_path,
            to: r.to_path,
            status: r.status_code,
        })
        .collect())
}

pub async fn create_redirect(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateRedirectRequest,
) -> AppResult<RedirectDto> {
    access.require(Scope::ContentWrite)?;
    let from = normalize_path(&req.from)
        .ok_or_else(|| AppError::invalid("/from", "invalid_path", "invalid source path"))?;
    let to = if req.to.starts_with("https://") || req.to.starts_with("http://") {
        req.to.trim().to_string()
    } else {
        normalize_path(&req.to)
            .ok_or_else(|| AppError::invalid("/to", "invalid_path", "invalid target"))?
    };
    if from == to {
        return Err(AppError::invalid(
            "/to",
            "redirect_loop",
            "a redirect cannot point to itself",
        ));
    }
    let status = req.status.unwrap_or(301);
    if ![301, 302, 307, 308].contains(&status) {
        return Err(AppError::invalid(
            "/status",
            "invalid_status",
            "status must be 301, 302, 307 or 308",
        ));
    }
    let mut tx = app.db.begin().await?;
    let r = repo::insert_redirect(&mut *tx, access.id(), &from, &to, status).await?;
    repo::bump_generation(&mut *tx, access.id()).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "redirect.saved",
        Some(("redirect", r.id)),
        json!({"from": from, "to": to}),
    )
    .await?;
    tx.commit().await?;
    Ok(RedirectDto {
        id: r.id,
        from: r.from_path,
        to: r.to_path,
        status: r.status_code,
    })
}

pub async fn delete_redirect(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
) -> AppResult<()> {
    access.require(Scope::ContentWrite)?;
    let mut tx = app.db.begin().await?;
    if !repo::delete_redirect(&mut *tx, access.id(), id).await? {
        return Err(AppError::not_found("redirect"));
    }
    repo::bump_generation(&mut *tx, access.id()).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "redirect.deleted",
        Some(("redirect", id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------- dashboard

pub async fn dashboard(app: &App, access: &SpaceAccess) -> AppResult<DashboardDto> {
    access.require(Scope::ContentRead)?;
    let sid = access.id();
    let st = contents::stats(&app.db, sid).await?;
    let q = outbox::stats(&app.db, Some(sid)).await?;
    let recent = contents::search(
        &app.db,
        sid,
        &contents::SearchFilter {
            locale: access.space.default_locale.clone(),
            limit: 8,
            ..Default::default()
        },
    )
    .await?
    .into_iter()
    .map(mappers::summary)
    .collect();
    let requests: Vec<PublicationRequestDto> =
        workflow::list_publication_requests(&app.db, sid, Some("pending"), 10)
            .await?
            .into_iter()
            .map(mappers::publication_request)
            .collect();
    let failures = if access.can(Scope::SettingsWrite) {
        outbox::recent_failures(&app.db, sid, 10)
            .await?
            .into_iter()
            .map(mappers::delivery)
            .collect()
    } else {
        vec![]
    };
    let activity = if access.can(Scope::AuditRead) {
        epiccms_persistence::audit::list(
            &app.db,
            sid,
            &epiccms_persistence::audit::AuditFilter {
                limit: 12,
                ..Default::default()
            },
        )
        .await?
        .into_iter()
        .map(mappers::audit)
        .collect()
    } else {
        vec![]
    };
    Ok(DashboardDto {
        stats: SpaceStatsDto {
            contents: st.contents,
            drafts: st.drafts,
            changed: st.changed,
            published_week: st.published_week,
            pending_requests: requests.len() as i64,
            failed_jobs: q.deliveries_dead + q.outbox_dead,
        },
        recent,
        requests,
        failures,
        activity,
    })
}

#[cfg(test)]
mod tests {
    use super::origin_of;

    #[test]
    fn origins() {
        assert_eq!(
            origin_of("http://localhost:4000/preview?x=1").unwrap(),
            "http://localhost:4000"
        );
        assert_eq!(
            origin_of("https://Example.com").unwrap(),
            "https://example.com"
        );
        assert!(origin_of("javascript:alert(1)").is_none());
        assert!(origin_of("https://user@evil.com").is_none());
    }
}
