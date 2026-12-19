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
    send_import(session, data, confirm, false).await
}
async fn send_import(
    session: &Session,
    data: &[u8],
    confirm: Option<&str>,
    sync: bool,
) -> reqwest::Response {
    let mut req = session
        .client
        .post(format!("{}{ROUTE}?sync={sync}", session.base))
        .header("x-csrf-token", &session.csrf);
    if let Some(value) = confirm {
        req = req.header("x-import-confirm", value);
    }
    req.body(data.to_owned()).send().await.unwrap()
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn sync_protects_local_edits_and_public_revision(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let session = &env.admin;
    let mut data: Value = serde_json::from_str(SOURCE).unwrap();
    data["stories"][0]["content"]["body"][0]["_uid"] = Value::Null;
    data["stories"][0]["content"]["next"] = Value::Null;
    let english = data["stories"].as_array_mut().unwrap().pop().unwrap();
    data["stories"].as_array_mut().unwrap().pop();
    let initial = serde_json::to_vec(&data).unwrap();
    let dry: Value = upload(session, &initial, None).await.json().await.unwrap();
    let result: Value = upload(session, &initial, dry["confirmation"].as_str())
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(result["applied"], true, "{result}");
    let items = session.json("/api/v1/spaces/alpha/contents").await;
    let id = items["data"][0]["id"].as_str().unwrap();
    let path = format!("/api/v1/spaces/alpha/contents/{id}");
    let before = session.json(&path).await;
    env.publish("alpha", id, 2).await;
    let same: Value = send_import(session, &initial, None, true)
        .await
        .json()
        .await
        .unwrap();
    assert!(same["confirmation"].is_null(), "{same}");
    data["stories"][0]["content"]["title"] = json!("Source 2");
    data["stories"].as_array_mut().unwrap().push(english);
    let bytes = serde_json::to_vec(&data).unwrap();
    let skip: Value = upload(session, &bytes, None).await.json().await.unwrap();
    assert!(skip["confirmation"].is_null());
    let dry: Value = send_import(session, &bytes, None, true)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(dry["updates"], json!(["/visite/atelier [fr-FR]"]), "{dry}");
    assert_eq!(dry["translations"], 1);
    let confirmed = send_import(session, &bytes, dry["confirmation"].as_str(), true).await;
    assert_eq!(
        confirmed.status(),
        StatusCode::OK,
        "{}",
        confirmed.text().await.unwrap()
    );
    let page = session.json(&path).await;
    assert_eq!(page["version"], 3);
    assert_eq!(page["document"]["fields"]["title"], "Source 2");
    assert_eq!(
        page["document"]["fields"]["body"][0]["id"],
        before["document"]["fields"]["body"][0]["id"]
    );
    assert_eq!(
        session.json(&format!("{path}?locale=en-GB")).await["document"]["fields"]["title"],
        "The workshop"
    );
    let (status, public) = env
        .delivery(&token, "/delivery/v1/alpha/content?slug=/visite/atelier")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(public["data"]["content"]["title"], "L’atelier");
    let again: Value = send_import(session, &bytes, None, true)
        .await
        .json()
        .await
        .unwrap();
    assert!(again["confirmation"].is_null(), "{again}");
    data["stories"][0]["content"]["title"] = json!("Source 3");
    let bytes = serde_json::to_vec(&data).unwrap();
    let dry: Value = send_import(session, &bytes, None, true)
        .await
        .json()
        .await
        .unwrap();
    assert!(dry["confirmation"].is_string());
    session.ok(reqwest::Method::POST,&format!("{path}/revisions"),json!({"expectedVersion":3,"message":"Import Storyblok","operations":[{"op":"set_field","field":"title","value":"Local"}]})).await;
    assert_eq!(
        send_import(session, &bytes, dry["confirmation"].as_str(), true)
            .await
            .status(),
        StatusCode::CONFLICT
    );
    let blocked: Value = send_import(session, &bytes, None, true)
        .await
        .json()
        .await
        .unwrap();
    assert!(blocked["confirmation"].is_null());
    assert_eq!(blocked["protected"].as_array().unwrap().len(), 1);
    assert_eq!(
        session.json(&path).await["document"]["fields"]["title"],
        "Local"
    );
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
