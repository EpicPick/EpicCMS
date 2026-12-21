//! Composition root of the EpicCMS server.
#![forbid(unsafe_code)]

pub mod config;
pub mod seed;

use axum::body::Body;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use config::Config;
use epiccms_application::cache::Cache;
use epiccms_application::{App, AppConfig, AppError};
use epiccms_management::ApiState;
use governor::{DefaultKeyedRateLimiter, Quota};
use metrics_exporter_prometheus::PrometheusHandle;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tower_http::compression::CompressionLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

pub const OPENAPI: &str = include_str!("../../../docs/api/openapi.yaml");

/// Builds the application state from configuration.
pub async fn build_app(cfg: &Config) -> anyhow::Result<App> {
    let db = if std::env::var_os("EPICCMS_RLS").is_some() {
        anyhow::ensure!(
            std::env::var("EPICCMS_RLS").as_deref() == Ok("1")
                && !cfg.auto_migrate
                && !cfg.embedded_worker,
            "EPICCMS_RLS requires value 1, separate migrations and a standalone worker"
        );
        epiccms_persistence::connect_rls(cfg.database_url.parse()?, cfg.db_max_connections).await?
    } else {
        epiccms_persistence::connect(&cfg.database_url, cfg.db_max_connections).await?
    };
    if cfg.auto_migrate {
        epiccms_persistence::migrate(&db).await?;
    }
    let storage = epiccms_storage::Storage::new(&cfg.storage)?;
    let cache = match &cfg.redis_url {
        Some(url) => Cache::connect(url).await,
        None => Cache::disabled(),
    };
    let mut app = App::new(db, storage, cache, cfg.app_config());
    if let Some(path) = std::env::var_os("EPICCMS_FEDERATION_FILE") {
        if !cfg.cookie_secure {
            anyhow::bail!("Federation requires secure cookies")
        }
        app.federation = Arc::new(epiccms_application::federation::Federation::parse(
            &std::fs::read(path)?,
            &cfg.public_url,
        )?);
    }
    if let Some(browser) = &cfg.review_browser {
        app = app.with_review_browser(browser.as_str());
        app.review_no_sandbox = cfg.review_no_sandbox;
    }
    Ok(with_assistant(app, cfg))
}

/// Attaches the assistant providers selected by `EPICCMS_ASSISTANT`.
pub fn with_assistant(app: App, cfg: &Config) -> App {
    use epiccms_application::agent_local::{
        CliChat, CliKind, CliRewrite, CliSettings, SimulatedChat,
    };
    let cli = |kind: CliKind| {
        CliSettings::new(
            kind,
            cfg.assistant_command
                .clone()
                .unwrap_or_else(|| kind.default_command().to_string()),
            cfg.assistant_model.clone(),
            cfg.assistant_mcp_url.clone(),
        )
    };
    match cfg.assistant {
        config::AssistantMode::Off => app,
        config::AssistantMode::Simulated => app
            .with_assistant(Arc::new(epiccms_application::assistant::SimulatedProvider))
            .with_chat(Arc::new(SimulatedChat)),
        config::AssistantMode::ClaudeCode | config::AssistantMode::OpenCode => {
            let kind = if cfg.assistant == config::AssistantMode::ClaudeCode {
                CliKind::ClaudeCode
            } else {
                CliKind::OpenCode
            };
            app.with_assistant(Arc::new(CliRewrite(cli(kind))))
                .with_chat(Arc::new(CliChat(cli(kind))))
        }
    }
}

#[derive(Clone)]
pub struct HttpState {
    pub app: App,
    pub cfg: Arc<Config>,
    pub metrics: Option<PrometheusHandle>,
    limits: Arc<Limits>,
    csp: Arc<RwLock<(Instant, String)>>,
}

struct Limits {
    delivery: DefaultKeyedRateLimiter<String>,
    management: DefaultKeyedRateLimiter<String>,
    mcp: DefaultKeyedRateLimiter<String>,
    login: DefaultKeyedRateLimiter<String>,
    forms: DefaultKeyedRateLimiter<String>,
    experiments: DefaultKeyedRateLimiter<String>,
}

fn nz(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n.max(1)).expect("non zero")
}

