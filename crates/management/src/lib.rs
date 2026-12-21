//! Management API (`/api/v1`). Thin HTTP adapter over `epiccms-application`: every handler
//! authenticates, resolves the space, and calls the same use case as the MCP server.
#![forbid(unsafe_code)]

pub mod extract;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use epiccms_application::{
    self as appl, ApiError, App, AppError, approvals, assets, audit, contents, exchange, folders,
    preview, schemas, spaces, webhooks,
};
use epiccms_shared_contracts::*;
use extract::{Auth, SESSION_COOKIE, if_match};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub struct ApiState {
    pub app: App,
    pub cookie_secure: bool,
    pub require_https_webhooks: bool,
    pub openapi: Arc<String>,
}

type R<T> = Result<T, ApiError>;

fn created<T: serde::Serialize>(v: T) -> Response {
    (StatusCode::CREATED, Json(v)).into_response()
}

fn no_content() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

pub fn router(state: ApiState) -> Router {
    let max_upload = state.app.config.max_upload_bytes as usize;
    Router::new()
        .route("/openapi.yaml", get(openapi))
        .route("/auth/login", post(login))
        .route("/auth/providers", get(providers))
        .route("/auth/oidc/start", get(oidc_start))
        .route("/auth/oidc/callback", post(oidc_callback))
        .route("/auth/logout", post(logout))
        .route("/auth/session", get(session))
        .route("/auth/password", post(change_password))
        .route("/users", post(create_user))
        .route("/spaces", get(list_spaces).post(create_space))
        .route("/project-templates", get(project_templates))
        .route("/project-templates/{key}/create", post(start_project))
        .route("/spaces/{space}", get(get_space).patch(update_space))
        .route("/spaces/{space}/notifications", get(notifications))
        .route(
            "/spaces/{space}/notifications/{id}/read",
            post(read_notification),
        )
        .route(
            "/spaces/{space}/contents/{id}/discussion",
            get(discussion).post(post_discussion),
        )
        .route(
            "/spaces/{space}/templates",
            get(list_templates).post(create_template),
        )
        .route("/spaces/{space}/templates/{key}", delete(delete_template))
        .route(
            "/spaces/{space}/saved-blocks",
            get(list_saved_blocks).post(create_saved_block),
        )
        .route(
            "/spaces/{space}/saved-blocks/{id}",
            delete(delete_saved_block),
        )
        .route(
            "/spaces/{space}/saved-blocks/{id}/usages",
            get(saved_block_usages),
        )
        .route(
            "/spaces/{space}/campaigns",
            get(list_campaigns).post(create_campaign),
        )
        .route(
            "/spaces/{space}/campaigns/{id}",
            patch(update_campaign).delete(delete_campaign),
        )
        .route(
            "/spaces/{space}/campaigns/{id}/items",
            put(put_campaign_item),
        )
        .route(
            "/spaces/{space}/campaigns/{id}/items/{content}",
            delete(remove_campaign_item),
        )
        .route(
            "/spaces/{space}/campaigns/{id}/schedule",
            post(schedule_campaign),
        )
        .route(
            "/spaces/{space}/campaigns/{id}/publish",
            post(publish_campaign),
        )
        .route(
            "/spaces/{space}/campaigns/{id}/confirm",
            post(confirm_campaign),
        )
        .route("/spaces/{space}/campaigns/{id}/stop", post(stop_campaign))
        .route(
            "/spaces/{space}/campaigns/{id}/reviews",
            get(group_reviews).post(create_group_review),
        )
        .route(
            "/spaces/{space}/campaigns/{id}/reviews/{group}",
            delete(revoke_group_review),
        )
        .route("/spaces/{space}/forms", get(list_forms))
        .route("/spaces/{space}/forms/submissions", get(list_submissions))
        .route(
            "/spaces/{space}/forms/submissions/{id}",
            patch(read_submission).delete(delete_submission),
        )
        .route("/spaces/{space}/forms/{id}/export", get(export_form))
        .route(
            "/spaces/{space}/contents/{id}/reviews",
            get(list_reviews).post(create_review),
        )
        .route(
            "/spaces/{space}/contents/{id}/reviews/{link}",
            delete(revoke_review),
        )
        .route(
            "/spaces/{space}/contents/{id}/reviews/comments/{comment}",
            patch(resolve_comment),
        )
        .route("/client-review", post(open_review))
        .route("/client-review/comments", post(client_comment))
        .route("/client-review/decision", post(client_decision))
        .route("/spaces/{space}/contents/{id}/checks", get(content_checks))
        .route("/spaces/{space}/experiments", get(list_experiments))
        .route(
            "/spaces/{space}/experiments/{id}",
            put(save_experiment).delete(delete_experiment),
        )
        .route("/spaces/{space}/template", put(mark_template))
        .route("/spaces/{space}/duplicate", post(duplicate_space))
        .route("/spaces/{space}/dashboard", get(dashboard))
        .route(
            "/spaces/{space}/members",
            get(list_members).post(upsert_member),
        )
        .route("/spaces/{space}/members/{user}", delete(remove_member))
        .route("/spaces/{space}/search", get(global_search))
        .route("/spaces/{space}/roles", get(list_roles).post(save_role))
        .route("/spaces/{space}/roles/{id}", delete(delete_role))
        .route(
            "/spaces/{space}/tokens",
            get(list_tokens).post(create_token),
        )
        .route("/spaces/{space}/tokens/{id}", delete(revoke_token))
        .route(
            "/spaces/{space}/components",
            get(list_components).post(create_component),
        )
        .route(
            "/spaces/{space}/components/{key}",
            get(get_component).patch(organize_component),
        )
        .route("/spaces/{space}/typescript", get(typescript_types))
        .route("/spaces/{space}/kits", get(list_kits))
        .route("/spaces/{space}/kits/{kit}/install", post(install_kit))
        .route(
            "/spaces/{space}/components/{key}/versions",
            get(component_versions).post(new_component_version),
        )
        .route(
            "/spaces/{space}/components/{key}/migrate",
            post(migrate_component),
        )
        .route(
            "/spaces/{space}/folders",
            get(list_folders).post(create_folder),
        )
        .route(
            "/spaces/{space}/folders/{id}",
            patch(update_folder).delete(delete_folder),
        )
        .route(
            "/spaces/{space}/contents",
            get(search_contents).post(create_content),
        )
        .route(
            "/spaces/{space}/contents/{id}",
            get(get_content).patch(update_content),
        )
        .route(
            "/spaces/{space}/contents/{id}/revisions",
            get(list_revisions).post(save_revision),
        )
        .route(
            "/spaces/{space}/contents/{id}/revisions/{n}",
            get(get_revision),
        )
        .route(
            "/spaces/{space}/contents/{id}/compare",
            get(compare_revisions),
        )
        .route("/spaces/{space}/contents/{id}/publish", post(publish))
        .route("/spaces/{space}/assistant", get(assistant_status))
        .route("/spaces/{space}/assistant/chat", post(assistant_chat))
        .route(
            "/spaces/{space}/assistant/streams/{stream}",
            get(assistant_stream),
        )
        .route(
            "/spaces/{space}/commerce",
            get(get_commerce).put(put_commerce).delete(delete_commerce),
        )
        .route("/spaces/{space}/commerce/products", get(commerce_products))
        .route(
            "/spaces/{space}/commerce/categories",
            get(commerce_categories),
        )
        .route(
            "/spaces/{space}/assistant/consent",
            put(give_assistant_consent).delete(withdraw_assistant_consent),
        )
        .route(
            "/spaces/{space}/assistant/plans/{plan}",
            delete(discard_assistant_plan),
        )
        .route(
            "/spaces/{space}/assistant/plans/{plan}/apply",
            post(apply_assistant_plan),
        )
        .route(
            "/spaces/{space}/contents/{id}/assistant/translate",
            post(assistant_translate),
        )
        .route(
            "/spaces/{space}/contents/{id}/assistant/seo",
            post(assistant_seo),
        )
        .route(
            "/spaces/{space}/contents/{id}/assistant/rewrite",
            post(assistant_rewrite),
        )
        .route(
            "/spaces/{space}/workflow",
            get(get_workflow).post(configure_workflow),
        )
        .route(
            "/spaces/{space}/contents/{id}/transitions",
            post(transition),
        )
        .route(
            "/spaces/{space}/contents/{id}/schedule",
            get(schedule).post(schedule_publish),
        )
        .route(
            "/spaces/{space}/contents/{id}/schedule/{job}",
            delete(cancel_schedule),
        )
        .route("/spaces/{space}/contents/{id}/unpublish", post(unpublish))
        .route("/spaces/{space}/contents/{id}/restore", post(restore))
        .route(
            "/spaces/{space}/contents/{id}/translations",
            post(create_translation),
        )
        .route(
            "/spaces/{space}/contents/{id}/validate",
            post(validate_content),
        )
        .route("/spaces/{space}/assets", get(list_assets))
        .route("/spaces/{space}/assets/uploads", post(prepare_upload))
        .route(
            "/spaces/{space}/assets/{id}",
            get(get_asset).patch(update_asset).delete(delete_asset),
        )
        .route(
            "/spaces/{space}/assets/{id}/content",
            put(upload_asset)
                .layer(DefaultBodyLimit::max(max_upload))
                .get(asset_content),
        )
        .route(
            "/spaces/{space}/assets/{id}/complete",
            post(complete_upload),
        )
        .route("/spaces/{space}/assets/{id}/usage", get(asset_usage))
        .route(
            "/spaces/{space}/asset-folders",
            get(asset_folders).post(create_asset_folder),
        )
        .route(
            "/spaces/{space}/preview-sessions",
            post(create_preview_session),
        )
        .route(
            "/spaces/{space}/webhooks",
            get(list_webhooks).post(create_webhook),
        )
        .route(
            "/spaces/{space}/webhooks/{id}",
            patch(update_webhook).delete(delete_webhook),
        )
        .route("/spaces/{space}/webhooks/{id}/rotate", post(rotate_webhook))
        .route(
            "/spaces/{space}/webhooks/{id}/deliveries",
            get(webhook_deliveries),
        )
        .route(
            "/spaces/{space}/webhook-deliveries/{id}/retry",
            post(retry_delivery),
        )
        .route("/spaces/{space}/audit", get(list_audit))
        .route(
            "/spaces/{space}/publication-requests",
            get(list_requests).post(create_request),
        )
        .route(
            "/spaces/{space}/publication-requests/{id}/decision",
            post(decide_request),
        )
        .route(
            "/spaces/{space}/redirects",
            get(list_redirects).post(create_redirect),
        )
        .route("/spaces/{space}/redirects/{id}", delete(delete_redirect))
        .route("/spaces/{space}/export", get(export))
        .route(
            "/spaces/{space}/import",
            post(import).layer(DefaultBodyLimit::max(200 * 1024 * 1024)),
        )
        .route(
            "/spaces/{space}/import/storyblok",
            post(import_storyblok).layer(DefaultBodyLimit::max(200 * 1024 * 1024)),
        )
        .route(
            "/spaces/{space}/import/storyblok/remote",
            post(import_storyblok_remote).layer(DefaultBodyLimit::max(8192)),
        )
        .with_state(state)
}

