//! Read surfaces consumed by client sites.
//!
//! * `/delivery/v1/{space}/…` — published content only, delivery token, ETag/304,
//!   public cache headers, CORS `*` (no credentials).
//! * `/preview/v1/{space}/…` — drafts for one preview session, preview token only,
//!   `Cache-Control: no-store`, CORS restricted to the space's preview origins.
#![forbid(unsafe_code)]

pub mod render;

use axum::extract::{FromRequest, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use epiccms_application::actor::Actor;
use epiccms_application::delivery::{self, Cached, Fallback, Lookup, Options};
use epiccms_application::{ApiError, App, AppError, auth, preview};
use epiccms_domain::auth::TokenKind;
use serde::Deserialize;
use uuid::Uuid;

type R<T> = Result<T, ApiError>;

fn token_from(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_string)
        .or_else(|| {
            headers
                .get("x-epic-token")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        })
        .or_else(|| query_token.map(str::to_string))
}

async fn delivery_actor(
    app: &App,
    headers: &HeaderMap,
    query_token: Option<&str>,
) -> Result<Actor, AppError> {
    let token = token_from(headers, query_token)
        .ok_or_else(|| AppError::Unauthorized("a delivery token is required".into()))?;
    auth::authenticate_token(app, &token, &[TokenKind::Delivery]).await
}

/// JSON response with strong ETag, conditional 304 and public caching.
fn cached_response(c: Cached, headers: &HeaderMap) -> Response {
    let inm = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok());
    let mut res = if inm.is_some_and(|v| v.split(',').any(|t| t.trim() == c.etag)) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(header::CONTENT_TYPE, "application/json")], c.body).into_response()
    };
    let h = res.headers_mut();
    h.insert(
        header::ETAG,
        HeaderValue::from_str(&c.etag).unwrap_or(HeaderValue::from_static("\"\"")),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=30, stale-while-revalidate=120"),
    );
    h.insert(
        header::VARY,
        HeaderValue::from_static("Authorization, X-Epic-Token"),
    );
    h.insert(
        "x-epic-cache",
        HeaderValue::from_static(if c.cache_hit { "hit" } else { "miss" }),
    );
    res
}

pub fn delivery_router(app: App) -> Router {
    Router::new()
        .route("/{space}/content", get(by_slug))
        .route("/{space}/render", get(render_region))
        .route(
            "/{space}/forms/{content}/{block}",
            axum::routing::post(submit_form),
        )
        .route(
            "/{space}/experiments/{id}",
            axum::routing::post(count_experiment),
        )
        .route("/{space}/contents", get(list))
        .route("/{space}/contents/{id}", get(by_id))
        .route("/{space}/sitemap", get(sitemap))
        .route("/{space}/redirects", get(redirects))
        .route("/{space}/assets/{id}", get(asset))
        .route("/{space}/assets/{id}/{filename}", get(asset_named))
        .layer(middleware::from_fn(open_cors))
        .with_state(app)
}

async fn open_cors(req: Request, next: Next) -> Response {
    if req.method() == Method::OPTIONS {
        let mut res = StatusCode::NO_CONTENT.into_response();
        cors_headers(res.headers_mut(), "*");
        return res;
    }
    let mut res = next.run(req).await;
    cors_headers(res.headers_mut(), "*");
    res
}

fn cors_headers(h: &mut HeaderMap, origin: &str) {
    if let Ok(v) = HeaderValue::from_str(origin) {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
    }
    h.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Authorization, X-Epic-Token, If-None-Match, Content-Type"),
    );
    h.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("ETag, X-Epic-Cache"),
    );
    h.insert(
        header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("600"),
    );
}

#[derive(Deserialize, Default)]
struct ContentQuery {
    slug: Option<String>,
    locale: Option<String>,
    fallback: Option<String>,
    resolve: Option<u8>,
    token: Option<String>,
}

fn options(q: &ContentQuery) -> Result<Options, AppError> {
    Ok(Options {
        locale: q.locale.clone(),
        fallback: match &q.fallback {
            Some(f) => f.parse()?,
            None => Fallback::Chain,
        },
        resolve_depth: q.resolve.unwrap_or(1).min(2),
    })
}

