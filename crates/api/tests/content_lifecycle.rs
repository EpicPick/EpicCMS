//! Phase 1 gate: schema without redeploy, full page lifecycle, drafts never public,
//! optimistic concurrency, restore, unpublish, ETag.
mod common;
use common::*;
use reqwest::{Method, StatusCode};
use serde_json::json;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn page_lifecycle_and_draft_isolation(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;

    // create a schema at runtime (no redeploy) and use it immediately
    env.admin.ok(Method::POST, "/api/v1/spaces/alpha/components", json!({"schema": {"key": "quote", "kind": "nested", "name": "Citation", "fields": [{"key": "text", "type": "textarea", "required": true}]}})).await;
    let page = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/contents",
            json!({"type": "page", "name": "Services", "path": "/services"}),
        )
        .await;
    let id = page["id"].as_str().unwrap().to_string();
    assert_eq!(page["version"], 1);
    assert_eq!(page["state"], "draft");

    // the hero is not allowed in page.body? it is; the new `quote` component is not in `allow`
    let r = env.admin.post(&format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 1, "operations": [{"op": "add_block", "field": "body", "block": {"component": "quote", "fields": {"text": "x"}}}]})).await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let saved = env.admin.ok(Method::POST, &format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 1, "operations": [{"op": "add_block", "field": "body", "block": {"component": "hero", "fields": {"title": "Version publiée"}}}]})).await;
    assert_eq!(saved["version"], 2);
    let block_id = saved["createdBlocks"][0].as_str().unwrap().to_string();

    // draft is never exposed by delivery, even by id
    let (s, _) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/services")
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = env
        .delivery(&token, &format!("/delivery/v1/alpha/contents/{id}"))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // publish exact revision 2
    let p = env.publish("alpha", &id, 2).await;
    assert_eq!(p["publishedVersion"], 2);
    let (s, body) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/services")
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        body["data"]["content"]["body"][0]["fields"]["title"],
        "Version publiée"
    );
    assert_eq!(body["data"]["revision"], 2);

    // edit the draft: published version is unchanged
    let r = env.admin.ok(Method::POST, &format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 2, "operations": [
        {"op": "set_field", "block_id": block_id, "field": "title", "value": "Brouillon secret"},
        {"op": "set_field", "field": "title", "value": "Titre privé"}
    ]})).await;
    assert_eq!(r["version"], 3);
    for path in [
        "/delivery/v1/alpha/contents",
        "/delivery/v1/alpha/content?slug=/services",
    ] {
        let (status, public) = env.delivery(&token, path).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!public.to_string().contains("Titre privé"));
    }
    let (_, body) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/services")
        .await;
    assert_eq!(
        body["data"]["content"]["body"][0]["fields"]["title"],
        "Version publiée"
    );
    let draft = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/contents/{id}"))
        .await;
    assert_eq!(draft["state"], "changed");

    // optimistic concurrency: stale version -> 409, stale If-Match -> 412
    let r = env.admin.post(&format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "field": "title", "value": "x"}]})).await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    let problem: serde_json::Value = r.json().await.unwrap();
    assert_eq!(problem["currentVersion"], 3);
    assert!(problem["requestId"].is_string());
    let r = env
        .admin
        .client
        .post(format!(
            "{}/api/v1/spaces/alpha/contents/{id}/revisions",
            env.base
        ))
        .header("x-csrf-token", &env.admin.csrf)
        .header("if-match", "\"2\"")
        .json(&json!({"operations": [{"op": "set_field", "field": "title", "value": "x"}]}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::PRECONDITION_FAILED);

    // history, diff and restore (creates a new revision, never rewrites)
    let revs = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/contents/{id}/revisions"))
        .await;
    assert_eq!(revs.as_array().unwrap().len(), 3);
    let diff = env
        .admin
        .json(&format!(
            "/api/v1/spaces/alpha/contents/{id}/compare?from=2&to=3"
        ))
        .await;
    assert_eq!(
        diff["diff"]["blocksChanged"][0]["fields"][0]["field"],
        "title"
    );
    let restored = env
        .admin
        .ok(
            Method::POST,
            &format!("/api/v1/spaces/alpha/contents/{id}/restore"),
            json!({"revision": 2, "expectedVersion": 3}),
        )
        .await;
    assert_eq!(restored["version"], 4);
    let draft = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/contents/{id}"))
        .await;
    assert_eq!(
        draft["document"]["fields"]["body"][0]["fields"]["title"],
        "Version publiée"
    );

    // ETag / 304
    let r = reqwest::Client::new()
        .get(format!(
            "{}/delivery/v1/alpha/content?slug=/services",
            env.base
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let etag = r.headers()["etag"].to_str().unwrap().to_string();
    let r = reqwest::Client::new()
        .get(format!(
            "{}/delivery/v1/alpha/content?slug=/services",
            env.base
        ))
        .bearer_auth(&token)
        .header("if-none-match", &etag)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_MODIFIED);

    // unpublish -> gone from delivery
    env.admin
        .ok(
            Method::POST,
            &format!("/api/v1/spaces/alpha/contents/{id}/unpublish"),
            json!({}),
        )
        .await;
    let (s, _) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/services")
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // audit trail recorded every step
    let audit = env.admin.json("/api/v1/spaces/alpha/audit?limit=100").await;
    let actions: Vec<&str> = audit["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    for a in [
        "content.created",
        "content.revision_created",
        "content.published",
        "content.restored",
        "content.unpublished",
        "component.created",
    ] {
        assert!(
            actions.contains(&a),
            "missing audit action {a}: {actions:?}"
        );
    }
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn publication_validates_completeness_and_locale_fallback(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let page = env.page("alpha", "Accueil", "/").await;
    let id = page["id"].as_str().unwrap();
    // empty required field: draft save allowed (warning), publication refused
    let r = env.admin.ok(Method::POST, &format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "field": "title", "value": ""}]})).await;
    assert!(!r["warnings"].as_array().unwrap().is_empty());
    let r = env
        .admin
        .post(
            &format!("/api/v1/spaces/alpha/contents/{id}/publish"),
            json!({"revision": 3}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    env.publish("alpha", id, 2).await;
    // en-GB is not translated: fallback chain resolves to fr-FR, `fallback=none` does not
    let (s, body) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/&locale=en-GB")
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["data"]["locale"], "fr-FR");
    let (s, _) = env
        .delivery(
            &token,
            "/delivery/v1/alpha/content?slug=/&locale=en-GB&fallback=none",
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // translation then publish en-GB
    let t = env
        .admin
        .ok(
            Method::POST,
            &format!("/api/v1/spaces/alpha/contents/{id}/translations"),
            json!({"sourceLocale": "fr-FR", "targetLocale": "en-GB"}),
        )
        .await;
    assert_eq!(t["locale"], "en-GB");
    // the copied draft is incomplete (empty title): complete it, then publish revision 2
    env.admin.ok(Method::POST, &format!("/api/v1/spaces/alpha/contents/{id}/revisions"), json!({"locale": "en-GB", "expectedVersion": 1, "operations": [{"op": "set_field", "field": "title", "value": "Home"}]})).await;
    let r = env
        .admin
        .post(
            &format!("/api/v1/spaces/alpha/contents/{id}/publish"),
            json!({"locale": "en-GB", "revision": 2}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::OK);
    let (_, body) = env
        .delivery(
            &token,
            "/delivery/v1/alpha/content?slug=/&locale=en-GB&fallback=none",
        )
        .await;
    assert_eq!(body["data"]["locale"], "en-GB");
    let (_, list) = env
        .delivery(&token, "/delivery/v1/alpha/contents?type=page")
        .await;
    assert_eq!(list["data"].as_array().unwrap().len(), 1);
    let (_, sitemap) = env.delivery(&token, "/delivery/v1/alpha/sitemap").await;
    assert_eq!(sitemap["data"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn schema_versioning_and_migration(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let page = env.page("alpha", "Accueil", "/").await;
    let id = page["id"].as_str().unwrap();
    let mut hero = env.admin.json("/api/v1/spaces/alpha/components/hero").await["schema"].clone();
    // compatible: add optional field (dry-run first writes nothing)
    hero["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key": "badge", "type": "text"}));
    let dry = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/components/hero/versions",
            json!({"schema": hero, "dryRun": true}),
        )
        .await;
    assert_eq!(dry["compatible"], true);
    assert!(dry["version"].is_null());
    let v2 = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/components/hero/versions",
            json!({"schema": hero}),
        )
        .await;
    assert_eq!(v2["version"], 2);
    // incompatible: remove `eyebrow`
    hero["fields"]
        .as_array_mut()
        .unwrap()
        .retain(|f| f["key"] != "eyebrow");
    let v3 = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/components/hero/versions",
            json!({"schema": hero}),
        )
        .await;
    assert_eq!(v3["compatible"], false);
    // existing content keeps v1 until explicit migration
    let doc = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/contents/{id}"))
        .await;
    assert_eq!(doc["document"]["fields"]["body"][0]["schemaVersion"], 1);
    let r = env
        .admin
        .post(
            "/api/v1/spaces/alpha/components/hero/migrate",
            json!({"fromVersion": 1, "toVersion": 3}),
        )
        .await;
    assert_eq!(
        r.status(),
        StatusCode::CONFLICT,
        "incompatible migration needs acceptDataLoss"
    );
    let plan = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/components/hero/migrate",
            json!({"fromVersion": 1, "toVersion": 3, "dryRun": true, "acceptDataLoss": true}),
        )
        .await;
    assert_eq!(plan["migrated"].as_array().unwrap().len(), 1);
    let doc = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/contents/{id}"))
        .await;
    assert_eq!(doc["version"], 2, "dry-run writes nothing");
    let done = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/components/hero/migrate",
            json!({"fromVersion": 1, "toVersion": 3, "acceptDataLoss": true}),
        )
        .await;
    assert_eq!(done["migrated"][0]["newRevision"], 3);
    let again = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/components/hero/migrate",
            json!({"fromVersion": 1, "toVersion": 3, "acceptDataLoss": true}),
        )
        .await;
    assert_eq!(again["migrated"].as_array().unwrap().len(), 0, "idempotent");
    let doc = env
        .admin
        .json(&format!("/api/v1/spaces/alpha/contents/{id}"))
        .await;
    assert_eq!(doc["document"]["fields"]["body"][0]["schemaVersion"], 3);
}