async fn openapi(State(s): State<ApiState>) -> Response {
    (
        [(header::CONTENT_TYPE, "application/yaml")],
        s.openapi.as_str().to_string(),
    )
        .into_response()
}

// ---------------------------------------------------------------- auth

fn session_cookie(value: &str, max_age: i64, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}"
    ))
    .expect("valid cookie")
}

async fn providers(State(s): State<ApiState>) -> Json<serde_json::Value> {
    Json(
        serde_json::json!({"oidc":s.app.federation.oidc.is_some(),"mcpOAuth":s.app.federation.oauth.is_some()}),
    )
}

async fn oidc_start(State(s): State<ApiState>) -> R<Response> {
    let (url, browser) = appl::federation::start(&s.app).await?;
    let mut res = axum::response::Redirect::to(&url).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "__Host-epiccms_oidc={browser}; Path=/; Max-Age=300; HttpOnly; Secure; SameSite=None"
        ))
        .expect("base64url cookie"),
    );
    Ok(res)
}

#[derive(Deserialize)]
struct CallbackForm {
    code: String,
    state: String,
}

async fn oidc_callback(
    State(s): State<ApiState>,
    headers: HeaderMap,
    axum::Form(form): axum::Form<CallbackForm>,
) -> R<Response> {
    let browser = extract::cookie(&headers, "__Host-epiccms_oidc").unwrap_or_default();
    let out = appl::federation::finish(&s.app, &browser, &form.state, &form.code).await?;
    let mut response = axum::response::Redirect::to("/").into_response();
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.append(
        header::SET_COOKIE,
        session_cookie(
            &out.session_token,
            (out.expires_at - time::OffsetDateTime::now_utc()).whole_seconds(),
            true,
        ),
    );
    headers.append(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "__Host-epiccms_oidc=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=None",
        ),
    );
    Ok(response)
}

