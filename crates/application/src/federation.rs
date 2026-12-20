//! A single trusted OIDC issuer and an optional independent OAuth authorization server.
use crate::{Actor, App, AppError, AppResult, actor::TokenGrant, auth, security};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use epiccms_domain::auth::{ActorKind, Scope, TokenKind};
use epiccms_persistence::identity;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;
use std::{
    collections::{BTreeSet, HashMap},
    time::Duration,
};
use url::Url;
use uuid::Uuid;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Federation {
    pub oidc: Option<Oidc>,
    pub oauth: Option<OAuth>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Oidc {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
    client_id: String,
    client_secret: String,
    users: HashMap<String, Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OAuth {
    pub issuer: String,
    introspection_endpoint: String,
    client_id: String,
    client_secret: String,
}

fn secure(value: &str) -> bool {
    value.is_ascii()
        && !value
            .chars()
            .any(|c| c.is_ascii_control() || c.is_whitespace() || matches!(c, '"' | '\\'))
        && Url::parse(value).is_ok_and(|u| {
            u.scheme() == "https"
                && u.host().is_some()
                && u.username().is_empty()
                && u.password().is_none()
                && u.fragment().is_none()
                && u.query().is_none()
        })
}

impl Federation {
    pub fn parse(bytes: &[u8], public_url: &str) -> AppResult<Self> {
        let invalid = || {
            AppError::bad(
                "Invalid federation configuration: HTTPS endpoints, client credentials and explicit account mappings required",
            )
        };
        let config: Self = serde_json::from_slice(bytes).map_err(|_| invalid())?;
        if !secure(public_url) || Url::parse(public_url).is_ok_and(|u| u.path() != "/") {
            return Err(invalid());
        }
        if let Some(o) = &config.oidc
            && (!secure(&o.issuer)
                || !secure(&o.authorization_endpoint)
                || !secure(&o.token_endpoint)
                || !secure(&o.jwks_uri)
                || o.client_id.trim().is_empty()
                || o.client_secret.is_empty()
                || o.users.is_empty()
                || o.users.keys().any(|k| k.trim().is_empty()))
        {
            return Err(invalid());
        }
        if let Some(o) = &config.oauth
            && (!secure(&o.issuer)
                || !secure(&o.introspection_endpoint)
                || o.client_id.trim().is_empty()
                || o.client_secret.is_empty())
        {
            return Err(invalid());
        }
        Ok(config)
    }
}

fn reject() -> AppError {
    AppError::Unauthorized("Invalid or expired federation credentials".into())
}
fn client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| reject())
}
async fn request<T: serde::de::DeserializeOwned>(req: reqwest::RequestBuilder) -> AppResult<T> {
    let mut res = req.send().await.map_err(|_| reject())?;
    if res.status() != reqwest::StatusCode::OK {
        return Err(reject());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| reject())? {
        if bytes.len() + chunk.len() > 512 * 1024 {
            return Err(reject());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| reject())
}

const CALLBACK: &str = "/api/v1/auth/oidc/callback";
fn derive(app: &App, browser: &str, purpose: &str) -> String {
    URL_SAFE_NO_PAD.encode(security::hmac_sha256(
        &app.config.secret_key,
        format!("oidc:{purpose}:{browser}").as_bytes(),
    ))
}

pub async fn start(app: &App) -> AppResult<(String, String)> {
    let o = app
        .federation
        .oidc
        .as_ref()
        .ok_or_else(|| AppError::not_found("OIDC"))?;
    let state = security::random_secret();
    let browser = security::random_secret();
    let verifier = derive(app, &browser, "pkce");
    let challenge = URL_SAFE_NO_PAD.encode(security::sha256(verifier.as_bytes()));
    let mut url = Url::parse(&o.authorization_endpoint).map_err(|_| reject())?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", o.client_id.as_str()),
        ("redirect_uri", &app.url(CALLBACK)),
        ("response_type", "code"),
        ("response_mode", "form_post"),
        ("scope", "openid"),
        ("state", &state),
        ("nonce", &derive(app, &browser, "nonce")),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ]);
    sqlx::query("DELETE FROM oidc_logins WHERE expires_at<=now()")
        .execute(&app.db)
        .await?;
    sqlx::query("INSERT INTO oidc_logins(state_hash,browser_hash) VALUES($1,$2)")
        .bind(security::token_hash(&state))
        .bind(security::token_hash(&browser))
        .execute(&app.db)
        .await?;
    Ok((url.into(), browser))
}

#[derive(Deserialize)]
struct Tokens {
    id_token: String,
}
#[derive(Deserialize)]
struct Claims {
    sub: String,
    nonce: String,
    iat: i64,
    azp: Option<String>,
    aud: String,
}
#[derive(Deserialize)]
struct Keys {
    keys: Vec<Key>,
}
#[derive(Deserialize)]
struct Key {
    kid: Option<String>,
    kty: String,
    alg: Option<String>,
    r#use: Option<String>,
    n: Option<String>,
    e: Option<String>,
}