impl Limits {
    fn new(cfg: &Config) -> Self {
        Self {
            delivery: DefaultKeyedRateLimiter::keyed(
                Quota::per_second(nz(cfg.rate_delivery_per_sec))
                    .allow_burst(nz(cfg.rate_delivery_per_sec * 4)),
            ),
            management: DefaultKeyedRateLimiter::keyed(
                Quota::per_second(nz(cfg.rate_management_per_sec))
                    .allow_burst(nz(cfg.rate_management_per_sec * 4)),
            ),
            mcp: DefaultKeyedRateLimiter::keyed(
                Quota::per_second(nz(cfg.rate_mcp_per_sec))
                    .allow_burst(nz(cfg.rate_mcp_per_sec * 3)),
            ),
            login: DefaultKeyedRateLimiter::keyed(
                Quota::per_minute(nz(cfg.rate_login_per_min))
                    .allow_burst(nz(cfg.rate_login_per_min)),
            ),
            forms: DefaultKeyedRateLimiter::keyed(Quota::per_minute(nz(10))),
            experiments: DefaultKeyedRateLimiter::keyed(Quota::per_minute(nz(60))),
        }
    }
}

/// sha256 hashes of inline `<script>` blocks of the admin index (for a strict CSP).
fn inline_script_hashes(index_html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = index_html;
    while let Some(start) = rest.find("<script") {
        let after = &rest[start..];
        let Some(open_end) = after.find('>') else {
            break;
        };
        let tag = &after[..open_end];
        let body_start = open_end + 1;
        let Some(close) = after[body_start..].find("</script>") else {
            break;
        };
        let body = &after[body_start..body_start + close];
        if !tag.contains(" src=") && !body.trim().is_empty() {
            use base64::Engine;
            let digest = Sha256::digest(body.as_bytes());
            out.push(format!(
                "'sha256-{}'",
                base64::engine::general_purpose::STANDARD.encode(digest)
            ));
        }
        rest = &after[body_start + close + 9..];
    }
    out
}

pub fn router(app: App, cfg: Arc<Config>, metrics: Option<PrometheusHandle>) -> Router {
    let state = HttpState {
        app: app.clone(),
        cfg: cfg.clone(),
        metrics,
        limits: Arc::new(Limits::new(&cfg)),
        csp: Arc::new(RwLock::new((
            Instant::now() - Duration::from_secs(3600),
            String::new(),
        ))),
    };
    let api_state = ApiState {
        app: app.clone(),
        cookie_secure: cfg.cookie_secure,
        require_https_webhooks: cfg.require_https_webhooks,
        openapi: Arc::new(OPENAPI.to_string()),
    };

    let mcp_service = {
        let app = app.clone();
        let mut mcp_cfg = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_sse_keep_alive(None)
            .with_max_request_body_bytes(2 * 1024 * 1024 + 7 * 1024 * 1024);
        mcp_cfg = if cfg.mcp_allowed_hosts.is_empty() {
            mcp_cfg.disable_allowed_hosts()
        } else {
            mcp_cfg.with_allowed_hosts(cfg.mcp_allowed_hosts.clone())
        };
        StreamableHttpService::new(
            move || Ok(epiccms_mcp::EpicMcp::new(app.clone())),
            Arc::new(LocalSessionManager::default()),
            mcp_cfg,
        )
    };

    // Epic's tool endpoint, called by the CLI on the host with a chat session token.
    let assistant_mcp = {
        let app = app.clone();
        let cfg = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_sse_keep_alive(None)
            .with_max_request_body_bytes(2 * 1024 * 1024)
            .with_allowed_hosts(["localhost", "127.0.0.1", "::1"].map(String::from).to_vec());
        StreamableHttpService::new(
            move || Ok(epiccms_mcp::assistant::AssistantMcp::new(app.clone())),
            Arc::new(LocalSessionManager::default()),
            cfg,
        )
    };

    let admin_index = cfg.admin_dir.join("index.html");
    let admin = ServeDir::new(&cfg.admin_dir).fallback(ServeFile::new(admin_index));

    let mut r = Router::new()
        .route("/health/live", get(live))
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(mcp_metadata),
        )
        .route("/health/ready", get(ready))
        .route("/metrics", get(metrics_endpoint))
        .route("/assistant-review", get(review_page))
        .route("/relecture", get(client_review_page))
        .route("/assistant-review/job", axum::routing::post(review_job))
        .with_state(state.clone())
        .nest("/api/v1", epiccms_management::router(api_state))
        .nest(
            "/delivery/v1",
            epiccms_delivery::delivery_router(app.clone()),
        )
        .nest("/preview/v1", epiccms_delivery::preview_router(app.clone()))
        .nest_service("/mcp", mcp_service)
        .nest_service("/assistant-mcp", assistant_mcp)
        .nest_service(
            "/sdk",
            tower::ServiceBuilder::new()
                .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
                    header::ACCESS_CONTROL_ALLOW_ORIGIN,
                    HeaderValue::from_static("*"),
                ))
                .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=300"),
                ))
                .service(ServeDir::new(&cfg.bridge_dir)),
        )
        .fallback_service(admin);
    r = r
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .layer(middleware::from_fn(problem_request_id))
        .layer(middleware::from_fn(track_metrics))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .layer(PropagateRequestIdLayer::new(HeaderName::from_static(
            "x-request-id",
        )))
        .layer(SetRequestIdLayer::new(
            HeaderName::from_static("x-request-id"),
            MakeRequestUuid,
        ));
    r
}