async fn login(
    State(s): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> R<Response> {
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(',').next().unwrap_or("").trim().to_string());
    let out = appl::auth::login(&s.app, &req.email, &req.password, ua, ip.as_deref()).await?;
    let max_age = (out.expires_at - time::OffsetDateTime::now_utc())
        .whole_seconds()
        .max(0);
    let info = appl::auth::session_info(&s.app, &out.actor, &out.csrf_token).await?;
    let mut res = Json(info).into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        session_cookie(&out.session_token, max_age, s.cookie_secure),
    );
    Ok(res)
}

async fn logout(State(s): State<ApiState>, auth: Auth) -> R<Response> {
    if let Some(p) = &auth.session {
        appl::auth::logout(&s.app, p).await?;
    }
    let mut res = no_content();
    res.headers_mut()
        .insert(header::SET_COOKIE, session_cookie("", 0, s.cookie_secure));
    Ok(res)
}

async fn session(State(s): State<ApiState>, auth: Auth) -> R<Json<SessionInfo>> {
    let csrf = auth
        .session
        .as_ref()
        .map(|p| p.csrf_token.clone())
        .ok_or_else(|| AppError::forbidden("session required"))?;
    Ok(Json(
        appl::auth::session_info(&s.app, &auth.actor, &csrf).await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PasswordChange {
    current_password: String,
    new_password: String,
}

async fn change_password(
    State(s): State<ApiState>,
    auth: Auth,
    Json(req): Json<PasswordChange>,
) -> R<Response> {
    appl::auth::change_password(
        &s.app,
        &auth.actor,
        &req.current_password,
        &req.new_password,
    )
    .await?;
    Ok(no_content())
}

async fn create_user(
    State(s): State<ApiState>,
    auth: Auth,
    Json(req): Json<CreateUserRequest>,
) -> R<Response> {
    Ok(created(
        appl::auth::create_user(&s.app, &auth.actor, req).await?,
    ))
}

// ---------------------------------------------------------------- spaces

async fn project_templates(auth: Auth) -> R<Json<Vec<ProjectTemplate>>> {
    Ok(Json(appl::projects::catalog(&auth.actor)?))
}

async fn start_project(
    State(s): State<ApiState>,
    auth: Auth,
    Path(key): Path<String>,
    Json(req): Json<CreateSpaceRequest>,
) -> R<Response> {
    Ok(created(
        appl::projects::start(&s.app, &auth.actor, &key, req).await?,
    ))
}

async fn list_spaces(State(s): State<ApiState>, auth: Auth) -> R<Json<Vec<SpaceDto>>> {
    Ok(Json(spaces::list(&s.app, &auth.actor).await?))
}

async fn create_space(
    State(s): State<ApiState>,
    auth: Auth,
    Json(req): Json<CreateSpaceRequest>,
) -> R<Response> {
    Ok(created(spaces::create(&s.app, &auth.actor, req).await?))
}

async fn get_space(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<SpaceDto>> {
    Ok(Json(spaces::get(&s.app, &auth.actor, &space).await?))
}

async fn update_space(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<UpdateSpaceRequest>,
) -> R<Json<SpaceDto>> {
    Ok(Json(
        spaces::update(&s.app, &auth.actor, &space, req).await?,
    ))
}

async fn dashboard(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<DashboardDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(spaces::dashboard(&s.app, &access).await?))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}
async fn global_search(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<SearchQuery>,
) -> R<Json<Vec<SearchHit>>> {
    Ok(Json(
        spaces::search(&s.app, &auth.actor, &space, &q.q).await?,
    ))
}

async fn list_roles(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<CustomRoleDto>>> {
    Ok(Json(spaces::roles(&s.app, &auth.actor, &space).await?))
}
async fn save_role(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CustomRoleDto>,
) -> R<Json<CustomRoleDto>> {
    Ok(Json(
        spaces::save_role(&s.app, &auth.actor, &space, req).await?,
    ))
}
async fn delete_role(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    spaces::delete_role(&s.app, &auth.actor, &space, id).await?;
    Ok(no_content())
}

async fn list_members(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<MemberDto>>> {
    Ok(Json(spaces::members(&s.app, &auth.actor, &space).await?))
}

async fn upsert_member(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<UpsertMemberRequest>,
) -> R<Json<MemberDto>> {
    Ok(Json(
        spaces::upsert_member(&s.app, &auth.actor, &space, req).await?,
    ))
}

async fn remove_member(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, user)): Path<(String, Uuid)>,
) -> R<Response> {
    spaces::remove_member(&s.app, &auth.actor, &space, user).await?;
    Ok(no_content())
}

async fn list_tokens(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<TokenDto>>> {
    Ok(Json(spaces::tokens(&s.app, &auth.actor, &space).await?))
}

async fn create_token(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreateTokenRequest>,
) -> R<Response> {
    Ok(created(
        spaces::create_token(&s.app, &auth.actor, &space, req).await?,
    ))
}

async fn revoke_token(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    spaces::revoke_token(&s.app, &auth.actor, &space, id).await?;
    Ok(no_content())
}

// ---------------------------------------------------------------- components

async fn list_components(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<ComponentDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(schemas::list(&s.app, &access).await?))
}

async fn typescript_types(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let body = schemas::typescript(&s.app, &access).await?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "text/plain; charset=utf-8".to_string(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"epiccms-{}.ts\"", access.space.slug),
            ),
        ],
        body,
    )
        .into_response())
}

