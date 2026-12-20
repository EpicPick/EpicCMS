//! Integration test harness: real PostgreSQL (one database per test via `sqlx::test`),
//! in-memory object storage, the real HTTP router on a random port.
#![allow(dead_code)]

use epiccms_api::config::Config;
use epiccms_application::actor::Actor;
use epiccms_application::cache::Cache;
use epiccms_application::{App, auth};
use reqwest::{Client, Response, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::Arc;

pub const PASSWORD: &str = "correct-horse-battery-staple";

pub struct Env {
    pub app: App,
    pub base: String,
    pub admin: Session,
}

/// A logged-in browser-like session (cookie + CSRF token).
pub struct Session {
    pub client: Client,
    pub csrf: String,
    pub base: String,
}

impl Session {
    pub async fn login(base: &str, email: &str, password: &str) -> Session {
        let client = Client::builder().cookie_store(true).build().unwrap();
        let res = client
            .post(format!("{base}/api/v1/auth/login"))
            .json(&json!({"email": email, "password": password}))
            .send()
            .await
            .unwrap();
        assert_eq!(
            res.status(),
            StatusCode::OK,
            "login failed for {email}: {}",
            res.text().await.unwrap_or_default()
        );
        let info: Value = res.json().await.unwrap();
        Session {
            client,
            csrf: info["csrfToken"].as_str().unwrap().to_string(),
            base: base.to_string(),
        }
    }

    pub async fn get(&self, path: &str) -> Response {
        self.client
            .get(format!("{}{path}", self.base))
            .send()
            .await
            .unwrap()
    }

    pub async fn send(&self, method: reqwest::Method, path: &str, body: Value) -> Response {
        self.client
            .request(method, format!("{}{path}", self.base))
            .header("x-csrf-token", &self.csrf)
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    pub async fn post(&self, path: &str, body: Value) -> Response {
        self.send(reqwest::Method::POST, path, body).await
    }

    pub async fn patch(&self, path: &str, body: Value) -> Response {
        self.send(reqwest::Method::PATCH, path, body).await
    }

    pub async fn json(&self, path: &str) -> Value {
        let r = self.get(path).await;
        let status = r.status();
        let v: Value = r.json().await.unwrap_or(Value::Null);
        assert!(status.is_success(), "GET {path} -> {status}: {v}");
        v
    }

    pub async fn ok(&self, method: reqwest::Method, path: &str, body: Value) -> Value {
        let r = self.send(method.clone(), path, body).await;
        let status = r.status();
        let v: Value = r.json().await.unwrap_or(Value::Null);
        assert!(status.is_success(), "{method} {path} -> {status}: {v}");
        v
    }
}

pub async fn start(pool: PgPool) -> Env {
    let cfg = Config::for_tests("unused");
    let app = App::new(
        pool,
        epiccms_storage::Storage::memory(),
        Cache::disabled(),
        cfg.app_config(),
    );
    start_with(app, cfg).await
}

pub async fn start_with(app: App, cfg: Config) -> Env {
    let router = epiccms_api::router(app.clone(), Arc::new(cfg), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let base = format!("http://{addr}");
    auth::bootstrap_admin(&app, "admin@test.local", "Admin", PASSWORD)
        .await
        .unwrap();
    let admin = Session::login(&base, "admin@test.local", PASSWORD).await;
    Env { app, base, admin }
}

impl Env {
    pub fn system(&self) -> Actor {
        Actor::system("test")
    }

    /// Creates a space with the demo components (via the REST API, as an admin would).
    /// Agrees, as the admin, to send this space's content to the assistant model.
    #[allow(dead_code)]
    pub async fn consent(&self, slug: &str) {
        self.admin
            .ok(
                reqwest::Method::PUT,
                &format!("/api/v1/spaces/{slug}/assistant/consent"),
                json!({}),
            )
            .await;
    }

    pub async fn space(&self, slug: &str, preview: Option<&str>) -> Value {
        let v = self.admin.ok(reqwest::Method::POST, "/api/v1/spaces", json!({"organization": "acme", "name": slug, "slug": slug, "locales": ["fr-FR", "en-GB"], "previewUrl": preview})).await;
        for s in epiccms_api::seed::demo_components() {
            self.admin
                .ok(
                    reqwest::Method::POST,
                    &format!("/api/v1/spaces/{slug}/components"),
                    json!({"schema": s}),
                )
                .await;
        }
        v
    }

    pub async fn user(&self, email: &str, space: &str, role: &str) -> Session {
        self.admin
            .ok(
                reqwest::Method::POST,
                "/api/v1/users",
                json!({"email": email, "displayName": email, "password": PASSWORD}),
            )
            .await;
        self.admin
            .ok(
                reqwest::Method::POST,
                &format!("/api/v1/spaces/{space}/members"),
                json!({"email": email, "role": role}),
            )
            .await;
        Session::login(&self.base, email, PASSWORD).await
    }

    pub async fn token(&self, space: &str, kind: &str, scopes: &[&str]) -> String {
        let v = self
            .admin
            .ok(
                reqwest::Method::POST,
                &format!("/api/v1/spaces/{space}/tokens"),
                json!({"kind": kind, "name": format!("{kind} token"), "scopes": scopes}),
            )
            .await;
        v["secret"].as_str().unwrap().to_string()
    }

    /// Creates a page with a hero block and returns the content JSON.
    pub async fn page(&self, space: &str, name: &str, path: &str) -> Value {
        let c = self
            .admin
            .ok(
                reqwest::Method::POST,
                &format!("/api/v1/spaces/{space}/contents"),
                json!({"type": "page", "name": name, "path": path}),
            )
            .await;
        let id = c["id"].as_str().unwrap();
        self.admin
            .ok(
                reqwest::Method::POST,
                &format!("/api/v1/spaces/{space}/contents/{id}/revisions"),
                json!({"expectedVersion": 1, "operations": [{"op": "add_block", "field": "body", "block": {"component": "hero", "fields": {"title": format!("Hero {name}")}}}]}),
            )
            .await;
        self.admin
            .json(&format!("/api/v1/spaces/{space}/contents/{id}"))
            .await
    }

    pub async fn publish(&self, space: &str, id: &str, revision: i64) -> Value {
        self.admin
            .ok(
                reqwest::Method::POST,
                &format!("/api/v1/spaces/{space}/contents/{id}/publish"),
                json!({"revision": revision}),
            )
            .await
    }

    pub async fn delivery(&self, token: &str, path: &str) -> (StatusCode, Value) {
        let r = Client::new()
            .get(format!("{}{path}", self.base))
            .bearer_auth(token)
            .send()
            .await
            .unwrap();
        let s = r.status();
        (s, r.json().await.unwrap_or(Value::Null))
    }
}
