//! Preview API, signed webhooks through the worker, export/import, Redis cache coherence.
mod common;
use common::*;
use epiccms_application::App;
use epiccms_application::cache::Cache;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn preview_tokens_and_cors(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", Some("http://localhost:4000/")).await;
    let page = env.page("alpha", "A", "/a").await;
    let id = page["id"].as_str().unwrap();
    let session = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/preview-sessions",
            json!({"contentId": id}),
        )
        .await;
    let token = session["token"].as_str().unwrap();
    assert!(token.starts_with("ecms_prv_"));
    assert!(
        !session["previewUrl"].as_str().unwrap().contains(token),
        "token never in the iframe URL"
    );
    let url = format!("{}/preview/v1/alpha/contents/{id}", env.base);
    let r = Client::new()
        .get(&url)
        .bearer_auth(token)
        .header("origin", "http://localhost:4000")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["cache-control"], "no-store");
    assert_eq!(
        r.headers()["access-control-allow-origin"],
        "http://localhost:4000"
    );
    let body: Value = r.json().await.unwrap();
    assert_eq!(body["draft"], true);
    assert_eq!(
        body["data"]["content"]["body"][0]["fields"]["title"],
        "Hero A"
    );
    // foreign origin gets no CORS grant
    let r = Client::new()
        .get(&url)
        .bearer_auth(token)
        .header("origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert!(r.headers().get("access-control-allow-origin").is_none());
    // other token kinds are refused, token in the URL is ignored
    let delivery = env.token("alpha", "delivery", &[]).await;
    assert_eq!(
        Client::new()
            .get(&url)
            .bearer_auth(&delivery)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        Client::new()
            .get(format!("{url}?token={token}"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    // the preview token does not work on delivery and only covers its content
    let (s, _) = env
        .delivery(token, "/delivery/v1/alpha/content?slug=/a")
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let other = env.page("alpha", "B", "/b").await;
    let r = Client::new()
        .get(format!(
            "{}/preview/v1/alpha/contents/{}",
            env.base,
            other["id"].as_str().unwrap()
        ))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn webhooks_are_signed_retried_and_dead_lettered(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    // local receiver: first call fails (500), next ones succeed
    type Received = Arc<Mutex<Vec<(axum::http::HeaderMap, Vec<u8>)>>>;
    let received: Received = Arc::default();
    let rec = received.clone();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls2 = calls.clone();
    let hook = axum::Router::new().route(
        "/hook",
        axum::routing::post(
            move |headers: axum::http::HeaderMap, body: axum::body::Bytes| {
                let rec = rec.clone();
                let calls = calls2.clone();
                async move {
                    let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    rec.lock().unwrap().push((headers, body.to_vec()));
                    if n == 0 {
                        StatusCode::INTERNAL_SERVER_ERROR
                    } else {
                        StatusCode::OK
                    }
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, hook).await.unwrap() });

    // private network requires an explicit administrator exception
    let w = env.admin.ok(Method::POST, "/api/v1/spaces/alpha/webhooks", json!({"name": "local", "url": format!("http://{addr}/hook"), "events": ["content.published"], "allowPrivateNetwork": true})).await;
    let secret = w["secret"].as_str().unwrap().to_string();
    let wid = w["webhook"]["id"].as_str().unwrap().to_string();
    let page = env.page("alpha", "A", "/a").await;
    env.publish("alpha", page["id"].as_str().unwrap(), 2).await;

    let cfg = epiccms_worker::WorkerConfig {
        poll_interval: std::time::Duration::from_millis(10),
        ..Default::default()
    };
    let s1 = epiccms_worker::tick(&env.app, &cfg).await.unwrap();
    assert!(s1.events >= 1);
    assert_eq!(s1.deliveries_failed, 1, "first delivery gets a 500");
    // make the retry due now and run again
    sqlx::query("UPDATE webhook_deliveries SET next_attempt_at = now()")
        .execute(&env.app.db)
        .await
        .unwrap();
    let s2 = epiccms_worker::tick(&env.app, &cfg).await.unwrap();
    assert_eq!(s2.deliveries_ok, 1);
    let got = received.lock().unwrap().clone();
    assert_eq!(got.len(), 2);
    let (headers, body) = &got[1];
    let sig = headers["epic-signature"].to_str().unwrap();
    let ts: i64 = sig
        .split(',')
        .next()
        .unwrap()
        .trim_start_matches("t=")
        .parse()
        .unwrap();
    assert_eq!(
        sig,
        epiccms_application::security::webhook_signature(&secret, ts, body),
        "HMAC verifies with the shown secret"
    );
    let payload: Value = serde_json::from_slice(body).unwrap();
    assert_eq!(payload["type"], "content.published");
    assert_eq!(
        headers["epic-event-id"].to_str().unwrap(),
        payload["id"].as_str().unwrap()
    );
    let deliveries = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/webhooks/{wid}/deliveries"))
        .await;
    assert_eq!(deliveries[0]["status"], "delivered");
    assert_eq!(deliveries[0]["attempts"], 2);

    // a webhook resolving to a private address without the exception is dead-lettered
    sqlx::query("UPDATE webhooks SET allow_private_network = false")
        .execute(&env.app.db)
        .await
        .unwrap();
    let p2 = env.page("alpha", "B", "/b").await;
    env.publish("alpha", p2["id"].as_str().unwrap(), 2).await;
    epiccms_worker::tick(&env.app, &cfg).await.unwrap();
    let deliveries = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/webhooks/{wid}/deliveries"))
        .await;
    assert_eq!(deliveries[0]["status"], "dead");
    assert!(
        deliveries[0]["lastError"]
            .as_str()
            .unwrap()
            .contains("private")
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn export_import_roundtrip(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let page = env.page("alpha", "A", "/a").await;
    env.publish("alpha", page["id"].as_str().unwrap(), 2).await;
    let zip = env.admin.get("/api/v1/spaces/alpha/export").await;
    assert_eq!(zip.status(), StatusCode::OK);
    let bytes = zip.bytes().await.unwrap();
    assert!(bytes.starts_with(b"PK"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("ecms_"), "no token in exports");
    // import into an empty space: dry-run writes nothing, then real import, then idempotent re-run
    env.admin.ok(Method::POST, "/api/v1/spaces", json!({"organization": "acme", "name": "gamma", "slug": "gamma", "locales": ["fr-FR", "en-GB"]})).await;
    let post = |dry: bool| {
        env.admin
            .client
            .post(format!(
                "{}/api/v1/spaces/gamma/import?dryRun={dry}",
                env.base
            ))
            .header("x-csrf-token", &env.admin.csrf)
            .body(bytes.clone())
            .send()
    };
    let dry: Value = post(true).await.unwrap().json().await.unwrap();
    assert_eq!(dry["dryRun"], true, "{dry}");
    assert!(dry["componentsCreated"].as_array().unwrap().len() >= 9);
    assert_eq!(
        env.admin
            .json("/api/v1/spaces/gamma/components")
            .await
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let real: Value = post(false).await.unwrap().json().await.unwrap();
    assert_eq!(real["errors"].as_array().unwrap().len(), 0, "{real}");
    assert_eq!(real["contentsCreated"], 1);
    let again: Value = post(false).await.unwrap().json().await.unwrap();
    assert_eq!(again["contentsCreated"], 0);
    assert_eq!(again["contentsUpdated"], 1);
    let list = env.admin.json("/api/v1/spaces/gamma/contents").await;
    assert_eq!(list["data"].as_array().unwrap().len(), 1);
    // tampered archive is refused (checksum)
    let mut bad = bytes.to_vec();
    let n = bad.len();
    bad[n / 2] ^= 0xff;
    let r = env
        .admin
        .client
        .post(format!("{}/api/v1/spaces/gamma/import", env.base))
        .header("x-csrf-token", &env.admin.csrf)
        .body(bad)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn redis_cache_is_invalidated_and_optional(pool: sqlx::PgPool) {
    let Ok(url) = std::env::var("EPICCMS_REDIS_URL") else {
        eprintln!("EPICCMS_REDIS_URL not set: skipping redis test");
        return;
    };
    let cfg = epiccms_api::config::Config::for_tests("unused");
    let app = App::new(
        pool,
        epiccms_storage::Storage::memory(),
        Cache::connect(&url).await,
        cfg.app_config(),
    );
    assert!(app.cache.enabled(), "redis reachable");
    let env = start_with(app, cfg).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let page = env.page("alpha", "A", "/a").await;
    let id = page["id"].as_str().unwrap();
    env.publish("alpha", id, 2).await;
    let get = || {
        Client::new()
            .get(format!("{}/delivery/v1/alpha/content?slug=/a", env.base))
            .bearer_auth(&token)
            .send()
    };
    assert_eq!(get().await.unwrap().headers()["x-epic-cache"], "miss");
    assert_eq!(get().await.unwrap().headers()["x-epic-cache"], "hit");
    // publish a new revision: the cache must not serve the old content
    let block = page["document"]["fields"]["body"][0]["id"]
        .as_str()
        .unwrap();
    env.admin.ok(Method::POST, &format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "block_id": block, "field": "title", "value": "Nouveau"}]})).await;
    env.publish("alpha", id, 3).await;
    let r = get().await.unwrap();
    assert_eq!(r.headers()["x-epic-cache"], "miss");
    let body: Value = r.json().await.unwrap();
    assert_eq!(
        body["data"]["content"]["body"][0]["fields"]["title"],
        "Nouveau"
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn stalled_storage_degrades_readiness_but_not_delivery(pool: sqlx::PgPool) {
    // Accept TCP connections in the backlog without ever responding to HEAD.
    let stalled = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cfg = epiccms_api::config::Config::for_tests("unused");
    let storage = epiccms_storage::Storage::new(&epiccms_storage::StorageConfig::S3 {
        endpoint: format!("http://{}", stalled.local_addr().unwrap()),
        bucket: "test".into(),
        region: "us-east-1".into(),
        access_key: "test".into(),
        secret_key: "test".into(),
        allow_http: true,
    })
    .unwrap();
    let app = App::new(pool, storage, Cache::disabled(), cfg.app_config());
    let env = start_with(app, cfg).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let page = env.page("alpha", "A", "/a").await;
    env.publish("alpha", page["id"].as_str().unwrap(), 2).await;
    let ready = Client::new()
        .get(format!("{}/health/ready", env.base))
        .timeout(std::time::Duration::from_secs(3))
        .send()
        .await
        .unwrap();
    assert_eq!(ready.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = ready.json().await.unwrap();
    assert_eq!(body["storage"], false);
    assert_eq!(body["database"], true);
    let (status, _) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/a")
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn redis_unavailable_falls_back_to_database(pool: sqlx::PgPool) {
    // nothing listens on this port: the cache is disabled, delivery keeps working
    let cfg = epiccms_api::config::Config::for_tests("unused");
    let app = App::new(
        pool,
        epiccms_storage::Storage::memory(),
        Cache::connect("redis://127.0.0.1:1").await,
        cfg.app_config(),
    );
    assert!(!app.cache.enabled());
    let env = start_with(app, cfg).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let page = env.page("alpha", "A", "/a").await;
    env.publish("alpha", page["id"].as_str().unwrap(), 2).await;
    let (s, _) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/a")
        .await;
    assert_eq!(s, StatusCode::OK);
    let ready: Value = Client::new()
        .get(format!("{}/health/ready", env.base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready["status"], "ready");
}