async fn create_component(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreateComponentRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        schemas::create(&s.app, &auth.actor, &access, req).await?,
    ))
}

async fn get_component(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, key)): Path<(String, String)>,
) -> R<Json<ComponentDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(schemas::get(&s.app, &access, &key).await?))
}

async fn organize_component(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, key)): Path<(String, String)>,
    Json(req): Json<OrganizeComponentRequest>,
) -> R<Json<ComponentDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        schemas::organize(&s.app, &auth.actor, &access, &key, req).await?,
    ))
}

async fn list_templates(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<TemplateDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::templates::list(&s.app, &access).await?))
}
async fn create_template(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreateTemplateRequest>,
) -> R<Json<TemplateDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::templates::create(&s.app, &auth.actor, &access, req).await?,
    ))
}
async fn delete_template(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, key)): Path<(String, String)>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::templates::delete(&s.app, &auth.actor, &access, &key).await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(serde::Deserialize)]
struct SavedBlocksQuery {
    locale: Option<String>,
}
async fn list_saved_blocks(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<SavedBlocksQuery>,
) -> R<Json<Vec<SavedBlockDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::saved::list(&s.app, &access, q.locale.as_deref()).await?,
    ))
}
async fn create_saved_block(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreateSavedBlockRequest>,
) -> R<Json<SavedBlockDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::saved::create(&s.app, &auth.actor, &access, req).await?,
    ))
}
async fn delete_saved_block(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::saved::delete(&s.app, &auth.actor, &access, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn saved_block_usages(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<Vec<SavedBlockUsage>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::saved::usages(&s.app, &access, id).await?))
}
async fn list_campaigns(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<CampaignsDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::campaigns::list(&s.app, &access).await?))
}
async fn create_campaign(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<SaveCampaignRequest>,
) -> R<Json<CampaignDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::campaigns::create(&s.app, &auth.actor, &access, req).await?,
    ))
}
async fn update_campaign(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<SaveCampaignRequest>,
) -> R<Json<CampaignDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::campaigns::update(&s.app, &auth.actor, &access, id, req).await?,
    ))
}
async fn delete_campaign(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::campaigns::delete(&s.app, &auth.actor, &access, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn put_campaign_item(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<CampaignItemRequest>,
) -> R<Json<CampaignDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::campaigns::put_item(&s.app, &auth.actor, &access, id, req).await?,
    ))
}
async fn remove_campaign_item(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id, content)): Path<(String, Uuid, Uuid)>,
    Query(q): Query<SavedBlocksQuery>,
) -> R<Json<CampaignDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::campaigns::remove_item(
            &s.app,
            &auth.actor,
            &access,
            id,
            content,
            q.locale.as_deref(),
        )
        .await?,
    ))
}
async fn schedule_campaign(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<CampaignDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::campaigns::schedule(&s.app, &auth.actor, &access, id, false).await?,
    ))
}
async fn publish_campaign(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<CampaignDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::campaigns::schedule(&s.app, &auth.actor, &access, id, true).await?,
    ))
}
async fn confirm_campaign(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<ConfirmCampaignRequest>,
) -> R<Json<CampaignDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::campaigns::confirm(&s.app, &auth.actor, &access, id, req).await?,
    ))
}
async fn stop_campaign(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<CampaignDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::campaigns::stop(&s.app, &auth.actor, &access, id).await?,
    ))
}
async fn list_forms(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<FormDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::forms::forms(&s.app, &access).await?))
}
#[derive(serde::Deserialize)]
struct SubmissionsQuery {
    form: Option<Uuid>,
    cursor: Option<String>,
    limit: Option<i64>,
}
async fn list_submissions(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<SubmissionsQuery>,
) -> R<Json<Page<SubmissionDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::forms::submissions(&s.app, &access, q.form, q.cursor.as_deref(), q.limit).await?,
    ))
}
#[derive(serde::Deserialize)]
struct ReadSubmission {
    read: bool,
}
async fn read_submission(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<ReadSubmission>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::forms::set_read(&s.app, &access, id, req.read).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn delete_submission(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::forms::delete(&s.app, &auth.actor, &access, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn export_form(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let csv = appl::forms::export(&s.app, &auth.actor, &access, id).await?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"reponses.csv\"",
            ),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    )
        .into_response())
}
async fn list_experiments(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<ExperimentDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::experiments::list(&s.app, &access).await?))
}
async fn save_experiment(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<SaveExperimentRequest>,
) -> R<Json<ExperimentDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::experiments::save(&s.app, &auth.actor, &access, id, req).await?,
    ))
}
async fn delete_experiment(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::experiments::delete(&s.app, &auth.actor, &access, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn content_checks(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<SavedBlocksQuery>,
) -> R<Json<Vec<CheckDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::checks::report(&s.app, &access, id, q.locale.as_deref()).await?,
    ))
}
async fn list_reviews(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<SavedBlocksQuery>,
) -> R<Json<Vec<ReviewLinkDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::reviews::list(&s.app, &access, id, q.locale.as_deref()).await?,
    ))
}
async fn create_review(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<CreateReviewLinkRequest>,
) -> R<Json<ReviewLinkDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::reviews::create(&s.app, &auth.actor, &access, id, req).await?,
    ))
}
async fn revoke_review(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id, link)): Path<(String, Uuid, Uuid)>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::reviews::revoke(&s.app, &auth.actor, &access, id, link).await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(serde::Deserialize)]
struct ResolveComment {
    resolved: bool,
}
async fn resolve_comment(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id, comment)): Path<(String, Uuid, Uuid)>,
    Json(req): Json<ResolveComment>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::reviews::resolve(&s.app, &access, id, comment, req.resolved).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The client has no account: the secret of the link is the only credential.
