//! Permissions, CSRF, tokens, XSS in richtext, uploads, referenced assets, SSRF.
mod common;
use common::*;
use reqwest::{Client, Method, StatusCode};
use serde_json::json;

const PNG: &[u8] = include_bytes!("../../../tests/fixtures/sample-photo.png");

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn rbac_csrf_and_tokens(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let editor = env.user("ed@test.local", "alpha", "editor").await;
    let viewer = env.user("vi@test.local", "alpha", "viewer").await;
    let publisher = env.user("pub@test.local", "alpha", "publisher").await;
    let page = env.page("alpha", "A", "/a").await;
    let id = page["id"].as_str().unwrap();

    // editor writes but cannot publish
    let r = editor.post(&format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "field": "title", "value": "Edited"}]})).await;
    assert_eq!(r.status(), StatusCode::CREATED);
    let r = editor
        .post(
            &format!("/api/v1/spaces/alpha/contents/{id}/publish"),
            json!({"revision": 3}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // viewer cannot write
    let r = viewer.post(&format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 3, "operations": [{"op": "set_field", "field": "title", "value": "x"}]})).await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // editor cannot change schemas or settings
    assert_eq!(
        editor
            .post(
                "/api/v1/spaces/alpha/components",
                json!({"schema": {"key": "x", "kind": "nested", "name": "X", "fields": []}})
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        editor
            .post(
                "/api/v1/spaces/alpha/tokens",
                json!({"kind": "delivery", "name": "t"})
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    // publisher publishes
    let r = publisher
        .post(
            &format!("/api/v1/spaces/alpha/contents/{id}/publish"),
            json!({"revision": 3}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::OK);

    // CSRF: cookie-authenticated mutation without the header is refused
    let r = editor
        .client
        .post(format!("{}/api/v1/spaces/alpha/folders", env.base))
        .json(&json!({"name": "x"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let r = editor
        .client
        .post(format!("{}/api/v1/spaces/alpha/folders", env.base))
        .header("x-csrf-token", "wrong")
        .json(&json!({"name": "x"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // unauthenticated
    assert_eq!(
        Client::new()
            .get(format!("{}/api/v1/spaces", env.base))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    // token scopes cannot exceed the creator's, and revoked tokens stop working
    let r = env
        .admin
        .post(
            "/api/v1/spaces/alpha/tokens",
            json!({"kind": "management", "name": "t", "scopes": ["members:write"]}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let created = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/tokens",
            json!({"kind": "management", "name": "ci", "scopes": ["content:read"]}),
        )
        .await;
    let secret = created["secret"].as_str().unwrap();
    let tid = created["token"]["id"].as_str().unwrap();
    let r = Client::new()
        .post(format!("{}/api/v1/spaces/alpha/contents", env.base))
        .bearer_auth(secret)
        .json(&json!({"type": "page", "name": "x"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        r.status(),
        StatusCode::FORBIDDEN,
        "content:read token cannot write"
    );
    assert_eq!(
        Client::new()
            .get(format!("{}/api/v1/spaces/alpha/contents", env.base))
            .bearer_auth(secret)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    env.admin
        .send(
            Method::DELETE,
            &format!("/api/v1/spaces/alpha/tokens/{tid}"),
            json!({}),
        )
        .await;
    assert_eq!(
        Client::new()
            .get(format!("{}/api/v1/spaces/alpha/contents", env.base))
            .bearer_auth(secret)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    // forged token
    assert_eq!(
        Client::new()
            .get(format!("{}/api/v1/spaces", env.base))
            .bearer_auth("ecms_mgt_forged")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    // wrong password
    let r = Client::new()
        .post(format!("{}/api/v1/auth/login", env.base))
        .json(&json!({"email": "ed@test.local", "password": "nope-nope-nope"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn xss_uploads_and_references(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let page = env.page("alpha", "A", "/a").await;
    let id = page["id"].as_str().unwrap();
    let block = page["document"]["fields"]["body"][0]["id"]
        .as_str()
        .unwrap();

    // richtext XSS attempts are rejected (no HTML node, no javascript: links)
    let evil = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "link", "href": "javascript:alert(1)", "content": [{"type": "text", "text": "x"}]}]}, {"type": "html", "value": "<img onerror=alert(1)>"}]});
    let r = env.admin.post(&format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "block_id": block, "field": "description", "value": evil}]})).await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    // link fields too
    let r = env.admin.post(&format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "block_id": block, "field": "cta", "value": {"kind": "url", "url": "javascript:alert(1)"}}]})).await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // forged MIME type: an HTML payload declared as PNG is rejected at completion
    let ticket = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/assets/uploads",
            json!({"filename": "evil.png", "mime": "image/png"}),
        )
        .await;
    let aid = ticket["asset"]["id"].as_str().unwrap();
    let r = Client::new()
        .put(
            ticket["uploadUrl"]
                .as_str()
                .unwrap()
                .replace("http://localhost:8080", &env.base),
        )
        .header("x-upload-token", ticket["uploadToken"].as_str().unwrap())
        .body("<html><script>alert(1)</script></html>")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    let r = env
        .admin
        .post(
            &format!("/api/v1/spaces/alpha/assets/{aid}/complete"),
            json!({}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // SVG is refused up front
    let r = env
        .admin
        .post(
            "/api/v1/spaces/alpha/assets/uploads",
            json!({"filename": "x.svg", "mime": "image/svg+xml"}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // size limit
    let r = env
        .admin
        .post(
            "/api/v1/spaces/alpha/assets/uploads",
            json!({"filename": "big.png", "size": 999_999_999}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::PAYLOAD_TOO_LARGE);
    // upload ticket cannot be reused with a wrong token
    let ticket = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/assets/uploads",
            json!({"filename": "photo.png", "mime": "image/png"}),
        )
        .await;
    let url = ticket["uploadUrl"]
        .as_str()
        .unwrap()
        .replace("http://localhost:8080", &env.base);
    let r = Client::new()
        .put(&url)
        .header("x-upload-token", "forged")
        .body(PNG.to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let r = Client::new()
        .put(&url)
        .header("x-upload-token", ticket["uploadToken"].as_str().unwrap())
        .body(PNG.to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    let aid = ticket["asset"]["id"].as_str().unwrap();
    let asset = env
        .admin
        .ok(
            Method::POST,
            &format!("/api/v1/spaces/alpha/assets/{aid}/complete"),
            json!({}),
        )
        .await;
    assert_eq!(asset["mime"], "image/png");
    assert_eq!(asset["width"], 800);
    assert_eq!(asset["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(asset["variantsPending"], true);
    let (a, b) = tokio::try_join!(
        epiccms_application::assets::variants::process_one(&env.app),
        epiccms_application::assets::variants::process_one(&env.app)
    )
    .unwrap();
    assert_ne!(a, b);
    let detail = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/assets/{aid}"))
        .await;
    assert_eq!(detail["variantsPending"], false);
    assert_eq!(detail["variants"].as_array().unwrap().len(), 2);
    let signed = epiccms_application::delivery::signed_asset_url(
        &env.app,
        "alpha",
        aid.parse().unwrap(),
        "photo.png",
    )
    .replace("http://localhost:8080", &env.base);
    for format in ["avif", "webp"] {
        let url = format!(
            "{}/delivery/v1/alpha/assets/{aid}?format={format}",
            env.base
        );
        assert_eq!(
            Client::new().get(url).send().await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
        let preview = Client::new()
            .get(format!("{signed}&format={format}"))
            .send()
            .await
            .unwrap();
        assert_eq!(preview.status(), StatusCode::OK);
        assert_eq!(preview.headers()["content-type"], format!("image/{format}"));
        assert!(
            preview.headers()["cache-control"]
                .to_str()
                .unwrap()
                .contains("private")
        );
    }

    // reference it, publish: public URL works; referenced asset cannot be deleted
    env.admin.ok(Method::POST, &format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "block_id": block, "field": "image", "value": {"assetId": aid}}]})).await;
    let r = env
        .admin
        .send(
            Method::DELETE,
            &format!("/api/v1/spaces/alpha/assets/{aid}"),
            json!({}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    // not public before publication
    let public = format!("{}/delivery/v1/alpha/assets/{aid}", env.base);
    assert_eq!(
        Client::new().get(&public).send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    env.publish("alpha", id, 3).await;
    let r = Client::new().get(&public).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["content-type"], "image/png");
    assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    let original_etag = r.headers()["etag"].clone();
    assert_eq!(r.bytes().await.unwrap().as_ref(), PNG);
    for format in ["avif", "webp"] {
        let url = format!("{public}?format={format}");
        let response = Client::new().get(&url).send().await.unwrap();
        assert_eq!(
            response.headers()["content-type"],
            format!("image/{format}")
        );
        let etag = response.headers()["etag"].clone();
        assert_ne!(etag, original_etag);
        let admin = env
            .admin
            .get(&format!(
                "/api/v1/spaces/alpha/assets/{aid}/content?format={format}"
            ))
            .await;
        assert_eq!(
            response.bytes().await.unwrap(),
            admin.bytes().await.unwrap()
        );
        assert_eq!(
            Client::new()
                .get(url)
                .header("if-none-match", etag)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_MODIFIED
        );
    }
    let token = env.token("alpha", "delivery", &[]).await;
    let (_, body) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/a")
        .await;
    assert_eq!(body["data"]["references"]["assets"][aid]["width"], 800);
    let variants = body["data"]["references"]["assets"][aid]["variants"]
        .as_array()
        .unwrap();
    assert_eq!(variants.len(), 2);
    for v in variants {
        let format = v["mime"].as_str().unwrap().strip_prefix("image/").unwrap();
        assert_eq!(
            v["url"],
            format!(
                "http://localhost:8080/delivery/v1/alpha/assets/{aid}/photo.png?format={format}"
            )
        );
    }

    // webhook SSRF guard
    for url in [
        "http://127.0.0.1:9/x",
        "https://169.254.169.254/latest/meta-data",
        "https://localhost/x",
        "https://10.0.0.1/x",
    ] {
        let r = env
            .admin
            .post(
                "/api/v1/spaces/alpha/webhooks",
                json!({"name": "w", "url": url, "events": ["content.published"]}),
            )
            .await;
        assert_eq!(
            r.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{url} should be refused"
        );
    }
    // oversized JSON body is refused
    let huge = "x".repeat(3 * 1024 * 1024);
    let r = env
        .admin
        .client
        .post(format!("{}/api/v1/spaces/alpha/folders", env.base))
        .header("x-csrf-token", &env.admin.csrf)
        .json(&json!({"name": huge}))
        .send()
        .await;
    // the server answers 413 without reading the whole body; the client may see a reset instead
    match r {
        Ok(r) => assert_eq!(r.status(), StatusCode::PAYLOAD_TOO_LARGE),
        Err(e) => assert!(
            e.is_request() || e.is_body() || e.is_connect(),
            "unexpected error {e}"
        ),
    }
}