/// Page opened by the headless browser of Epic's visual review. It carries no data:
/// the script reads a single-use ticket from the URL fragment and fetches its job.
/// Served with the admin's CSP (scripts from this origin, frames to preview origins).
async fn review_page(State(s): State<HttpState>) -> Response {
    if !epiccms_application::agent::review::available(&s.app) {
        return StatusCode::NOT_FOUND.into_response();
    }
    (
        [(header::CACHE_CONTROL, "no-store")],
        axum::response::Html(
            "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>Epic</title>\
<style>html,body{margin:0;height:100%}iframe{border:0;width:100%;height:100%;display:block}</style>\
<script src=\"/review.js\" defer></script></head><body></body></html>",
        ),
    )
        .into_response()
}

/// Page of a client review: the token stays in the address fragment, read by the script.
async fn client_review_page() -> Response {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        axum::response::Html(concat!(
            "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
            "<meta name=\"robots\" content=\"noindex\"><title>Relecture</title><style>",
            "*{box-sizing:border-box}html,body{margin:0;height:100%}body{display:flex;font:15px/1.5 system-ui,sans-serif;color:#1b1a22;background:#f6f5f1}.site{flex:1;min-width:0}.site iframe{border:0;width:100%;height:100%;display:block;background:#fff}epic-site-frame{display:block;height:100%}aside{width:360px;flex:none;overflow:auto;padding:24px;background:#fff;border-left:1px solid #e3e0d8}h1{font-size:20px;line-height:1.3;margin:2px 0}small,.muted,.about{color:#66636f;font-size:13px}form,.decision{display:grid;gap:8px;margin:18px 0}label{font-weight:600}input,textarea{font:inherit;padding:10px 12px;border:1px solid #cbc7bc;border-radius:8px;width:100%}button{font:600 15px/1.2 system-ui,sans-serif;padding:11px 14px;border:1px solid #cbc7bc;border-radius:8px;background:#fff;color:inherit;cursor:pointer}button:disabled{opacity:.5}button:focus-visible,input:focus-visible,textarea:focus-visible{outline:3px solid #a99fff}button[type=submit]{background:#5b4bff;border-color:#5b4bff;color:#fff}.ok{background:#18865a;border-color:#18865a;color:#fff}.link{border:0;padding:0;color:#4a39ec;background:none;font-size:13px}.about{margin:0}.error{color:#c8322f;margin:0}.answer{margin:0;font-weight:600}.approved{color:#18865a}.changes{color:#a76a00}.comments{list-style:none;padding:0;margin:0}.comments li{border-top:1px solid #e3e0d8;padding:12px 0}.comments p{margin:4px 0;white-space:pre-wrap;overflow-wrap:anywhere}.resolved{opacity:.6}.done{color:#18865a;font-size:13px}.solo{margin:20vh auto;max-width:32em;padding:24px}@media(max-width:800px){body{flex-direction:column}.site{flex:none;height:62vh}aside{width:auto;border-left:0;border-top:1px solid #e3e0d8}}",
            "</style><script src=\"/client-review.js\" defer></script></head><body></body></html>",
        )),
    )
        .into_response()
}

