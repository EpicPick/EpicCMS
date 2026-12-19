mod common;
use common::*;
use reqwest::StatusCode;
use serde_json::{Value, json};
use std::io::{Cursor, Write};

const SOURCE: &str = include_str!("../../../tests/fixtures/storyblok.json");
const ROUTE: &str = "/api/v1/spaces/alpha/import/storyblok";

fn archive(data: &Value, filename: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for key in ["components", "stories"] {
        zip.start_file(format!("{key}.json"), opts).unwrap();
        zip.write_all(data[key].to_string().as_bytes()).unwrap();
    }
    zip.start_file(filename, opts).unwrap();
    zip.write_all(include_bytes!("../../../tests/fixtures/sample-photo.png"))
        .unwrap();
    zip.finish().unwrap().into_inner()
}

async fn upload(session: &Session, data: &[u8], confirm: Option<&str>) -> reqwest::Response {
    let mut req = session
        .client
        .post(format!("{}{ROUTE}", session.base))
        .header("x-csrf-token", &session.csrf);
    if let Some(value) = confirm {
        req = req.header("x-import-confirm", value);
    }
    req.body(data.to_owned()).send().await.unwrap()
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn zip_dry_run_then_drafts_links_translations_and_media(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let mut data: Value = serde_json::from_str(SOURCE).unwrap();
    data["stories"][0]["content"]["body"][0]["image"] =
        json!({"filename":"https://example.org/image.png","alt":"Atelier"});
    let missing: Value = env
        .admin
        .post(ROUTE, data.clone())
        .await
        .json()
        .await
        .unwrap();
    assert!(missing["confirmation"].is_null());
    assert!(missing["errors"].to_string().contains("image.png"));
    let zip = archive(&data, "assets/image.png");
    let dry: Value = upload(&env.admin, &zip, None).await.json().await.unwrap();
    assert_eq!(dry["errors"], json!([]), "{dry}");
    assert_eq!(dry["assets"], 1);
    assert_eq!(dry["stories"], 2);
    assert_eq!(dry["translations"], 1);
    assert_eq!(dry["links"], 2);
    assert!(!dry["warnings"].as_array().unwrap().is_empty());
    let confirm = dry["confirmation"].as_str().unwrap();
    assert_eq!(
        upload(&env.admin, SOURCE.as_bytes(), Some(confirm))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    for route in ["contents", "assets", "folders"] {
        let result = env
            .admin
            .json(&format!("/api/v1/spaces/alpha/{route}"))
            .await;
        assert_eq!(result.get("data").unwrap_or(&result), &json!([]));
    }
    assert_eq!(
        env.admin
            .get("/api/v1/spaces/alpha/components/landing")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let result: Value = upload(&env.admin, &zip, Some(confirm))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(result["applied"], true, "{result}");
    let items = env.admin.json("/api/v1/spaces/alpha/contents").await;
    let rows = items["data"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{items}");
    let mut pages = vec![];
    for row in rows {
        let url = format!(
            "/api/v1/spaces/alpha/contents/{}",
            row["id"].as_str().unwrap()
        );
        let page = env.admin.json(&url).await;
        assert_eq!(page["state"], "draft");
        assert!(
            page["externalId"]
                .as_str()
                .unwrap()
                .starts_with("storyblok:")
        );
        if page["path"] == "/visite/atelier" {
            let block = &page["document"]["fields"]["body"][0];
            assert_eq!(
                block["fields"]["copy"]["content"][0]["content"][0]["marks"][0],
                "bold"
            );
            let asset = block["fields"]["image"]["assetId"].as_str().unwrap();
            let bytes = env
                .admin
                .get(&format!("/api/v1/spaces/alpha/assets/{asset}/content"))
                .await
                .bytes()
                .await
                .unwrap();
            assert_eq!(
                bytes.as_ref(),
                include_bytes!("../../../tests/fixtures/sample-photo.png")
            );
            let en = env.admin.json(&format!("{url}?locale=en-GB")).await;
            assert_eq!(en["document"]["fields"]["title"], "The workshop");
        }
        pages.push(page);
    }
    assert!(pages.iter().any(|p| p["path"] == "/visite/atelier"));
    for i in 0..2 {
        assert_eq!(
            pages[i]["document"]["fields"]["next"]["contentId"],
            pages[1 - i]["id"]
        );
    }
    assert_eq!(
        env.delivery(&token, "/delivery/v1/alpha/content?slug=/visite/atelier")
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let again: Value = upload(&env.admin, &zip, None).await.json().await.unwrap();
    assert_eq!(again["skipped"], 2);
    assert_eq!(again["assets"], 0);
    assert!(again["confirmation"].is_null());
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn permissions_invalid_inputs_and_conflicts(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let editor = env.user("sb@example.org", "alpha", "editor").await;
    let remote = format!("{ROUTE}/remote");
    let source = json!({"region":"eu","spaceId":"invalid","token":"synthetic-private-value"});
    assert_eq!(
        editor.post(&remote, source.clone()).await.status(),
        StatusCode::FORBIDDEN
    );
    let rejected = env.admin.post(&remote, source).await;
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    assert!(
        !rejected
            .text()
            .await
            .unwrap()
            .contains("synthetic-private-value")
    );
    assert_eq!(
        upload(&editor, SOURCE.as_bytes(), None).await.status(),
        StatusCode::FORBIDDEN
    );
    let mut data: Value = serde_json::from_str(SOURCE).unwrap();
    assert_eq!(
        upload(&env.admin, &archive(&data, "../escape.png"), None)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    env.page("alpha", "Occupé", "/visite/atelier").await;
    data["stories"][1]["content"]["next"] = json!({"linktype":"url","url":"javascript:alert(1)"});
    let dry: Value = env.admin.post(ROUTE, data).await.json().await.unwrap();
    assert!(dry["errors"].to_string().contains("déjà utilisé"));
    assert!(dry["errors"].to_string().contains("url must"));
    assert!(dry["confirmation"].is_null());
}
