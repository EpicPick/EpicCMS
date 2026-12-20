//! Authentication: password sessions, API/MCP tokens, user provisioning.
use crate::actor::{Actor, TokenGrant};
use crate::error::{AppError, AppResult};
use crate::{App, audit, mappers, security};
use epiccms_domain::auth::{ActorKind, Scope, TokenKind};
use epiccms_domain::text::normalize_email;
use epiccms_persistence::identity;
use epiccms_shared_contracts::{CreateUserRequest, SessionInfo, UserDto};
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

pub struct LoginOutcome {
    pub session_token: String,
    pub csrf_token: String,
    pub expires_at: OffsetDateTime,
    pub user: UserDto,
    pub actor: Actor,
}

/// Authenticated browser session.
#[derive(Debug, Clone)]
pub struct SessionPrincipal {
    pub actor: Actor,
    pub session_id: Uuid,
    pub csrf_token: String,
}

pub(crate) fn user_actor(u: &identity::UserRow) -> Actor {
    Actor {
        kind: ActorKind::User,
        id: Some(u.id),
        user_id: Some(u.id),
        label: u.display_name.clone(),
        is_instance_admin: u.is_instance_admin,
        token: None,
        request_id: None,
    }
}

pub async fn login(
    app: &App,
    email: &str,
    password: &str,
    user_agent: Option<&str>,
    ip: Option<&str>,
) -> AppResult<LoginOutcome> {
    let invalid = || AppError::Unauthorized("invalid email or password".into());
    let Some(email) = normalize_email(email) else {
        security::burn_password_check(password);
        return Err(invalid());
    };
    let user = identity::find_user_by_email(&app.db, &email).await?;
    let user = match user {
        Some(u) if u.status == "active" && u.password_hash.is_some() => u,
        _ => {
            security::burn_password_check(password);
            return Err(invalid());
        }
    };
    let ok = security::verify_password(password, user.password_hash.as_deref().unwrap_or_default());
    if !ok {
        audit::record(
            &app.db,
            &user_actor(&user),
            None,
            "auth.login_failed",
            Some(("user", user.id)),
            json!({}),
        )
        .await?;
        return Err(invalid());
    }
    issue_session(app, user, user_agent, ip, "password").await
}

pub(crate) async fn issue_session(
    app: &App,
    user: identity::UserRow,
    user_agent: Option<&str>,
    ip: Option<&str>,
    method: &str,
) -> AppResult<LoginOutcome> {
    let token = security::random_secret();
    let csrf = security::random_secret();
    let expires_at = OffsetDateTime::now_utc() + Duration::hours(app.config.session_ttl_hours);
    let mut tx = app.db.begin().await?;
    identity::insert_session(
        &mut *tx,
        Uuid::now_v7(),
        &security::token_hash(&token),
        user.id,
        &csrf,
        expires_at,
        user_agent,
        ip,
    )
    .await?;
    identity::touch_login(&mut *tx, user.id).await?;
    audit::record(
        &mut *tx,
        &user_actor(&user),
        None,
        "auth.login",
        Some(("user", user.id)),
        json!({"method":method}),
    )
    .await?;
    tx.commit().await?;
    Ok(LoginOutcome {
        session_token: token,
        csrf_token: csrf,
        expires_at,
        user: mappers::user(&user),
        actor: user_actor(&user),
    })
}

pub async fn logout(app: &App, principal: &SessionPrincipal) -> AppResult<()> {
    identity::delete_session(&app.db, principal.session_id).await?;
    audit::record(
        &app.db,
        &principal.actor,
        None,
        "auth.logout",
        None,
        json!({}),
    )
    .await
}

/// Resolves a session cookie value. Sliding expiration (refreshed at most every 5 minutes).
pub async fn authenticate_session(app: &App, token: &str) -> AppResult<Option<SessionPrincipal>> {
    let Some(s) = identity::find_session(&app.db, &security::token_hash(token)).await? else {
        return Ok(None);
    };
    let Some(user) = identity::find_user(&app.db, s.user_id).await? else {
        return Ok(None);
    };
    if user.status != "active" {
        return Ok(None);
    }
    if OffsetDateTime::now_utc() - s.last_seen_at > Duration::minutes(5) {
        identity::touch_session(
            &app.db,
            s.id,
            OffsetDateTime::now_utc() + Duration::hours(app.config.session_ttl_hours),
        )
        .await?;
    }
    Ok(Some(SessionPrincipal {
        actor: user_actor(&user),
        session_id: s.id,
        csrf_token: s.csrf_token,
    }))
}

