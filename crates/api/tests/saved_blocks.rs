//! Saved copies, layouts and synchronised blocks, through the API, Delivery and Preview.
mod common;
use common::*;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

const S: &str = "/api/v1/spaces/alpha/saved-blocks";
const C: &str = "/api/v1/spaces/alpha/contents";

fn hero(title: &str) -> Value {
    json!({"id":"0193f6c2-7a1e-7c3b-9a1e-000000000001","component":"hero","schemaVersion":1,
        "fields":{"title":title}})
}

/// Saves the body of a page and returns the new revision number.
async fn body(env: &Env, id: &str, version: i64, blocks: Value) -> reqwest::Response {
    let page = env.admin.json(&format!("{C}/{id}")).await;
    let mut doc = page["document"].clone();
    doc["fields"]["body"] = blocks;
    env.admin
        .post(
            &format!("{C}/{id}/revisions"),
            json!({"expectedVersion":version,"document":doc}),
        )
        .await
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn copies_and_layouts(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let admin = &env.admin;
    let viewer = env.user("reader@example.org", "alpha", "viewer").await;
    let req = json!({"name":"Promo","blocks":[hero("Soldes")]});
    assert_eq!(
        viewer.post(S, req.clone()).await.status(),
        StatusCode::FORBIDDEN
    );
    let copy = admin.ok(Method::POST, S, req).await;
    assert_eq!(copy["mode"], "copy");
    assert_eq!(copy["blocks"][0]["fields"]["title"], "Soldes");
    assert_ne!(copy["blocks"][0]["id"], hero("")["id"], "fresh block ids");
    let layout = admin
        .ok(
            Method::POST,
            S,
            json!({"name":"Gabarit","mode":"layout","blocks":[hero("Soldes"), hero("Autre")]}),
        )
        .await;
    assert_eq!(layout["blocks"].as_array().unwrap().len(), 2);
    assert!(layout["blocks"][0]["fields"].get("title").is_none());
    for blocks in [
        json!([]),
        json!([{"id":"0193f6c2-7a1e-7c3b-9a1e-000000000001","component":"nope","schemaVersion":1,"fields":{}}]),
    ] {
        assert_eq!(
            admin
                .post(S, json!({"name":"x","blocks":blocks}))
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(viewer.json(S).await.as_array().unwrap().len(), 2);
    let other = "/api/v1/spaces/beta/saved-blocks";
    assert_eq!(admin.json(other).await, json!([]));
    let id = copy["id"].as_str().unwrap();
    assert_eq!(
        admin
            .send(Method::DELETE, &format!("{other}/{id}"), json!({}))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        admin
            .send(Method::DELETE, &format!("{S}/{id}"), json!({}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(admin.json(S).await.as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn a_synced_block_follows_its_published_source(pool: sqlx::PgPool) {
    let env = start(pool.clone()).await;
    env.space("alpha", Some("http://localhost:4000/")).await;
    let admin = &env.admin;
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    let req = json!({"name":"Bannière","mode":"synced","blocks":[hero("Avant")]});
    // the first one installs two components: it needs the right to change schemas
    assert_eq!(
        editor.post(S, req.clone()).await.status(),
        StatusCode::CONFLICT
    );
    let source = admin.ok(Method::POST, S, req.clone()).await;
    editor.ok(Method::POST, S, req).await;
    let sid = source["id"].as_str().unwrap();
    assert_eq!(source["published"], false);

    let instance = "0193f6c2-7a1e-7c3b-9a1e-0000000000aa";
    let synced = json!([{"id":instance,"component":"synced_block","schemaVersion":1,
        "fields":{"source":{"contentId":sid}}}]);
    let page = env.page("alpha", "Accueil", "/accueil").await;
    let id = page["id"].as_str().unwrap();
    let v = page["version"].as_i64().unwrap();
    // an existing page type accepts it without a new schema version
    assert_eq!(
        body(&env, id, v, synced.clone()).await.status(),
        StatusCode::CREATED
    );
    // the draft preview shows a source that was never published
    let session = admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/preview-sessions",
            json!({"contentId":id}),
        )
        .await;
    let (_, preview) = env
        .delivery(
            session["token"].as_str().unwrap(),
            &format!("/preview/v1/alpha/contents/{id}"),
        )
        .await;
    let block = &preview["data"]["content"]["body"][0];
    assert_eq!(block["id"], instance);
    assert_eq!(block["component"], "hero");
    assert_eq!(block["fields"]["title"], "Avant");

    let campaigns = "/api/v1/spaces/alpha/campaigns";
    let group = admin
        .ok(Method::POST, campaigns, json!({"name":"Preview"}))
        .await;
    let items = format!("{campaigns}/{}/items", group["id"].as_str().unwrap());
    admin.ok(Method::PUT, &items, json!({"contentId":id})).await;
    let session = admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/preview-sessions",
            json!({"contentId":id,"campaignId":group["id"]}),
        )
        .await;
    let token = session["token"].as_str().unwrap();
    let url = format!("/preview/v1/alpha/contents/{id}");
    let (status, outside) = env.delivery(token, &url).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!outside.to_string().contains("Avant"));
    admin
        .ok(Method::PUT, &items, json!({"contentId":sid}))
        .await;
    assert_eq!(
        env.delivery(token, &url).await.1["data"]["content"]["body"][0]["fields"]["title"],
        "Avant"
    );

    // publishing the page requires a published source
    let publish = format!("{C}/{id}/publish");
    let refused = admin.post(&publish, json!({"revision":v + 1})).await;
    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.json::<Value>().await.unwrap()["errors"][0]["code"],
        "unpublished_synced_block"
    );
    env.publish("alpha", sid, 1).await;
    env.publish("alpha", id, v + 1).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let path = "/delivery/v1/alpha/content?slug=/accueil";
    let title = |d: &Value| d["data"]["content"]["body"][0]["fields"]["title"].clone();
    let (_, d) = env.delivery(&token, path).await;
    assert_eq!(title(&d), "Avant");
    assert_eq!(d["data"]["references"]["contents"], json!({}));
    // a source is not a page
    let (_, map) = env.delivery(&token, "/delivery/v1/alpha/sitemap").await;
    assert_eq!(map["data"].as_array().unwrap().len(), 1, "{map}");

    // a draft of the source stays private until it is published
    assert_eq!(
        body(&env, sid, 1, json!([hero("Après")])).await.status(),
        StatusCode::CREATED
    );
    assert_eq!(title(&env.delivery(&token, path).await.1), "Avant");
    let listed = admin.json(S).await;
    let row = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == sid)
        .unwrap();
    assert_eq!(
        (&row["changed"], &row["pages"], &row["published"]),
        (&json!(true), &json!(1), &json!(true))
    );
    let usage = admin.json(&format!("{S}/{sid}/usages")).await;
    assert_eq!(usage[0]["path"], "/accueil");
    assert_eq!(usage[0]["published"], true);
    env.publish("alpha", sid, 2).await;
    assert_eq!(title(&env.delivery(&token, path).await.1), "Après");
    // page caches keyed by path are told about the page itself
    let told: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox WHERE event_type = 'content.published'
           AND payload->>'path' = '/accueil' AND payload#>>'{cause,sharedBlock}' = $1",
    )
    .bind(sid)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(told, 1);

    // used sources cannot be deleted, nor contain one another
    let del = format!("{S}/{sid}");
    assert_eq!(
        admin.send(Method::DELETE, &del, json!({})).await.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        body(&env, sid, 2, synced).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    // unpublishing the source removes the section everywhere
    admin
        .ok(Method::POST, &format!("{C}/{sid}/unpublish"), json!({}))
        .await;
    let (status, d) = env.delivery(&token, path).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(d["data"]["content"]["body"], json!([]));
}
