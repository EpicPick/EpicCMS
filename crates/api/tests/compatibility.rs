mod common;
use common::*;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn renderer_versions_gate_publication_only_in_the_configured_space(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let root = "/api/v1/spaces/alpha";
    let admin = &env.admin;
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    assert_eq!(
        editor.patch(root, json!({"siteBlocks":{}})).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        admin
            .patch(root, json!({"siteBlocks":{"hero":[0]}}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    admin
        .ok(Method::PATCH, root, json!({"siteBlocks":{"hero":[2]}}))
        .await;
    let unchanged = admin.ok(Method::PATCH, root, json!({"name":"Alpha"})).await;
    assert_eq!(unchanged["siteBlocks"], json!({"hero":[2]}));
    let doc = env.page("alpha", "Accueil", "/").await;
    let path = format!("{root}/contents/{}/publish", doc["id"].as_str().unwrap());
    for (manifest, code) in [
        (json!({"hero":[2]}), "unsupported_block_version"),
        (json!({}), "unsupported_block"),
    ] {
        admin
            .ok(Method::PATCH, root, json!({"siteBlocks":manifest}))
            .await;
        let res = admin.post(&path, json!({"revision":2})).await;
        assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            res.json::<Value>().await.unwrap()["errors"][0]["code"],
            code
        );
    }
    let other = env.page("beta", "Accueil", "/").await;
    env.publish("beta", other["id"].as_str().unwrap(), 2).await;
    admin
        .ok(Method::PATCH, root, json!({"siteBlocks":{"hero":[1,2]}}))
        .await;
    env.publish("alpha", doc["id"].as_str().unwrap(), 2).await;
    let changed = admin
        .ok(
            Method::PATCH,
            root,
            json!({"previewUrl":"https://example.org"}),
        )
        .await;
    assert!(changed["siteBlocks"].is_null());
}
