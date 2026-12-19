//! Authentication extractors for the Management API.
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, header};
use epiccms_application::actor::Actor;
use epiccms_application::auth::{self, SessionPrincipal};
use epiccms_application::{ApiError, AppError, security};
use epiccms_domain::auth::TokenKind;

use crate::ApiState;

pub const SESSION_COOKIE: &str = "epiccms_session";
pub const CSRF_HEADER: &str = "x-csrf-token";

pub fn request_id(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}

pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|kv| {
            let (k, v) = kv.trim().split_once('=')?;
            (k == name).then(|| v.to_string())
        })
}

pub fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .map(|s| s.trim().to_string())
}

/// Authenticated caller: a browser session (with CSRF on unsafe methods) or a
/// management token. MCP and delivery tokens are refused here.
pub struct Auth {
    pub actor: Actor,
    pub session: Option<SessionPrincipal>,
}

impl FromRequestParts<ApiState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &ApiState,
    ) -> Result<Self, Self::Rejection> {
        let rid = request_id(&parts.headers);
        let wrap = |e: AppError| ApiError {
            error: e,
            request_id: rid.clone(),
        };
        if let Some(token) = bearer(&parts.headers) {
            let actor = auth::authenticate_token(&state.app, &token, &[TokenKind::Management])
                .await
                .map_err(wrap)?;
            return Ok(Auth {
                actor: actor.with_request_id(rid.clone()),
                session: None,
            });
        }
        let Some(cookie) = cookie(&parts.headers, SESSION_COOKIE) else {
            return Err(wrap(AppError::Unauthorized(
                "authentication required".into(),
            )));
        };
        let principal = auth::authenticate_session(&state.app, &cookie)
            .await
            .map_err(wrap)?
            .ok_or_else(|| wrap(AppError::Unauthorized("session expired".into())))?;
        let unsafe_method = !matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS);
        if unsafe_method {
            let sent = parts
                .headers
                .get(CSRF_HEADER)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if !security::constant_time_eq(sent.as_bytes(), principal.csrf_token.as_bytes()) {
                return Err(wrap(AppError::forbidden("missing or invalid CSRF token")));
            }
        }
        let actor = principal.actor.clone().with_request_id(rid);
        Ok(Auth {
            actor,
            session: Some(principal),
        })
    }
}

/// Parses `If-Match: "7"` / `7` / `W/"7"` into a version number.
pub fn if_match(headers: &HeaderMap) -> Option<i32> {
    let raw = headers.get(header::IF_MATCH)?.to_str().ok()?;
    raw.trim()
        .trim_start_matches("W/")
        .trim_matches('"')
        .trim_start_matches('v')
        .parse()
        .ok()
}