fn review_token(headers: &axum::http::HeaderMap) -> &str {
    headers
        .get("x-review-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}
async fn group_reviews(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<Vec<CampaignReview>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::reviews::groups(&s.app, &access, id).await?))
}
async fn create_group_review(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<CreateReviewLinkRequest>,
) -> R<Json<ReviewLinkDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::reviews::create_group(&s.app, &auth.actor, &access, id, req).await?,
    ))
}
async fn revoke_group_review(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id, group)): Path<(String, Uuid, Uuid)>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::reviews::revoke_group(&s.app, &auth.actor, &access, id, group).await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct ReviewQuery {
    page: Option<Uuid>,
}
async fn open_review(
    Query(q): Query<ReviewQuery>,
    State(s): State<ApiState>,
    headers: axum::http::HeaderMap,
) -> R<Json<ClientReviewDto>> {
    Ok(Json(
        appl::reviews::open(&s.app, review_token(&headers), q.page).await?,
    ))
}
async fn client_comment(
    Query(q): Query<ReviewQuery>,
    State(s): State<ApiState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<ClientCommentRequest>,
) -> R<Json<ReviewCommentDto>> {
    Ok(Json(
        appl::reviews::comment(&s.app, review_token(&headers), req, q.page).await?,
    ))
}
async fn client_decision(
    Query(q): Query<ReviewQuery>,
    State(s): State<ApiState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<ClientDecisionRequest>,
) -> R<Json<ReviewDecision>> {
    Ok(Json(
        appl::reviews::decide(&s.app, review_token(&headers), req, q.page).await?,
    ))
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarkTemplate {
    is_template: bool,
}
async fn mark_template(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<MarkTemplate>,
) -> R<Json<SpaceDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::projects::mark(&s.app, &auth.actor, &access, req.is_template).await?,
    ))
}
async fn duplicate_space(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<DuplicateSpaceRequest>,
) -> R<Json<DuplicateSpaceResult>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::projects::duplicate(&s.app, &auth.actor, &access, req).await?,
    ))
}

async fn list_kits(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<KitDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::kits::list(&s.app, &access).await?))
}

async fn install_kit(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, kit)): Path<(String, String)>,
) -> R<Json<KitInstallResult>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::kits::install(&s.app, &auth.actor, &access, &kit).await?,
    ))
}

async fn component_versions(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, key)): Path<(String, String)>,
) -> R<Json<Vec<ComponentVersionDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(schemas::versions(&s.app, &access, &key).await?))
}

async fn new_component_version(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, key)): Path<(String, String)>,
    Json(req): Json<NewVersionRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let res = schemas::new_version(&s.app, &auth.actor, &access, &key, req).await?;
    Ok(if res.version.is_some() {
        created(res)
    } else {
        Json(res).into_response()
    })
}

async fn migrate_component(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, key)): Path<(String, String)>,
    Json(req): Json<MigrateComponentRequest>,
) -> R<Json<MigrationReport>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        schemas::migrate(&s.app, &auth.actor, &access, &key, req).await?,
    ))
}

// ---------------------------------------------------------------- folders

async fn list_folders(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<FolderDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(folders::list(&s.app, &access).await?))
}

async fn create_folder(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreateFolderRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        folders::create(&s.app, &auth.actor, &access, req).await?,
    ))
}

async fn update_folder(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<UpdateFolderRequest>,
) -> R<Json<FolderDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        folders::update(&s.app, &auth.actor, &access, id, req).await?,
    ))
}

async fn delete_folder(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    folders::delete(&s.app, &auth.actor, &access, id).await?;
    Ok(no_content())
}

// ---------------------------------------------------------------- contents

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ContentListQuery {
    locale: Option<String>,
    folder: Option<Uuid>,
    #[serde(rename = "type")]
    content_type: Option<String>,
    q: Option<String>,
    status: Option<String>,
    path: Option<String>,
    #[serde(default)]
    archived: bool,
    cursor: Option<String>,
    limit: Option<i64>,
}

async fn search_contents(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<ContentListQuery>,
) -> R<Json<Page<ContentSummaryDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        contents::search(
            &s.app,
            &access,
            contents::ContentQuery {
                locale: q.locale,
                folder_id: q.folder,
                content_type: q.content_type,
                query: q.q,
                status: q.status,
                path_prefix: q.path,
                include_archived: q.archived,
                cursor: q.cursor,
                limit: q.limit,
            },
        )
        .await?,
    ))
}

async fn create_content(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreateContentRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let dto = contents::create(&s.app, &auth.actor, &access, req).await?;
    let mut res = created(&dto);
    res.headers_mut().insert(header::ETAG, etag(dto.version));
    Ok(res)
}

#[derive(Deserialize, Default)]
struct LocaleQuery {
    locale: Option<String>,
    #[serde(rename = "campaignId")]
    campaign: Option<Uuid>,
}

fn etag(version: i32) -> HeaderValue {
    HeaderValue::from_str(&format!("\"{version}\"")).expect("valid etag")
}

async fn get_content(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<LocaleQuery>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let dto = contents::get_head(&s.app, &access, id, q.locale.as_deref(), q.campaign).await?;
    let mut res = Json(&dto).into_response();
    res.headers_mut().insert(header::ETAG, etag(dto.version));
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(res)
}

async fn update_content(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<UpdateContentRequest>,
) -> R<Json<ContentDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        contents::update_meta(&s.app, &auth.actor, &access, id, req).await?,
    ))
}

async fn list_revisions(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<LocaleQuery>,
) -> R<Json<Vec<RevisionSummaryDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        contents::revisions(&s.app, &access, id, q.locale.as_deref()).await?,
    ))
}