/// Resolves a bearer token restricted to the given kinds. Unknown, revoked, expired or
/// wrong-kind tokens are all rejected identically.
pub async fn authenticate_token(app: &App, raw: &str, allowed: &[TokenKind]) -> AppResult<Actor> {
    let reject = || AppError::Unauthorized("invalid or expired token".into());
    let kind = [TokenKind::Delivery, TokenKind::Management, TokenKind::Mcp]
        .into_iter()
        .find(|k| raw.starts_with(k.prefix()))
        .ok_or_else(reject)?;
    if !allowed.contains(&kind) {
        return Err(reject());
    }
    let row = identity::find_active_credential(&app.db, &security::token_hash(raw))
        .await?
        .ok_or_else(reject)?;
    if row.kind != kind.as_str() {
        return Err(reject());
    }
    identity::touch_credential(&app.db, row.space_id, row.id).await?;
    let scopes = match kind {
        TokenKind::Delivery => [Scope::ContentRead, Scope::AssetsRead]
            .into_iter()
            .collect(),
        _ => row
            .scopes
            .iter()
            .filter_map(|s| s.parse::<Scope>().ok())
            .collect(),
    };
    Ok(Actor {
        kind: if kind == TokenKind::Mcp {
            ActorKind::Mcp
        } else {
            ActorKind::Api
        },
        id: Some(row.id),
        user_id: None,
        label: row.name.clone(),
        is_instance_admin: false,
        token: Some(TokenGrant {
            token_id: row.id,
            space_id: row.space_id,
            kind,
            scopes,
            created_by: row.created_by,
        }),
        request_id: None,
    })
}

pub async fn session_info(app: &App, actor: &Actor, csrf_token: &str) -> AppResult<SessionInfo> {
    let user_id = actor
        .user_id
        .ok_or_else(|| AppError::Unauthorized("session required".into()))?;
    let user = identity::find_user(&app.db, user_id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("unknown user".into()))?;
    let spaces = crate::spaces::list(app, actor).await?;
    Ok(SessionInfo {
        user: mappers::user(&user),
        csrf_token: csrf_token.to_string(),
        spaces,
    })
}

async fn insert_user(app: &App, req: &CreateUserRequest) -> AppResult<identity::UserRow> {
    let email = normalize_email(&req.email)
        .ok_or_else(|| AppError::invalid("/email", "invalid_email", "invalid e-mail address"))?;
    security::check_password_policy(&req.password)
        .map_err(|m| AppError::invalid("/password", "weak_password", m))?;
    let name = req.display_name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::invalid(
            "/displayName",
            "invalid_name",
            "display name must be 1-120 characters",
        ));
    }
    let hash = security::hash_password(&req.password).map_err(AppError::Internal)?;
    match identity::insert_user(
        &app.db,
        Uuid::now_v7(),
        &email,
        name,
        Some(&hash),
        req.is_instance_admin,
    )
    .await
    {
        Ok(u) => Ok(u),
        Err(e) if epiccms_persistence::is_unique_violation(&e) => {
            Err(AppError::conflict("a user with this e-mail already exists"))
        }
        Err(e) => Err(e.into()),
    }
}

/// Creates a user account (instance administrators only).
pub async fn create_user(app: &App, actor: &Actor, req: CreateUserRequest) -> AppResult<UserDto> {
    if !actor.is_instance_admin || actor.token.is_some() {
        return Err(AppError::forbidden(
            "only instance administrators can create users",
        ));
    }
    let u = insert_user(app, &req).await?;
    audit::record(
        &app.db,
        actor,
        None,
        "user.created",
        Some(("user", u.id)),
        json!({"email": u.email}),
    )
    .await?;
    Ok(mappers::user(&u))
}

/// First administrator, provisioned from the CLI (no default password exists).
pub async fn bootstrap_admin(
    app: &App,
    email: &str,
    display_name: &str,
    password: &str,
) -> AppResult<UserDto> {
    let req = CreateUserRequest {
        email: email.into(),
        display_name: display_name.into(),
        password: password.into(),
        is_instance_admin: true,
    };
    let u = insert_user(app, &req).await?;
    audit::record(
        &app.db,
        &Actor::system("cli"),
        None,
        "user.bootstrap_admin",
        Some(("user", u.id)),
        json!({"email": u.email}),
    )
    .await?;
    Ok(mappers::user(&u))
}

pub async fn change_password(app: &App, actor: &Actor, current: &str, new: &str) -> AppResult<()> {
    let uid = actor
        .user_id
        .ok_or_else(|| AppError::forbidden("session required"))?;
    let user = identity::find_user(&app.db, uid)
        .await?
        .ok_or_else(|| AppError::not_found("user"))?;
    if !security::verify_password(current, user.password_hash.as_deref().unwrap_or_default()) {
        return Err(AppError::invalid(
            "/currentPassword",
            "invalid_password",
            "current password is incorrect",
        ));
    }
    security::check_password_policy(new)
        .map_err(|m| AppError::invalid("/newPassword", "weak_password", m))?;
    let hash = security::hash_password(new).map_err(AppError::Internal)?;
    identity::set_password(&app.db, uid, &hash).await?;
    audit::record(
        &app.db,
        actor,
        None,
        "user.password_changed",
        Some(("user", uid)),
        json!({}),
    )
    .await
}