pub async fn finish(
    app: &App,
    browser: &str,
    state: &str,
    code: &str,
) -> AppResult<auth::LoginOutcome> {
    let o = app.federation.oidc.as_ref().ok_or_else(reject)?;
    if state.len() != 43 || browser.len() != 43 || code.is_empty() || code.len() > 8192 {
        return Err(reject());
    }
    let consumed = sqlx::query(
        "DELETE FROM oidc_logins WHERE state_hash=$1 AND browser_hash=$2 AND expires_at>now()",
    )
    .bind(security::token_hash(state))
    .bind(security::token_hash(browser))
    .execute(&app.db)
    .await?;
    if consumed.rows_affected() != 1 {
        return Err(reject());
    }
    let http = client()?;
    let tokens: Tokens = request(
        http.post(&o.token_endpoint)
            .basic_auth(&o.client_id, Some(&o.client_secret))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &app.url(CALLBACK)),
                ("code_verifier", &derive(app, browser, "pkce")),
            ]),
    )
    .await?;
    let header = decode_header(&tokens.id_token).map_err(|_| reject())?;
    if header.alg != Algorithm::RS256 || header.kid.is_none() {
        return Err(reject());
    }
    let jwks: Keys = request(http.get(&o.jwks_uri)).await?;
    let key = jwks
        .keys
        .iter()
        .find(|k| {
            k.kid == header.kid
                && k.kty == "RSA"
                && k.alg.as_deref().is_none_or(|a| a == "RS256")
                && k.r#use.as_deref().is_none_or(|u| u == "sig")
        })
        .ok_or_else(reject)?;
    let key = DecodingKey::from_rsa_components(
        key.n.as_deref().ok_or_else(reject)?,
        key.e.as_deref().ok_or_else(reject)?,
    )
    .map_err(|_| reject())?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[&o.issuer]);
    validation.set_audience(&[&o.client_id]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.validate_nbf = true;
    validation.leeway = 0;
    let claims = decode::<Claims>(&tokens.id_token, &key, &validation)
        .map_err(|_| reject())?
        .claims;
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    if claims.aud != o.client_id
        || claims.azp.is_some_and(|id| id != o.client_id)
        || !(now - 300..=now + 30).contains(&claims.iat)
        || !security::constant_time_eq(
            claims.nonce.as_bytes(),
            derive(app, browser, "nonce").as_bytes(),
        )
    {
        return Err(reject());
    }
    let id = o.users.get(&claims.sub).ok_or_else(reject)?;
    let user = identity::find_user(&app.db, *id)
        .await?
        .filter(|u| u.status == "active")
        .ok_or_else(reject)?;
    auth::issue_session(app, user, None, None, "oidc").await
}

#[derive(Deserialize)]
struct Introspection {
    active: bool,
    iss: String,
    aud: serde_json::Value,
    exp: i64,
    nbf: Option<i64>,
    token_type: String,
    client_id: String,
    sub: String,
    scope: String,
    space_id: Uuid,
}

/// Check the authorization server on every request. Never pass a local credential to it.
pub async fn authenticate_mcp(app: &App, token: &str) -> AppResult<Actor> {
    if token.starts_with("ecms_") {
        return auth::authenticate_token(app, token, &[TokenKind::Mcp]).await;
    }
    let o = app.federation.oauth.as_ref().ok_or_else(reject)?;
    if token.is_empty() || token.len() > 8192 {
        return Err(reject());
    }
    let t: Introspection = request(
        client()?
            .post(&o.introspection_endpoint)
            .basic_auth(&o.client_id, Some(&o.client_secret))
            .form(&[("token", token), ("token_type_hint", "access_token")]),
    )
    .await?;
    let resource = app.url("/mcp");
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    if !t.active
        || t.iss != o.issuer
        || t.exp <= now
        || t.nbf.is_some_and(|n| n > now)
        || !t.token_type.eq_ignore_ascii_case("bearer")
        || !(t.aud == resource
            || t.aud
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == &resource)))
    {
        return Err(reject());
    }
    let (id,name,scopes,created_by):(Uuid,String,Vec<String>,Option<Uuid>)=sqlx::query_as(
        "SELECT id,name,scopes,created_by FROM api_credentials WHERE space_id=$1 AND kind='mcp'
         AND oauth_issuer=$2 AND oauth_client=$3 AND oauth_subject=$4 AND revoked_at IS NULL AND expires_at>now()")
        .bind(t.space_id).bind(&t.iss).bind(&t.client_id).bind(&t.sub).fetch_optional(&app.db).await?.ok_or_else(reject)?;
    let scopes: BTreeSet<Scope> = t
        .scope
        .split_ascii_whitespace()
        .filter(|s| scopes.iter().any(|v| v == s))
        .filter_map(|s| s.parse().ok())
        .collect();
    if scopes.is_empty() {
        return Err(reject());
    }
    identity::touch_credential(&app.db, t.space_id, id).await?;
    Ok(Actor {
        kind: ActorKind::Mcp,
        id: Some(id),
        user_id: None,
        label: name,
        is_instance_admin: false,
        request_id: None,
        token: Some(TokenGrant {
            token_id: id,
            space_id: t.space_id,
            kind: TokenKind::Mcp,
            scopes,
            created_by,
        }),
    })
}