/// Maps a version conflict to 412 when the client used `If-Match`.
fn precondition(e: AppError, used_if_match: bool) -> AppError {
    match e {
        AppError::Conflict {
            message,
            current_version,
        } if used_if_match && current_version.is_some() => AppError::PreconditionFailed {
            message,
            current_version,
        },
        other => other,
    }
}

async fn save_revision(
    State(s): State<ApiState>,
    auth: Auth,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<LocaleQuery>,
    Json(mut req): Json<SaveRevisionRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let im = if_match(&headers);
    if req.expected_version.is_none() {
        req.expected_version = im;
    }
    if req.idempotency_key.is_none() {
        req.idempotency_key = headers
            .get("idempotency-key")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
    }
    let res = contents::save_head(&s.app, &auth.actor, &access, id, req, q.campaign)
        .await
        .map_err(|e| precondition(e, im.is_some()))?;
    let status = if res.revision_id.is_some() {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    let mut r = (status, Json(&res)).into_response();
    r.headers_mut().insert(header::ETAG, etag(res.version));
    Ok(r)
}

#[derive(Deserialize)]
struct RevPath {
    space: String,
    id: Uuid,
    n: i32,
}

async fn get_revision(
    State(s): State<ApiState>,
    auth: Auth,
    Path(p): Path<RevPath>,
    Query(q): Query<LocaleQuery>,
) -> R<Json<RevisionDto>> {
    let access = s.app.access(&auth.actor, &p.space).await?;
    Ok(Json(
        contents::revision(&s.app, &access, p.id, q.locale.as_deref(), p.n).await?,
    ))
}

#[derive(Deserialize)]
struct CompareQuery {
    locale: Option<String>,
    from: i32,
    to: i32,
}

async fn compare_revisions(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<CompareQuery>,
) -> R<Json<CompareResult>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        contents::compare(&s.app, &access, id, q.locale.as_deref(), q.from, q.to).await?,
    ))
}

async fn assistant_status(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<AssistantStatusDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::assistant::status(&s.app, &auth.actor, &access)?))
}

async fn assistant_chat(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<AssistantChatRequest>,
) -> R<Json<AssistantChatResponse>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::agent::chat(&s.app, &auth.actor, &access, req).await?,
    ))
}

async fn get_commerce(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Option<CommerceDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::commerce::get(&s.app, &access).await?))
}

async fn put_commerce(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<PutCommerceRequest>,
) -> R<Json<CommerceDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::commerce::put(&s.app, &auth.actor, &access, req).await?,
    ))
}

async fn delete_commerce(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::commerce::delete(&s.app, &auth.actor, &access).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ProductQuery {
    #[serde(default)]
    q: String,
    limit: Option<u32>,
}

async fn commerce_products(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<ProductQuery>,
) -> R<Json<Vec<CommerceProductDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::commerce::search_products(&s.app, &access, &q.q, q.limit).await?,
    ))
}

async fn commerce_categories(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<ProductQuery>,
) -> R<Json<Vec<CommerceCategoryDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::commerce::search_categories(&s.app, &access, &q.q).await?,
    ))
}

async fn give_assistant_consent(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<AssistantStatusDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::assistant::set_consent(&s.app, &auth.actor, &access, true).await?,
    ))
}

async fn withdraw_assistant_consent(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<AssistantStatusDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::assistant::set_consent(&s.app, &auth.actor, &access, false).await?,
    ))
}

/// Live events of Epic for a chat request sent with the same `stream` id
/// (Server-Sent Events). Ends after `done`, or after 15 minutes.
async fn assistant_stream(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, stream)): Path<(String, Uuid)>,
) -> R<axum::response::Response> {
    use axum::response::IntoResponse;
    use axum::response::sse::{Event, KeepAlive, Sse};
    let access = s.app.access(&auth.actor, &space).await?;
    access.require(epiccms_domain::auth::Scope::ContentWrite)?;
    let rx = s.app.agent.live.subscribe(&auth.actor, stream)?;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15 * 60);
    let events = futures::stream::unfold((rx, false), move |(mut rx, finished)| async move {
        if finished {
            return None;
        }
        loop {
            match tokio::time::timeout_at(deadline, rx.recv()).await {
                Ok(Ok(event)) => {
                    let done = event["type"] == "done";
                    let sse = Event::default().data(event.to_string());
                    return Some((Ok::<_, std::convert::Infallible>(sse), (rx, done)));
                }
                Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => continue,
                _ => return None,
            }
        }
    });
    Ok((
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Sse::new(events).keep_alive(KeepAlive::default()),
    )
        .into_response())
}

async fn apply_assistant_plan(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, plan)): Path<(String, Uuid)>,
) -> R<Json<AssistantApplyResult>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::agent::apply(&s.app, &auth.actor, &access, plan).await?,
    ))
}

async fn discard_assistant_plan(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, plan)): Path<(String, Uuid)>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::agent::discard(&s.app, &auth.actor, &access, plan).await?;
    Ok(no_content())
}

async fn assistant_rewrite(
    State(s): State<ApiState>,
    auth: Auth,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Json(mut req): Json<AssistantRewriteRequest>,
) -> R<Json<AssistantProposalDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    let im = if_match(&headers);
    if req.expected_version.is_none() {
        req.expected_version = im;
    }
    let res = appl::assistant::propose_rewrite(&s.app, &auth.actor, &access, id, req)
        .await
        .map_err(|e| precondition(e, im.is_some()))?;
    Ok(Json(res))
}

async fn assistant_translate(
    State(s): State<ApiState>,
    auth: Auth,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Json(mut req): Json<AssistantTranslateRequest>,
) -> R<Json<AssistantProposalDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    let im = if_match(&headers);
    if req.expected_version.is_none() {
        req.expected_version = im;
    }
    let res = appl::assistant::propose_translation(&s.app, &auth.actor, &access, id, req)
        .await
        .map_err(|e| precondition(e, im.is_some()))?;
    Ok(Json(res))
}

