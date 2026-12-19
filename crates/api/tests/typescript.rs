mod common;
use common::*;
use reqwest::{StatusCode, header};
use serde_json::json;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn typescript_declarations_follow_the_space_schemas(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let admin = &env.admin;
    admin
        .ok(
            reqwest::Method::POST,
            "/api/v1/spaces/alpha/kits/starter/install",
            json!({}),
        )
        .await;
    let res = admin.get("/api/v1/spaces/alpha/typescript").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(
        res.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/plain")
    );
    assert!(
        res.headers()[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains("epiccms-alpha.ts")
    );
    let ts = res.text().await.unwrap();
    assert!(ts.contains("schemas of space \"alpha\""));
    assert!(ts.contains("export interface PageFields {"));
    assert!(ts.contains("export type FaqItemBlock = EpicBlock<\"faq_item\", 1, FaqItemFields>;"));
    assert!(ts.contains("  page: PageFields;"));
    assert!(ts.contains("  faq_item: [1],"));

    // A new schema version is reflected immediately.
    let hero = admin.json("/api/v1/spaces/alpha/components/hero").await;
    let mut schema = hero["schema"].clone();
    schema["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key": "badge", "type": "text"}));
    admin
        .ok(
            reqwest::Method::POST,
            "/api/v1/spaces/alpha/components/hero/versions",
            json!({"schema": schema}),
        )
        .await;
    let ts = admin
        .get("/api/v1/spaces/alpha/typescript")
        .await
        .text()
        .await
        .unwrap();
    assert!(ts.contains("export type HeroBlock = EpicBlock<\"hero\", 2, HeroFields>;"));
    assert!(ts.contains("  badge?: string;"));

    // Space isolation and scopes.
    let other = admin
        .get("/api/v1/spaces/beta/typescript")
        .await
        .text()
        .await
        .unwrap();
    assert!(other.contains("EpicBlock<\"hero\", 1, HeroFields>") && !other.contains("badge"));
    let outsider = env.user("outsider@example.org", "beta", "editor").await;
    assert_eq!(
        outsider
            .get("/api/v1/spaces/alpha/typescript")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let delivery = env.token("alpha", "delivery", &["content:read"]).await;
    let res = reqwest::Client::new()
        .get(format!("{}/api/v1/spaces/alpha/typescript", env.base))
        .bearer_auth(delivery)
        .send()
        .await
        .unwrap();
    assert!(res.status().is_client_error());
}
