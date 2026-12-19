mod common;
use common::*;
use reqwest::{Method, StatusCode};
use serde_json::json;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn bundled_projects_need_no_template_space(pool: sqlx::PgPool) {
    let env = start(pool).await;
    let admin = &env.admin;
    let base = "/api/v1/project-templates";
    let catalog = admin.json(base).await;
    assert_eq!(catalog.as_array().unwrap().len(), 3);
    for starter in catalog.as_array().unwrap() {
        let key = starter["key"].as_str().unwrap();
        let space = admin
            .ok(
                Method::POST,
                &format!("{base}/{key}/create"),
                json!({"name":key,"organization":"acme","locales":["fr-FR"]}),
            )
            .await;
        assert_eq!(space["slug"], key);
        let root = format!("/api/v1/spaces/{key}");
        let templates = admin.json(&format!("{root}/templates")).await;
        assert_eq!(templates.as_array().unwrap().len(), 7);
        let drafts = admin.json(&format!("{root}/contents")).await;
        let items = drafts["data"].as_array().unwrap();
        let pages = starter["pages"].as_array().unwrap();
        assert_eq!(items.len(), pages.len());
        for sample in pages {
            let row = items.iter().find(|r| r["name"] == sample["name"]).unwrap();
            assert_eq!(row["state"], "draft");
            let doc = admin
                .json(&format!("{root}/contents/{}", row["id"].as_str().unwrap()))
                .await;
            assert_eq!(
                doc["document"]["fields"]["body"][0]["component"],
                sample["fields"]["body"][0]["component"]
            );
        }
    }
    let owner = env.user("owner@example.org", "blog", "owner").await;
    assert_eq!(owner.get(base).await.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        owner
            .post(
                &format!("{base}/blog/create"),
                json!({"name":"blocked","organization":"acme","locales":["fr-FR"]})
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
}