async fn assistant_seo(
    State(s): State<ApiState>,
    auth: Auth,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Json(mut req): Json<AssistantSeoRequest>,
) -> R<Json<AssistantProposalDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    let im = if_match(&headers);
    if req.expected_version.is_none() {
        req.expected_version = im;
    }
    let res = appl::assistant::propose_seo(&s.app, &auth.actor, &access, id, req)
        .await
        .map_err(|e| precondition(e, im.is_some()))?;
    Ok(Json(res))
}

async fn notifications(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<DiscussionEvent>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::discussion::inbox(&s.app, &auth.actor, &access).await?,
    ))
}
async fn read_notification(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::discussion::read(&s.app, &auth.actor, &access, id).await?;
    Ok(no_content())
}
async fn discussion(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<LocaleQuery>,
) -> R<Json<Discussion>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::discussion::get(&s.app, &auth.actor, &access, id, q.locale.as_deref()).await?,
    ))
}
async fn post_discussion(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<DiscussionRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    appl::discussion::post(&s.app, &auth.actor, &access, id, req).await?;
    Ok(no_content())
}

async fn get_workflow(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Workflow>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(appl::editorial::get(&s.app, &access).await?))
}
async fn configure_workflow(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<Workflow>,
) -> R<Json<Workflow>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::editorial::configure(&s.app, &auth.actor, &access, req).await?,
    ))
}
async fn transition(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<LocaleQuery>,
    Json(req): Json<TransitionRequest>,
) -> R<Json<ContentDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        appl::editorial::transition(&s.app, &auth.actor, &access, id, req, q.campaign).await?,
    ))
}

async fn schedule(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<LocaleQuery>,
) -> R<Json<Option<PublicationSchedule>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        contents::schedules::get(&s.app, &auth.actor, &access, id, q.locale.as_deref()).await?,
    ))
}

async fn schedule_publish(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<ScheduleRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        contents::schedules::create(&s.app, &auth.actor, &access, id, req).await?,
    ))
}

async fn cancel_schedule(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id, job)): Path<(String, Uuid, Uuid)>,
    Query(q): Query<LocaleQuery>,
) -> R<StatusCode> {
    let access = s.app.access(&auth.actor, &space).await?;
    contents::schedules::cancel(&s.app, &auth.actor, &access, id, q.locale.as_deref(), job).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn publish(
    State(s): State<ApiState>,
    auth: Auth,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Json(mut req): Json<PublishRequest>,
) -> R<Json<PublishResult>> {
    let access = s.app.access(&auth.actor, &space).await?;
    if req.idempotency_key.is_none() {
        req.idempotency_key = headers
            .get("idempotency-key")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
    }
    Ok(Json(
        contents::publish(&s.app, &auth.actor, &access, id, req).await?,
    ))
}

async fn unpublish(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    body: Option<Json<LocaleRequest>>,
) -> R<Json<PublishResult>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        contents::unpublish(
            &s.app,
            &auth.actor,
            &access,
            id,
            body.map(|b| b.0).unwrap_or_default(),
        )
        .await?,
    ))
}

async fn restore(
    State(s): State<ApiState>,
    auth: Auth,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    Json(mut req): Json<RestoreRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let im = if_match(&headers);
    if req.expected_version.is_none() {
        req.expected_version = im;
    }
    let res = contents::restore(&s.app, &auth.actor, &access, id, req)
        .await
        .map_err(|e| precondition(e, im.is_some()))?;
    Ok(created(res))
}

async fn create_translation(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<CreateTranslationRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        contents::create_translation(&s.app, &auth.actor, &access, id, req).await?,
    ))
}

#[derive(Deserialize, Default)]
struct ValidateBody {
    locale: Option<String>,
    document: Option<Document>,
}

async fn validate_content(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    body: Option<Json<ValidateBody>>,
) -> R<Json<ValidationReport>> {
    let access = s.app.access(&auth.actor, &space).await?;
    let b = body.map(|b| b.0).unwrap_or_default();
    Ok(Json(
        contents::validate(&s.app, &access, id, b.locale.as_deref(), b.document).await?,
    ))
}

// ---------------------------------------------------------------- assets

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AssetListQuery {
    folder: Option<Uuid>,
    q: Option<String>,
    mime: Option<String>,
    cursor: Option<String>,
    limit: Option<i64>,
}

async fn list_assets(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<AssetListQuery>,
) -> R<Json<Page<AssetDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        assets::list(
            &s.app,
            &access,
            assets::AssetQuery {
                folder_id: q.folder,
                query: q.q,
                mime_prefix: q.mime,
                cursor: q.cursor,
                limit: q.limit,
            },
        )
        .await?,
    ))
}

async fn prepare_upload(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<PrepareUploadRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        assets::prepare(&s.app, &auth.actor, &access, req).await?,
    ))
}

/// Raw upload authorised by the one-time `X-Upload-Token` ticket.
async fn upload_asset(
    State(s): State<ApiState>,
    headers: HeaderMap,
    Path((space, id)): Path<(String, Uuid)>,
    body: Bytes,
) -> R<Response> {
    let token = headers
        .get("x-upload-token")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized("X-Upload-Token header required".into()))?;
    assets::upload(&s.app, &space, id, token, body).await?;
    Ok(no_content())
}

async fn complete_upload(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<AssetDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        assets::complete(&s.app, &auth.actor, &access, id).await?,
    ))
}

async fn get_asset(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<AssetDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(assets::get(&s.app, &access, id).await?))
}

#[derive(Deserialize)]
struct AssetFormat {
    format: Option<String>,
}

async fn asset_content(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Query(q): Query<AssetFormat>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let (bytes, mime, _name) = assets::bytes(&s.app, &access, id, q.format.as_deref()).await?;
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "private, max-age=300".into()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox".into(),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn update_asset(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<UpdateAssetRequest>,
) -> R<Json<AssetDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        assets::update(&s.app, &auth.actor, &access, id, req).await?,
    ))
}

async fn delete_asset(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    assets::delete(&s.app, &auth.actor, &access, id).await?;
    Ok(no_content())
}