async fn by_slug(
    State(app): State<App>,
    headers: HeaderMap,
    Path(space): Path<String>,
    Query(q): Query<ContentQuery>,
) -> R<Response> {
    let actor = delivery_actor(&app, &headers, q.token.as_deref()).await?;
    let slug = q
        .slug
        .clone()
        .ok_or_else(|| AppError::bad("`slug` query parameter is required"))?;
    let c = delivery::content(&app, &actor, &space, Lookup::Path(slug), options(&q)?).await?;
    Ok(cached_response(c, &headers))
}

async fn by_id(
    State(app): State<App>,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<ContentQuery>,
) -> R<Response> {
    let actor = delivery_actor(&app, &headers, q.token.as_deref()).await?;
    let c = delivery::content(&app, &actor, &space, Lookup::Id(id), options(&q)?).await?;
    Ok(cached_response(c, &headers))
}

#[derive(Deserialize, Default)]
struct RenderQuery {
    slug: Option<String>,
    locale: Option<String>,
    fallback: Option<String>,
    token: Option<String>,
    /// `0` ignores the published `/globals/theme`.
    theme: Option<u8>,
    /// `0` renders plain markup instead of a declarative shadow root.
    shadow: Option<u8>,
    /// Blocks field to render (default `body`).
    field: Option<String>,
}

/// Bumped whenever the markup changes, so cached fragments are not reused.
const RENDER_VERSION: &str = "4";

/// HTML fragment of a published content (ADR-010).
async fn render_region(
    State(app): State<App>,
    headers: HeaderMap,
    Path(space): Path<String>,
    Query(q): Query<RenderQuery>,
) -> R<Response> {
    let actor = delivery_actor(&app, &headers, q.token.as_deref()).await?;
    let slug = q
        .slug
        .clone()
        .ok_or_else(|| AppError::bad("`slug` query parameter is required"))?;
    let field = q.field.clone().unwrap_or_else(|| "body".into());
    if !(1..=64).contains(&field.len())
        || !field.starts_with(|c: char| c.is_ascii_lowercase())
        || !field
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(AppError::bad("invalid `field`").into());
    }
    let opts = Options {
        locale: q.locale.clone(),
        fallback: match &q.fallback {
            Some(f) => f.parse()?,
            None => Fallback::Chain,
        },
        resolve_depth: 1,
    };
    let page = delivery::content(&app, &actor, &space, Lookup::Path(slug), opts.clone()).await?;
    let theme = if q.theme == Some(0) {
        None
    } else {
        match delivery::content(
            &app,
            &actor,
            &space,
            Lookup::Path("/globals/theme".into()),
            opts,
        )
        .await
        {
            Ok(t) => Some(t),
            Err(AppError::NotFound(_)) => None,
            Err(e) => return Err(e.into()),
        }
    };
    let parse = |c: &Cached| -> Result<serde_json::Value, AppError> {
        serde_json::from_slice::<serde_json::Value>(&c.body)
            .map(|mut v| v["data"].take())
            .map_err(|e| AppError::Internal(e.to_string()))
    };
    let data = parse(&page)?;
    let theme_fields = theme
        .as_ref()
        .map(|t| parse(t).map(|mut v| v["content"].take()))
        .transpose()?;
    let shadow = q.shadow != Some(0);
    let cms = app.url("");
    let etag = format!(
        "\"{}\"",
        epiccms_domain::hash::sha256_hex(
            format!(
                "{RENDER_VERSION}|{}|{}|{field}|{shadow}|{cms}",
                page.etag,
                theme.as_ref().map(|t| t.etag.as_str()).unwrap_or("-")
            )
            .as_bytes()
        )
    );
    let html = render::region(&render::Region {
        cms: &cms,
        space: &space,
        content: &data,
        theme: theme_fields.as_ref(),
        field: &field,
        shadow,
    });
    let mut res = cached_response(
        Cached {
            body: html.into_bytes(),
            etag,
            cache_hit: page.cache_hit,
        },
        &headers,
    );
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    res.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(res)
}

