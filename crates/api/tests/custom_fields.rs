//! Custom fields: schema checks, references of a free value, Delivery and TypeScript.
mod common;
use common::*;
use reqwest::{Method, StatusCode};
use serde_json::json;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn custom_values_are_delivered_and_their_references_stay_in_the_space(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let a = &env.admin;
    let schema = |url: &str| {
        json!({"key":"plan","name":"Plan","kind":"root","fields":[
            {"key":"map","label":"Repères","type":"custom","url":url,"settings":{"zoom":12}}]})
    };
    let components = "/api/v1/spaces/alpha/components";
    let refused = a
        .post(components, json!({"schema": schema("javascript:alert(1)")}))
        .await;
    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY);
    a.ok(
        Method::POST,
        components,
        json!({"schema": schema("/epic-fields/map.html")}),
    )
    .await;

    let foreign = env.page("beta", "Ailleurs", "/ailleurs").await;
    let target = env.page("alpha", "Atelier", "/atelier").await;
    let contents = "/api/v1/spaces/alpha/contents";
    let plan = |content: &serde_json::Value| {
        json!({"type":"plan","name":"Plan","path":"/plan",
            "fields":{"map":{"pins":[{"contentId":content,"at":[45.7,4.8]}]}}})
    };
    let other = a.post(contents, plan(&foreign["id"])).await;
    assert_eq!(other.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let problem: serde_json::Value = other.json().await.unwrap();
    assert_eq!(problem["errors"][0]["path"], "/fields/map/pins/0");
    let saved = a.ok(Method::POST, contents, plan(&target["id"])).await;
    let id = saved["id"].as_str().unwrap();

    let target_id = target["id"].as_str().unwrap();
    env.publish("alpha", target_id, target["version"].as_i64().unwrap())
        .await;
    env.publish("alpha", id, saved["version"].as_i64().unwrap())
        .await;
    let token = env.token("alpha", "delivery", &["delivery:read"]).await;
    let (status, live) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/plan&resolve=1")
        .await;
    assert_eq!(status, StatusCode::OK);
    let data = &live["data"];
    assert_eq!(
        data["content"]["map"]["pins"][0],
        json!({"contentId":target_id,"at":[45.7,4.8]})
    );
    assert_eq!(
        data["references"]["contents"][target_id]["path"],
        "/atelier"
    );
    let types = a
        .get("/api/v1/spaces/alpha/typescript")
        .await
        .text()
        .await
        .unwrap();
    assert!(types.contains("map?: unknown;"));
}