/// Exchanges a review ticket (header `x-review-ticket`, single use) for its job.
async fn review_job(State(s): State<HttpState>, headers: axum::http::HeaderMap) -> Response {
    let ticket = headers
        .get("x-review-ticket")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    match s.app.agent.tickets.redeem(ticket) {
        Ok(job) => ([(header::CACHE_CONTROL, "no-store")], Json(job)).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn mcp_metadata(State(s): State<HttpState>) -> Response {
    let Some(o) = &s.app.federation.oauth else {
        return StatusCode::NOT_FOUND.into_response();
    };
    Json(json!({"resource":s.app.url("/mcp"),"authorization_servers":[o.issuer],"bearer_methods_supported":["header"],
        "scopes_supported":epiccms_domain::auth::Scope::ALL.into_iter().filter(|s|*s!=epiccms_domain::auth::Scope::MembersWrite).collect::<Vec<_>>()})).into_response()
}

async fn live() -> Json<serde_json::Value> {
    Json(json!({"status": "ok"}))
}

/// Readiness: database, object storage and (if configured) Redis. No secrets exposed.
async fn ready(State(s): State<HttpState>) -> Response {
    // Keep probes below the container's three-second deadline even during S3 retries.
    async fn probe<E>(check: impl Future<Output = Result<(), E>>) -> bool {
        matches!(
            tokio::time::timeout(Duration::from_secs(2), check).await,
            Ok(Ok(()))
        )
    }
    let (db, storage, cache) = tokio::join!(
        probe(epiccms_persistence::ping(&s.app.db)),
        probe(s.app.storage.health()),
        async {
            if s.app.cache.enabled() {
                Some(probe(s.app.cache.ping()).await)
            } else {
                None
            }
        }
    );
    let ok = db && storage;
    let body = json!({"status": if ok { "ready" } else { "degraded" }, "database": db, "storage": storage, "cache": cache});
    (
        (if ok {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        }),
        Json(body),
    )
        .into_response()
}

async fn metrics_endpoint(State(s): State<HttpState>, headers: axum::http::HeaderMap) -> Response {
    if let Some(expected) = &s.cfg.metrics_token {
        let sent = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or("");
        if !epiccms_application::security::constant_time_eq(sent.as_bytes(), expected.as_bytes()) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
    }
    match &s.metrics {
        Some(h) => (
            [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
            h.render(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn client_ip(req: &Request) -> String {
    req.headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_string())
        .or_else(|| {
            req.extensions()
                .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                .map(|c| c.0.ip().to_string())
        })
        .unwrap_or_else(|| "local".into())
}

fn rate_key(req: &Request) -> String {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(|t| {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD_NO_PAD
                .encode(&Sha256::digest(t.as_bytes())[..12])
        });
    token.unwrap_or_else(|| format!("ip:{}", client_ip(req)))
}

fn problem(status: StatusCode, code: &str, detail: &str) -> Response {
    let body = json!({"type": format!("https://epiccms.dev/problems/{code}"), "title": code.replace('-', " "), "status": status.as_u16(), "detail": detail});
    let mut res = (status, Json(body)).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/problem+json"),
    );
    res
}

/// Rate limits, MCP authentication pre-check and security headers.
async fn guard(State(s): State<HttpState>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let key = rate_key(&req);
    let limited = if path.starts_with("/delivery/") && path.contains("/experiments/") {
        s.limits
            .experiments
            .check_key(&format!("ab:{}", client_ip(&req)))
            .is_err()
    } else if req.method() == axum::http::Method::POST && path.starts_with("/delivery/") {
        s.limits
            .forms
            .check_key(&format!("form:{}", client_ip(&req)))
            .is_err()
    } else if path.starts_with("/delivery/") || path.starts_with("/preview/") {
        s.limits.delivery.check_key(&key).is_err()
    } else if path.starts_with("/mcp") {
        s.limits.mcp.check_key(&key).is_err()
    } else if path == "/api/v1/auth/login" || path.starts_with("/api/v1/auth/oidc/") {
        s.limits
            .login
            .check_key(&format!("login:{}", client_ip(&req)))
            .is_err()
    } else if path.starts_with("/api/") {
        s.limits.management.check_key(&key).is_err()
    } else {
        false
    };
    if limited {
        let mut res = problem(
            StatusCode::TOO_MANY_REQUESTS,
            "rate-limited",
            "too many requests",
        );
        res.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        return res;
    }
    if path.starts_with("/mcp") && req.method() != Method::OPTIONS {
        let token = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::to_string);
        let principal = match token {
            Some(t) => epiccms_application::federation::authenticate_mcp(&s.app, &t)
                .await
                .ok(),
            None => None,
        };
        if let Some(actor) = principal {
            req.extensions_mut().insert(actor);
        } else {
            let mut res = problem(
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "a valid MCP bearer token is required",
            );
            res.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                if s.app.federation.oauth.is_some() {
                    HeaderValue::from_str(&format!(
                        "Bearer resource_metadata=\"{}\"",
                        s.app.url("/.well-known/oauth-protected-resource/mcp")
                    ))
                    .expect("validated origin")
                } else {
                    HeaderValue::from_static("Bearer realm=\"epiccms-mcp\"")
                },
            );
            return res;
        }
    }
    let is_admin_page = !(path.starts_with("/api/")
        || path.starts_with("/delivery/")
        || path.starts_with("/preview/")
        || path.starts_with("/mcp")
        || path.starts_with("/health")
        || path == "/metrics"
        || path.starts_with("/sdk/"));
    let mut res = epiccms_persistence::request_scope(next.run(req)).await;
    let h = res.headers_mut();
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    if is_admin_page {
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        if let Ok(v) = HeaderValue::from_str(&admin_csp(&s).await) {
            h.insert(header::CONTENT_SECURITY_POLICY, v);
        }
    }
    res
}

/// Strict CSP for the admin. `frame-src` lists the preview origins of every space
/// (refreshed every 30 s); inline scripts are allowed by hash only.
async fn admin_csp(s: &HttpState) -> String {
    {
        let guard = s.csp.read().expect("csp lock");
        if guard.0.elapsed() < Duration::from_secs(30) && !guard.1.is_empty() {
            return guard.1.clone();
        }
    }
    let origins: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT unnest(preview_origins) FROM spaces WHERE archived_at IS NULL",
    )
    .fetch_all(&s.app.db)
    .await
    .unwrap_or_default();
    // Product thumbnails come from the shop declared for preview.
    let images = origins.join(" ");
    let frames = if origins.is_empty() {
        "'none'".to_string()
    } else {
        images.clone()
    };
    let scripts = std::iter::once("'self'".to_string())
        .chain(["'wasm-unsafe-eval'".to_string()])
        .chain(inline_script_hashes(
            &std::fs::read_to_string(s.cfg.admin_dir.join("index.html")).unwrap_or_default(),
        ))
        .collect::<Vec<_>>()
        .join(" ");
    let csp = format!(
        "default-src 'self'; script-src {scripts}; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: {images}; connect-src 'self'; frame-src {frames}; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'"
    );
    *s.csp.write().expect("csp lock") = (Instant::now(), csp.clone());
    csp
}

/// Adds the request id to Problem Details bodies produced by handlers.
async fn problem_request_id(req: Request, next: Next) -> Response {
    let rid = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let res = next.run(req).await;
    let is_problem = res
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"application/problem+json"));
    if !is_problem || rid.is_none() {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 1024 * 1024).await else {
        return Response::from_parts(parts, Body::empty());
    };
    let mut v: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
    if let Some(o) = v.as_object_mut()
        && !o.contains_key("requestId")
    {
        o.insert("requestId".into(), json!(rid));
    }
    let out = serde_json::to_vec(&v).unwrap_or_default();
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(out))
}

async fn track_metrics(req: Request, next: Next) -> Response {
    let start = Instant::now();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(|m| m.as_str().to_string())
        .unwrap_or_else(|| {
            let p = req.uri().path();
            ["/api/v1", "/delivery/v1", "/preview/v1", "/mcp", "/health"]
                .iter()
                .find(|x| p.starts_with(*x))
                .map(|x| x.to_string())
                .unwrap_or_else(|| "/admin".into())
        });
    let method = req.method().to_string();
    let res = next.run(req).await;
    let status = res.status().as_u16().to_string();
    metrics::counter!("epiccms_http_requests_total", "route" => route.clone(), "method" => method.clone(), "status" => status).increment(1);
    metrics::histogram!("epiccms_http_request_duration_seconds", "route" => route, "method" => method).record(start.elapsed().as_secs_f64());
    res
}

/// Maps configuration errors for the CLI.
pub fn app_error(e: AppError) -> anyhow::Error {
    anyhow::anyhow!("{e}: {:?}", e.problem(None).detail)
}

pub fn default_admin_dir() -> PathBuf {
    PathBuf::from("crates/admin/dist")
}

pub fn test_app_config() -> AppConfig {
    AppConfig::for_tests()
}
