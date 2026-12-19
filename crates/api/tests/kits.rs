//! Component library: kit installation (idempotent, folders, extended sections) and
//! organisation of components without new schema versions.
mod common;
use common::*;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn starter_kit_installs_once_and_files_components(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let admin = &env.admin;
    let kits = admin.json("/api/v1/spaces/alpha/kits").await;
    assert_eq!(kits[0]["key"], "starter");
    let total = kits[0]["components"].as_u64().unwrap();
    assert!(total >= 50, "{kits}");
    let before = kits[0]["installed"].as_u64().unwrap();
    assert!(before > 0 && before < total);
    assert!(
        kits[0]["categories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "En-têtes")
    );

    // Editors cannot install kits.
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    assert_eq!(
        editor
            .post("/api/v1/spaces/alpha/kits/starter/install", json!({}))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        admin
            .post("/api/v1/spaces/alpha/kits/nope/install", json!({}))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );

    let r = admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/kits/starter/install",
            json!({}),
        )
        .await;
    let created = r["created"].as_array().unwrap().len() as u64;
    assert_eq!(
        created + r["skipped"].as_array().unwrap().len() as u64,
        total
    );
    assert!(r["skipped"].as_array().unwrap().iter().any(|k| k == "hero"));
    assert_eq!(r["extended"], json!(["page"]), "{r}");

    // Every component is now filed; existing ones got their folder too.
    let comps = admin.json("/api/v1/spaces/alpha/components").await;
    let comps = comps.as_array().unwrap();
    let hero = comps.iter().find(|c| c["key"] == "hero").unwrap();
    assert_eq!(hero["category"], "En-têtes");
    let pricing = comps.iter().find(|c| c["key"] == "pricing").unwrap();
    assert_eq!(pricing["category"], "Conversion");
    assert_eq!(pricing["icon"], "price");
    assert!(
        pricing["tags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t == "prix")
    );

    // Pages accept the new sections (new compatible version of `page`).
    let page_schema = admin.json("/api/v1/spaces/alpha/components/page").await;
    assert_eq!(page_schema["latestVersion"], 2);
    let page = env.page("alpha", "Tarifs", "/tarifs").await;
    let id = page["id"].as_str().unwrap();
    admin
        .ok(
            Method::POST,
            &format!("/api/v1/spaces/alpha/contents/{id}/revisions"),
            json!({"expectedVersion": 2, "operations": [{"op": "add_block", "field": "body", "block": {"component": "pricing", "fields": {"heading": "Nos offres", "items": []}}}]}),
        )
        .await;

    // Idempotent.
    let again = admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/kits/starter/install",
            json!({}),
        )
        .await;
    assert_eq!(again["created"], json!([]));
    assert_eq!(again["extended"], json!([]));
    assert_eq!(
        admin.json("/api/v1/spaces/alpha/kits").await[0]["installed"]
            .as_u64()
            .unwrap(),
        total
    );

    // Moving to a folder does not create a schema version.
    let moved = admin
        .ok(
            Method::PATCH,
            "/api/v1/spaces/alpha/components/pricing",
            json!({"category": "  Mes   blocs ", "icon": "star", "tags": ["Offre", "offre"]}),
        )
        .await;
    assert_eq!(moved["category"], "Mes blocs");
    assert_eq!(moved["tags"], json!(["offre"]));
    assert_eq!(moved["latestVersion"], 1);
    assert_eq!(
        admin
            .patch(
                "/api/v1/spaces/alpha/components/pricing",
                json!({"icon": "rocket"})
            )
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        editor
            .patch(
                "/api/v1/spaces/alpha/components/pricing",
                json!({"category": "x"})
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );

    // Export keeps folders; other spaces are untouched.
    let system = env.system();
    let access = env.app.access(&system, "alpha").await.unwrap();
    let export = epiccms_application::exchange::export_json(&env.app, &system, &access)
        .await
        .unwrap();
    let exported = export["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == "pricing")
        .unwrap()
        .clone();
    assert_eq!(exported["category"], "Mes blocs");
    let beta: Value = admin.json("/api/v1/spaces/beta/components").await;
    assert!(
        beta.as_array()
            .unwrap()
            .iter()
            .all(|c| c["key"] != "pricing")
    );
    assert!(
        beta.as_array()
            .unwrap()
            .iter()
            .all(|c| c["category"].is_null())
    );
}