async fn asset_usage(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<Vec<AssetUsage>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(assets::usage(&s.app, &access, id).await?))
}

async fn asset_folders(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<AssetFolderDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(assets::folders(&s.app, &access).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AssetFolderBody {
    name: String,
    parent_id: Option<Uuid>,
}

async fn create_asset_folder(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(b): Json<AssetFolderBody>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        assets::create_folder(&s.app, &auth.actor, &access, &b.name, b.parent_id).await?,
    ))
}

// ---------------------------------------------------------------- preview

async fn create_preview_session(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreatePreviewSessionRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let dto = preview::create_session(&s.app, &auth.actor, &access, req).await?;
    let mut res = created(dto);
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(res)
}

// ---------------------------------------------------------------- webhooks

async fn list_webhooks(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<WebhookDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(webhooks::list(&s.app, &access).await?))
}

async fn create_webhook(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreateWebhookRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        webhooks::create(&s.app, &auth.actor, &access, req, s.require_https_webhooks).await?,
    ))
}

async fn update_webhook(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<UpdateWebhookRequest>,
) -> R<Json<WebhookDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        webhooks::update(
            &s.app,
            &auth.actor,
            &access,
            id,
            req,
            s.require_https_webhooks,
        )
        .await?,
    ))
}

async fn delete_webhook(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    webhooks::delete(&s.app, &auth.actor, &access, id).await?;
    Ok(no_content())
}

async fn rotate_webhook(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<WebhookWithSecret>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        webhooks::rotate_secret(&s.app, &auth.actor, &access, id).await?,
    ))
}

async fn webhook_deliveries(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Json<Vec<WebhookDeliveryDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(webhooks::deliveries(&s.app, &access, id).await?))
}

async fn retry_delivery(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    webhooks::retry(&s.app, &auth.actor, &access, id).await?;
    Ok(no_content())
}

// ---------------------------------------------------------------- audit & approvals

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AuditQueryParams {
    actor: Option<String>,
    action: Option<String>,
    target: Option<Uuid>,
    cursor: Option<String>,
    limit: Option<i64>,
}

async fn list_audit(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<AuditQueryParams>,
) -> R<Json<Page<AuditEventDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        audit::list(
            &s.app,
            &access,
            audit::AuditQuery {
                actor_kind: q.actor,
                action: q.action,
                target_id: q.target,
                cursor: q.cursor,
                limit: q.limit,
            },
        )
        .await?,
    ))
}

#[derive(Deserialize, Default)]
struct StatusQuery {
    status: Option<String>,
}

async fn list_requests(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<StatusQuery>,
) -> R<Json<Vec<PublicationRequestDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        approvals::list(&s.app, &access, q.status.as_deref()).await?,
    ))
}

async fn create_request(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreatePublicationRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        approvals::request(&s.app, &auth.actor, &access, req).await?,
    ))
}

async fn decide_request(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
    Json(req): Json<DecidePublicationRequest>,
) -> R<Json<PublicationRequestDto>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        approvals::decide(&s.app, &auth.actor, &access, id, req).await?,
    ))
}

// ---------------------------------------------------------------- redirects, export, import

async fn list_redirects(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
) -> R<Json<Vec<RedirectDto>>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(spaces::redirects(&s.app, &access).await?))
}

async fn create_redirect(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Json(req): Json<CreateRedirectRequest>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(created(
        spaces::create_redirect(&s.app, &auth.actor, &access, req).await?,
    ))
}

async fn delete_redirect(
    State(s): State<ApiState>,
    auth: Auth,
    Path((space, id)): Path<(String, Uuid)>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    spaces::delete_redirect(&s.app, &auth.actor, &access, id).await?;
    Ok(no_content())
}

#[derive(Deserialize, Default)]
struct ExportQuery {
    #[serde(default)]
    assets: bool,
}

async fn export(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<ExportQuery>,
) -> R<Response> {
    let access = s.app.access(&auth.actor, &space).await?;
    let zip = exchange::export_zip(&s.app, &auth.actor, &access, q.assets).await?;
    let name = format!("attachment; filename=\"{}-export.zip\"", access.space.slug);
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_DISPOSITION, name),
        ],
        zip,
    )
        .into_response())
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ImportQuery {
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
struct StoryblokQuery {
    mapping: Option<String>,
    #[serde(default)]
    sync: bool,
}

async fn import_storyblok_remote(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<StoryblokQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> R<Json<StoryblokReport>> {
    storyblok_source(
        s,
        auth,
        space,
        q,
        headers,
        exchange::storyblok::Input::Api(body),
    )
    .await
}

async fn import_storyblok(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<StoryblokQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> R<Json<StoryblokReport>> {
    storyblok_source(
        s,
        auth,
        space,
        q,
        headers,
        exchange::storyblok::Input::File(body),
    )
    .await
}

async fn storyblok_source(
    s: ApiState,
    auth: Auth,
    space: String,
    q: StoryblokQuery,
    headers: HeaderMap,
    input: exchange::storyblok::Input,
) -> R<Json<StoryblokReport>> {
    let access = s.app.access(&auth.actor, &space).await?;
    let mapping = serde_json::from_str(q.mapping.as_deref().unwrap_or("{}"))
        .map_err(|_| AppError::bad("Correspondances invalides"))?;
    let confirm = headers
        .get("x-import-confirm")
        .and_then(|v| v.to_str().ok());
    Ok(Json(
        exchange::storyblok::import(
            &s.app,
            &auth.actor,
            &access,
            input,
            mapping,
            q.sync,
            confirm,
        )
        .await?,
    ))
}

async fn import(
    State(s): State<ApiState>,
    auth: Auth,
    Path(space): Path<String>,
    Query(q): Query<ImportQuery>,
    body: Bytes,
) -> R<Json<ImportReport>> {
    let access = s.app.access(&auth.actor, &space).await?;
    Ok(Json(
        exchange::import_zip(&s.app, &auth.actor, &access, &body, q.dry_run).await?,
    ))
}
