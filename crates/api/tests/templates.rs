mod common;
use common::*;
use reqwest::{Method, StatusCode};
use serde_json::json;

const T: &str = "/api/v1/spaces/alpha/templates";
const KIT: &str = "/api/v1/spaces/alpha/kits/starter/install";
const DUP: &str = "/api/v1/spaces/alpha/duplicate";

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn templates_are_private_independent_and_typed(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let admin = &env.admin;
    let viewer = env.user("reader@example.org", "alpha", "viewer").await;
    let p = env.page("alpha", "Accueil", "/home").await;
    let req = json!({"name":"Ma page","from":{"contentId":p["id"]}});
    assert_eq!(
        viewer.post(T, req.clone()).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        admin
            .post("/api/v1/spaces/beta/templates", req.clone())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let t = admin.ok(Method::POST, T, req.clone()).await;
    assert_eq!(t["key"], "ma-page");
    assert_eq!(admin.post(T, req).await.status(), StatusCode::CONFLICT);
    assert_eq!(admin.json("/api/v1/spaces/beta/templates").await, json!([]));
    let create = json!({"type":"page","name":"Copie","template":t["id"]});
    assert_eq!(
        admin
            .post("/api/v1/spaces/beta/contents", create.clone())
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let path = "/api/v1/spaces/alpha/contents";
    let result = admin.ok(Method::POST, path, create).await;
    let fields = &result["document"]["fields"];
    assert_eq!(fields["title"], "Copie");
    assert_eq!(fields["body"][0]["fields"]["title"], "Hero Accueil");
    assert_ne!(
        fields["body"][0]["id"],
        p["document"]["fields"]["body"][0]["id"]
    );
    assert_eq!(
        admin
            .post(
                path,
                json!({"name":"Article","type":"article","template":"ma-page"})
            )
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let item = format!("{T}/ma-page");
    assert_eq!(
        viewer.send(Method::DELETE, &item, json!({})).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        admin.send(Method::DELETE, &item, json!({})).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(admin.json(T).await, json!([]));
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn duplicate_only_copies_project_data(pool: sqlx::PgPool) {
    let env = start(pool).await;
    let source = env.space("alpha", Some("https://example.org")).await;
    let admin = &env.admin;
    let owner = env.user("other@example.org", "alpha", "owner").await;
    env.token("alpha", "delivery", &[]).await;
    assert_eq!(
        owner.post(DUP, json!({"name":"refused"})).await.status(),
        StatusCode::FORBIDDEN
    );
    let marked = owner
        .ok(
            Method::PUT,
            "/api/v1/spaces/alpha/template",
            json!({"isTemplate":true}),
        )
        .await;
    assert_eq!(marked["isTemplate"], true);
    admin
        .ok(
            Method::PATCH,
            "/api/v1/spaces/alpha",
            json!({"guidelines":"Test","localeFallbacks":{"en-GB":"fr-FR"}}),
        )
        .await;
    let kit = admin.ok(Method::POST, KIT, json!({})).await;
    assert_eq!(kit["templates"].as_array().unwrap().len(), 7);
    assert_eq!(
        admin.ok(Method::POST, KIT, json!({})).await["templates"],
        json!([])
    );
    let p = env.page("alpha", "Accueil", "/home").await;
    let id = p["id"].as_str().unwrap();
    env.publish("alpha", id, 2).await;
    admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/webhooks",
            json!({
                "name":"Source","url":"https://example.org/hook","events":["content.published"]
            }),
        )
        .await;
    let flow = json!({"version":0,"steps":[{"key":"draft","label":"Brouillon","roles":["owner"]},{"key":"ready","label":"Validé","roles":["owner"]}]});
    admin
        .ok(Method::POST, "/api/v1/spaces/alpha/workflow", flow.clone())
        .await;
    for (name, full) in [("structure", false), ("full", true)] {
        let r = admin
            .ok(
                Method::POST,
                DUP,
                json!({"name":name,"includeContents":full}),
            )
            .await;
        assert_eq!(r["templates"], 7, "{r}");
        assert_eq!(r["space"]["organizationId"], source["organizationId"]);
        assert_eq!(r["space"]["isTemplate"], false);
        assert_eq!(r["space"]["previewUrl"], json!(null));
        assert_eq!(r["space"]["guidelines"], "Test");
        assert_eq!(r["space"]["localeFallbacks"]["en-GB"], "fr-FR");
        let base = format!("/api/v1/spaces/{name}");
        assert_eq!(
            admin.json(&format!("{base}/workflow")).await["steps"],
            flow["steps"]
        );
        assert_eq!(admin.json(&format!("{base}/tokens")).await, json!([]));
        assert_eq!(admin.json(&format!("{base}/webhooks")).await, json!([]));
        assert_eq!(
            admin
                .json(&format!("{base}/members"))
                .await
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(owner.get(&base).await.status(), StatusCode::NOT_FOUND);
        let list = admin.json(&format!("{base}/contents")).await;
        assert_eq!(list["data"].as_array().unwrap().len(), usize::from(full));
        if full {
            let item = &list["data"][0];
            assert_ne!(item["id"], id);
            assert_eq!(item["state"], "draft");
            let page = admin
                .json(&format!("{base}/contents/{}", item["id"].as_str().unwrap()))
                .await;
            assert_eq!(page["document"], p["document"]);
        }
    }
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn translated_drafts_and_template_links_follow_new_ids(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let a = &env.admin;
    let target = env.page("alpha", "Contact", "/contact").await;
    let ticket = a
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/assets/uploads",
            json!({"filename":"photo.png","mime":"image/png"}),
        )
        .await;
    let asset = ticket["asset"]["id"].as_str().unwrap();
    let asset_path = format!("/api/v1/spaces/alpha/assets/{asset}");
    let upload = reqwest::Client::new()
        .put(format!("{}{asset_path}/content", env.base))
        .header("x-upload-token", ticket["uploadToken"].as_str().unwrap())
        .body(include_bytes!("../../../tests/fixtures/sample-photo.png").to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(upload.status(), StatusCode::NO_CONTENT);
    let photo = a
        .ok(Method::POST, &format!("{asset_path}/complete"), json!({}))
        .await;
    a.ok(Method::PATCH, &asset_path, json!({"alt":{"fr-FR":"Bois"}}))
        .await;
    a.ok(Method::POST,&format!("/api/v1/spaces/alpha/contents/{}/revisions",target["id"].as_str().unwrap()),json!({
        "expectedVersion":2,"operations":[{"op":"set_field","block_id":target["document"]["fields"]["body"][0]["id"],"field":"image","value":{"assetId":asset}}]
    })).await;
    let page=a.ok(Method::POST,"/api/v1/spaces/alpha/contents",json!({"type":"page","name":"Accueil","fields":{"related":[{"contentId":target["id"]}]}})).await;
    let path = format!(
        "/api/v1/spaces/alpha/contents/{}",
        page["id"].as_str().unwrap()
    );
    a.ok(
        Method::POST,
        T,
        json!({"name":"Liens","from":{"contentId":page["id"]}}),
    )
    .await;
    let translation = a
        .ok(
            Method::POST,
            &format!("{path}/translations"),
            json!({"sourceLocale":"fr-FR","targetLocale":"en-GB","path":"/home"}),
        )
        .await;
    a.ok(Method::POST,&format!("{path}/revisions"),json!({"locale":"en-GB","expectedVersion":translation["version"],"operations":[{"op":"set_field","field":"title","value":"Home"}]})).await;
    let empty = a.ok(Method::POST, DUP, json!({"name":"empty"})).await;
    assert_eq!(empty["templates"], 0);
    assert_eq!(empty["assets"], 0);
    let full = a
        .ok(
            Method::POST,
            DUP,
            json!({"name":"full","includeContents":true}),
        )
        .await;
    assert_eq!(full["templates"], 1);
    assert_eq!(full["assets"], 1);
    let rows = a.json("/api/v1/spaces/full/contents").await;
    let find = |name: &str| {
        rows["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap()["id"]
            .as_str()
            .unwrap()
    };
    let new_id = find("Contact");
    assert_ne!(new_id, target["id"]);
    let contact = a
        .json(&format!("/api/v1/spaces/full/contents/{new_id}"))
        .await;
    let copied_asset = contact["document"]["fields"]["body"][0]["fields"]["image"]["assetId"]
        .as_str()
        .unwrap();
    assert_ne!(copied_asset, asset);
    let copied = a
        .json(&format!("/api/v1/spaces/full/assets/{copied_asset}"))
        .await;
    assert_eq!(copied["alt"]["fr-FR"], "Bois");
    assert_eq!(copied["sha256"], photo["sha256"]);
    let en = a
        .json(&format!(
            "/api/v1/spaces/full/contents/{}?locale=en-GB",
            find("Accueil")
        ))
        .await;
    assert_eq!(en["document"]["fields"]["title"], "Home");
    assert_eq!(en["document"]["fields"]["related"][0]["contentId"], new_id);
    let templates = a.json("/api/v1/spaces/full/templates").await;
    assert_eq!(
        templates[0]["document"]["fields"]["related"][0]["contentId"],
        new_id
    );
}
