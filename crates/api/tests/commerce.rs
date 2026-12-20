//! Shop regions (ADR-010): Shopware connector, product references and HTML rendering
//! of published content.
mod common;
use axum::Json;
use axum::http::{HeaderMap, StatusCode as AxStatus};
use axum::routing::post;
use common::*;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};

const KEY: &str = "SWSCTESTACCESSKEY0001";
const BOL: &str = "0123456789abcdef0123456789abcdef";

/// A Store API answering like Shopware for one sales channel.
async fn fake_shop() -> String {
    async fn listing(headers: HeaderMap, Json(body): Json<Value>) -> (AxStatus, Json<Value>) {
        if headers.get("sw-access-key").and_then(|v| v.to_str().ok()) != Some(KEY) {
            return (AxStatus::UNAUTHORIZED, Json(json!({"errors": []})));
        }
        if body["includes"]["category"].is_array() {
            assert_eq!(body["filter"][0]["value"], "bol");
            return (
                AxStatus::OK,
                Json(
                    json!({"elements":[{"id":BOL,"name":"Bols","breadcrumb":["Root","Cuisine","Bols"]}]}),
                ),
            );
        }
        let all = [
            json!({"id": BOL, "productNumber": "SW-BOL", "translated": {"name": "Bol en grès"},
                   "cover": {"media": {"url": "https://shop.test/bol.jpg"}}}),
            json!({"id": "fedcba9876543210fedcba9876543210", "productNumber": "SW-TASSE",
                   "translated": {"name": "Tasse"}}),
        ];
        let q = body["search"].as_str().unwrap_or("").to_lowercase();
        let elements: Vec<Value> = all
            .into_iter()
            .filter(|p| {
                q.is_empty()
                    || p["translated"]["name"]
                        .as_str()
                        .unwrap()
                        .to_lowercase()
                        .contains(&q)
            })
            .collect();
        (AxStatus::OK, Json(json!({"elements": elements})))
    }
    let app = axum::Router::new()
        .route("/store/index.php",post(|headers: HeaderMap,Json(body):Json<Value>|async move{
            assert_eq!(headers["x-epic-catalog-key"],KEY);
            assert!(!headers.contains_key("sw-access-key"));
            if body["kind"]=="categories" {
                Json(json!([{"id":"8","name":"Maison","path":"Maison","provider":"prestashop"}]))
            } else {
                Json(json!([{"id":"42","name":"Bol","provider":"prestashop"},{"id":"../1","name":"Invalid","provider":"prestashop"}]))
            }
        }))
        .route("/store-api/search", post(listing))
        .route("/store-api/category", post(listing))
        .route("/store-api/product", post(listing));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn prestashop_catalogue(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("shop", None).await;
    let base = "/api/v1/spaces/shop/commerce";
    let shop = fake_shop().await;
    env.admin.ok(Method::PUT,base,json!({"provider":"prestashop","storeUrl":format!("{shop}/store"),"accessKey":KEY,"allowPrivateNetwork":true})).await;
    let products = env.admin.json(&format!("{base}/products?q=bol")).await;
    assert_eq!(products.as_array().unwrap().len(), 1);
    assert_eq!(products[0]["id"], "42");
    let categories = env.admin.json(&format!("{base}/categories")).await;
    assert_eq!(categories[0]["id"], "8");
    let changed = env
        .admin
        .send(
            Method::PUT,
            base,
            json!({"provider":"prestashop","storeUrl":"https://other.example"}),
        )
        .await;
    assert_eq!(changed.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn shopware_connector_and_product_search(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("shop", None).await;
    let admin = &env.admin;
    let shop = fake_shop().await;
    let base = "/api/v1/spaces/shop/commerce";

    assert_eq!(admin.json(base).await, Value::Null);
    // A private address needs an explicit opt-in.
    let r = admin
        .send(
            Method::PUT,
            base,
            json!({"provider": "shopware", "storeUrl": shop, "accessKey": KEY}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    for bad in [
        json!({"provider": "magento", "storeUrl": "https://shop.example", "accessKey": KEY}),
        json!({"provider": "shopware", "storeUrl": "https://shop.example", "accessKey": "a b"}),
        json!({"provider": "shopware", "storeUrl": "https://shop.example"}),
        json!({"provider": "shopware", "storeUrl": "ftp://shop.example", "accessKey": KEY}),
    ] {
        let r = admin.send(Method::PUT, base, bad.clone()).await;
        assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    let editor = env.user("editor@example.org", "shop", "editor").await;
    let r = editor
        .send(
            Method::PUT,
            base,
            json!({"provider": "shopware", "storeUrl": "https://shop.example", "accessKey": KEY}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Searching needs a connected shop.
    assert_eq!(
        editor.get(&format!("{base}/products?q=bol")).await.status(),
        StatusCode::NOT_FOUND
    );

    let saved = admin
        .ok(
            Method::PUT,
            base,
            json!({"provider": "shopware", "storeUrl": format!("{shop}/?x=1"), "accessKey": KEY, "allowPrivateNetwork": true}),
        )
        .await;
    assert_eq!(saved["storeUrl"], shop);
    assert_eq!(saved["hasAccessKey"], true);
    assert!(!saved.to_string().contains(KEY));
    let read = editor.json(base).await;
    assert_eq!(read["provider"], "shopware");
    assert!(!read.to_string().contains(KEY));
    // The key is kept when it is not sent again.
    admin
        .ok(
            Method::PUT,
            base,
            json!({"provider": "shopware", "storeUrl": shop, "allowPrivateNetwork": true}),
        )
        .await;
    let audit = admin.json("/api/v1/spaces/shop/audit?limit=50").await;
    assert!(
        audit.to_string().contains("space.commerce_connected"),
        "{audit}"
    );
    assert!(!audit.to_string().contains(KEY));

    let categories = editor.json(&format!("{base}/categories?q=bol")).await;
    assert_eq!(
        categories,
        json!([{"id":BOL,"provider":"shopware","name":"Bols","path":"Cuisine › Bols"}])
    );
    let found = editor.json(&format!("{base}/products?q=bol")).await;
    assert_eq!(found.as_array().unwrap().len(), 1, "{found}");
    assert_eq!(found[0]["id"], BOL);
    assert_eq!(found[0]["name"], "Bol en grès");
    assert_eq!(found[0]["imageUrl"], "https://shop.test/bol.jpg");
    let all = editor.json(&format!("{base}/products")).await;
    assert_eq!(all.as_array().unwrap().len(), 2);
    let viewer = env.user("viewer@example.org", "shop", "viewer").await;
    assert_eq!(
        viewer.get(&format!("{base}/products")).await.status(),
        StatusCode::FORBIDDEN
    );

    // A wrong key surfaces as an unavailable shop, not as a CMS error.
    admin
        .ok(Method::PUT, base, json!({"provider": "shopware", "storeUrl": shop, "accessKey": "SWSCWRONGKEY00", "allowPrivateNetwork": true}))
        .await;
    assert_eq!(
        editor.get(&format!("{base}/products")).await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );

    let r = admin.send(Method::DELETE, base, json!({})).await;
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    assert_eq!(admin.json(base).await, Value::Null);
}

fn products_block(id: &str) -> Value {
    json!({"component": "products", "fields": {"heading": "Nos bols", "items": [
        {"id": "0190dddd-0000-7000-8000-000000000001", "component": "product_item", "schemaVersion": 1, "fields": {"product": {"provider": "shopware", "id": id, "label": "Bol <grès>"}}}
    ]}})
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn published_content_renders_as_an_isolated_region(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("shop", None).await;
    env.space("other", None).await;
    let admin = &env.admin;
    admin
        .ok(
            Method::POST,
            "/api/v1/spaces/shop/kits/starter/install",
            json!({}),
        )
        .await;
    let page = env.page("shop", "Boutique", "/boutique").await;
    let id = page["id"].as_str().unwrap();
    let revisions = format!("/api/v1/spaces/shop/contents/{id}/revisions");

    // The domain rejects anything but a Shopware product id.
    let r = admin
        .post(&revisions, json!({"expectedVersion": 2, "operations": [{"op": "add_block", "field": "body", "block": products_block("../../etc")}]}))
        .await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = r.text().await.unwrap();
    assert!(body.contains("invalid_product"), "{body}");

    let saved = admin
        .ok(Method::POST, &revisions, json!({"expectedVersion": 2, "operations": [{"op": "add_block", "field": "body", "block": products_block(BOL)}]}))
        .await;
    let revision = saved["revision"]
        .as_i64()
        .or(saved["version"].as_i64())
        .unwrap_or(3);
    let token = env.token("shop", "delivery", &["content:read"]).await;
    let render = |q: &str| format!("{}/delivery/v1/shop/render?slug=/boutique{q}", env.base);
    let client = Client::new();

    // Drafts are never rendered.
    let r = client
        .get(render(""))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);

    env.publish("shop", id, revision).await;
    let r = client
        .get(render(""))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["content-type"], "text/html; charset=utf-8");
    assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    let etag = r.headers()["etag"].to_str().unwrap().to_string();
    let html = r.text().await.unwrap();
    assert!(
        html.starts_with(&format!(
            "<epic-region data-epic-space=\"shop\" data-epic-content=\"{id}\""
        )),
        "{html}"
    );
    assert!(html.contains("<template shadowrootmode=\"open\"><link rel=\"stylesheet\" href=\""));
    assert!(html.contains("/sdk/epic-region.css\">"));
    assert!(
        html.contains("<div class=\"epic-root\">"),
        "no theme published: {html}"
    );
    assert!(html.contains("Hero Boutique"));
    assert!(html.contains(&format!("data-epic-product=\"{BOL}\"")));
    assert!(html.contains("<slot name=\"product-"));
    assert!(html.contains(&format!("href=\"/detail/{BOL}\">Bol &lt;grès&gt;</a>")));
    assert!(!html.contains("<grès>"));

    let r = client
        .get(render(""))
        .bearer_auth(&token)
        .header("if-none-match", &etag)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_MODIFIED);

    let plain = client
        .get(render("&shadow=0"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let plain_tag = plain.headers()["etag"].to_str().unwrap().to_string();
    let plain = plain.text().await.unwrap();
    assert!(!plain.contains("<template"));
    assert_ne!(plain_tag, etag);

    for bad in ["&field=Body", "&field=x;y", "&locale=xx-XX"] {
        let r = client
            .get(render(bad))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert!(r.status().is_client_error(), "{bad}: {}", r.status());
    }
    assert_eq!(
        client.get(render("")).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    // Space isolation: another space's token cannot render this space.
    let other = env.token("other", "delivery", &["content:read"]).await;
    let r = client
        .get(render(""))
        .bearer_auth(&other)
        .send()
        .await
        .unwrap();
    assert!(
        matches!(r.status(), StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
        "{}",
        r.status()
    );

    // A published theme wraps the blocks with validated classes and variables.
    let theme = admin
        .ok(
            Method::POST,
            "/api/v1/spaces/shop/contents",
            json!({"type": "site_theme", "name": "Thème", "path": "/globals/theme",
            "fields": {"mood": "dark", "accent": "#C0FFEE", "motion": "none"}}),
        )
        .await;
    let tid = theme["id"].as_str().unwrap();
    let t = admin
        .json(&format!("/api/v1/spaces/shop/contents/{tid}"))
        .await;
    let trev = t["revision"]
        .as_i64()
        .or(t["latestRevision"].as_i64())
        .unwrap_or(1);
    env.publish("shop", tid, trev).await;
    let html = client
        .get(render(""))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        html.contains("<div class=\"epic-root epic-theme t-mood-dark"),
        "{html}"
    );
    assert!(html.contains("t-motion-none"));
    assert!(html.contains("--t-accent:#c0ffee"));
    let html = client
        .get(render("&theme=0"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("<div class=\"epic-root\">"));
}