/// Public and anonymous: a page reports that a variant was seen, or reached the goal.
async fn count_experiment(
    State(app): State<App>,
    Path((space, id)): Path<(String, Uuid)>,
    body: axum::body::Bytes,
) -> R<StatusCode> {
    // sent as text/plain, to avoid a preflight request
    let event = serde_json::from_slice(&body[..body.len().min(1024)])
        .map_err(|_| AppError::bad("invalid event"))?;
    epiccms_application::experiments::count(&app, &space, id, event).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
struct FormQuery {
    locale: Option<String>,
}

/// Public and anonymous: a visitor answers a form of a published page.
async fn submit_form(
    State(app): State<App>,
    Path((space, content, block)): Path<(String, Uuid, Uuid)>,
    Query(q): Query<FormQuery>,
    req: Request,
) -> R<Response> {
    let json = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    let back = req
        .headers()
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.starts_with("https://") || v.starts_with("http://"))
        .map(str::to_string);
    let body = axum::body::to_bytes(req.into_body(), 256 * 1024)
        .await
        .map_err(|_| AppError::PayloadTooLarge("form".into()))?;
    let answers: std::collections::HashMap<String, String> = if json {
        serde_json::from_slice(&body).map_err(|_| AppError::bad("invalid answers"))?
    } else {
        let req = Request::builder()
            .method(Method::POST)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(axum::body::Body::from(body))
            .map_err(|e| AppError::Internal(e.to_string()))?;
        axum::Form::from_request(req, &())
            .await
            .map(|axum::Form(v)| v)
            .map_err(|_| AppError::bad("invalid answers"))?
    };
    let result = epiccms_application::forms::submit(
        &app,
        &space,
        content,
        block,
        q.locale.as_deref(),
        answers,
    )
    .await;
    if json {
        return Ok(Json(serde_json::json!({"message": result?.message})).into_response());
    }
    // without script, the visitor needs a page in return
    let (status, message) = match result {
        Ok(r) => (StatusCode::OK, r.message),
        Err(AppError::Validation(issues)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            issues
                .into_iter()
                .map(|i| i.message)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        Err(e) => return Err(e.into()),
    };
    Ok((
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; style-src 'unsafe-inline'",
            ),
        ],
        render::form_reply(&message, back.as_deref()),
    )
        .into_response())
}

#[derive(Deserialize, Default)]
struct ListQuery {
    #[serde(rename = "type")]
    content_type: Option<String>,
    locale: Option<String>,
    path: Option<String>,
    cursor: Option<String>,
    limit: Option<i64>,
    resolve: Option<u8>,
    token: Option<String>,
}

async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Path(space): Path<String>,
    Query(q): Query<ListQuery>,
) -> R<Response> {
    let actor = delivery_actor(&app, &headers, q.token.as_deref()).await?;
    let c = delivery::list(
        &app,
        &actor,
        &space,
        delivery::ListQuery {
            content_type: q.content_type,
            locale: q.locale,
            path_prefix: q.path,
            cursor: q.cursor,
            limit: q.limit,
            resolve_depth: q.resolve.unwrap_or(0),
        },
    )
    .await?;
    Ok(cached_response(c, &headers))
}

#[derive(Deserialize, Default)]
struct TokenQuery {
    token: Option<String>,
}

async fn sitemap(
    State(app): State<App>,
    headers: HeaderMap,
    Path(space): Path<String>,
    Query(q): Query<TokenQuery>,
) -> R<Response> {
    let actor = delivery_actor(&app, &headers, q.token.as_deref()).await?;
    Ok(cached_response(
        delivery::sitemap(&app, &actor, &space).await?,
        &headers,
    ))
}

async fn redirects(
    State(app): State<App>,
    headers: HeaderMap,
    Path(space): Path<String>,
    Query(q): Query<TokenQuery>,
) -> R<Response> {
    let actor = delivery_actor(&app, &headers, q.token.as_deref()).await?;
    Ok(cached_response(
        delivery::redirects(&app, &actor, &space).await?,
        &headers,
    ))
}

#[derive(Deserialize, Default)]
struct SigQuery {
    format: Option<String>,
    exp: Option<i64>,
    sig: Option<String>,
}

async fn asset(
    State(app): State<App>,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<SigQuery>,
) -> R<Response> {
    serve_asset(app, headers, space, id, q).await
}

async fn asset_named(
    State(app): State<App>,
    headers: HeaderMap,
    Path((space, id, _name)): Path<(String, Uuid, String)>,
    Query(q): Query<SigQuery>,
) -> R<Response> {
    serve_asset(app, headers, space, id, q).await
}

