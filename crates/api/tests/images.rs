//! Framing: focal point of a media, override and format of one use, Delivery and copies.
mod common;
use reqwest::{Method, StatusCode};
use serde_json::json;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn focal_point_reaches_the_site_and_follows_copies(pool: sqlx::PgPool) {
    let env = common::start(pool).await;
    env.space("alpha", None).await;
    let a = &env.admin;
    let page = env.page("alpha", "Accueil", "/accueil").await;
    let ticket = a
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/assets/uploads",
            json!({"filename":"photo.png","mime":"image/png"}),
        )
        .await;
    let asset = ticket["asset"]["id"].as_str().unwrap();
    let path = format!("/api/v1/spaces/alpha/assets/{asset}");
    let upload = reqwest::Client::new()
        .put(format!("{}{path}/content", env.base))
        .header("x-upload-token", ticket["uploadToken"].as_str().unwrap())
        .body(include_bytes!("../../../tests/fixtures/sample-photo.png").to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(upload.status(), StatusCode::NO_CONTENT);
    a.ok(Method::POST, &format!("{path}/complete"), json!({}))
        .await;
    assert!(a.json(&path).await.get("focus").is_none());

    let refused = a.patch(&path, json!({"focus":{"x":1.2,"y":0}})).await;
    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let focus = json!({"x":0.2,"y":0.75});
    a.ok(Method::PATCH, &path, json!({"focus":focus})).await;
    // another field keeps it
    let kept = a
        .ok(Method::PATCH, &path, json!({"alt":{"fr-FR":"Bois"}}))
        .await;
    assert_eq!(kept["focus"], focus);

    let id = page["id"].as_str().unwrap();
    let content = format!("/api/v1/spaces/alpha/contents/{id}");
    let block = &page["document"]["fields"]["body"][0]["id"];
    let set = |version: i64, value: serde_json::Value| {
        json!({"expectedVersion":version,"operations":[
            {"op":"set_field","block_id":block,"field":"image","value":value}]})
    };
    let version = a.json(&content).await["version"].as_i64().unwrap();
    let own = json!({"assetId":asset,"ratio":"1:1","focus":{"x":1,"y":0.5}});
    a.ok(
        Method::POST,
        &format!("{content}/revisions"),
        set(version, own.clone()),
    )
    .await;
    let bad = a
        .post(
            &format!("{content}/revisions"),
            set(version + 1, json!({"assetId":asset,"ratio":"7:1"})),
        )
        .await;
    assert!(!bad.status().is_success());

    let copy = a
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/duplicate",
            json!({"name":"copie","includeContents":true}),
        )
        .await;
    assert_eq!(copy["assets"], 1);
    let assets = a.json("/api/v1/spaces/copie/assets").await;
    assert_eq!(assets["data"][0]["focus"], focus);

    let version = a.json(&content).await["version"].as_i64().unwrap();
    env.publish("alpha", id, version).await;
    let token = env.token("alpha", "delivery", &["delivery:read"]).await;
    let (_, live) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/accueil")
        .await;
    assert_eq!(live["data"]["references"]["assets"][asset]["focus"], focus);
    assert_eq!(live["data"]["content"]["body"][0]["fields"]["image"], own);

    let reset = a.ok(Method::PATCH, &path, json!({"focus":null})).await;
    assert!(reset.get("focus").is_none());
}