async fn serve_asset(
    app: App,
    headers: HeaderMap,
    space: String,
    id: Uuid,
    q: SigQuery,
) -> R<Response> {
    let sig = q.exp.zip(q.sig);
    let a = delivery::asset(&app, &space, id, sig, q.format.as_deref()).await?;
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        == Some(a.etag.as_str())
    {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }
    let cache = if a.public {
        "public, max-age=86400"
    } else {
        "private, max-age=600"
    };
    Ok((
        [
            (header::CONTENT_TYPE, a.mime),
            (header::ETAG, a.etag),
            (header::CACHE_CONTROL, cache.to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox".to_string(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{}\"", a.filename.replace('"', "")),
            ),
        ],
        a.bytes,
    )
        .into_response())
}

// ---------------------------------------------------------------- preview

pub fn preview_router(app: App) -> Router {
    Router::new()
        .route(
            "/{space}/content",
            get(preview_path).options(preview_preflight),
        )
        .route(
            "/{space}/contents",
            get(preview_list).options(preview_preflight),
        )
        .route(
            "/{space}/sitemap",
            get(preview_map).options(preview_preflight),
        )
        .route(
            "/{space}/contents/{id}",
            get(preview_content).options(preview_preflight),
        )
        .layer(middleware::from_fn_with_state(app.clone(), preview_cors))
        .with_state(app)
}

/// Dynamic CORS: only the space's configured preview origins are allowed.
async fn preview_cors(State(app): State<App>, req: Request, next: Next) -> Response {
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let space_ref = req
        .uri()
        .path()
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("")
        .to_string();
    let allowed = match (&origin, app.cached_space(&space_ref).await) {
        (Some(o), Ok(space)) => space
            .preview_origins
            .iter()
            .any(|p| p == o)
            .then(|| o.clone()),
        _ => None,
    };
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::VARY, HeaderValue::from_static("Origin"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(o) = allowed {
        if let Ok(v) = HeaderValue::from_str(&o) {
            h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
        }
        h.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, OPTIONS"),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("Authorization, Content-Type"),
        );
        h.insert(
            header::ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static("300"),
        );
    }
    res
}

async fn preview_preflight() -> StatusCode {
    StatusCode::NO_CONTENT
}

#[derive(Deserialize, Default)]
struct PreviewQuery {
    locale: Option<String>,
    slug: Option<String>,
}

async fn preview_path(
    State(app): State<App>,
    headers: HeaderMap,
    Path(space): Path<String>,
    Query(q): Query<PreviewQuery>,
) -> R<Response> {
    let grant = grant(&app, &headers).await?;
    let slug = q.slug.ok_or_else(|| AppError::bad("missing slug"))?;
    Ok(Json(
        preview::site(
            &app,
            &grant,
            &space,
            q.locale.as_deref(),
            preview::SiteRequest::Path(slug),
        )
        .await?,
    )
    .into_response())
}
async fn preview_list(
    State(app): State<App>,
    headers: HeaderMap,
    Path(space): Path<String>,
    Query(q): Query<ListQuery>,
) -> R<Response> {
    let grant = grant(&app, &headers).await?;
    let list = delivery::ListQuery {
        content_type: q.content_type,
        path_prefix: q.path,
        cursor: q.cursor,
        limit: q.limit,
        ..Default::default()
    };
    Ok(Json(
        preview::site(
            &app,
            &grant,
            &space,
            q.locale.as_deref(),
            preview::SiteRequest::List(list),
        )
        .await?,
    )
    .into_response())
}
async fn preview_map(
    State(app): State<App>,
    headers: HeaderMap,
    Path(space): Path<String>,
) -> R<Response> {
    let grant = grant(&app, &headers).await?;
    Ok(
        Json(preview::site(&app, &grant, &space, None, preview::SiteRequest::Map).await?)
            .into_response(),
    )
}

async fn preview_content(
    State(app): State<App>,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<PreviewQuery>,
) -> R<Response> {
    let grant = grant(&app, &headers).await?;
    let body = preview::draft(&app, &grant, &space, id, q.locale.as_deref()).await?;
    Ok(Json(body).into_response())
}
async fn grant(app: &App, headers: &HeaderMap) -> R<preview::PreviewGrant> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Unauthorized("a preview token is required".into()))?;
    Ok(preview::authenticate(app, token).await?)
}
