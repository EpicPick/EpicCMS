mod common;
use common::start;
use reqwest::{Method, StatusCode};
use serde_json::json;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn custom_grants_are_tenant_scoped_and_rechecked(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let roles = "/api/v1/spaces/alpha/roles";
    let admin = &env.admin;
    for bad in [
        json!({"name":"owner","scopes":[]}),
        json!({"name":"Admin bis","scopes":["members:write"]}),
        json!({"name":"Invalid","scopes":["content:publish"]}),
    ] {
        assert!(admin.post(roles, bad).await.status().is_client_error());
    }
    let mut role = admin
        .ok(
            Method::POST,
            roles,
            json!({"name":"Presse","scopes":["content:read","content:write"]}),
        )
        .await;
    let id = role["id"].as_str().unwrap().to_string();
    let email = "press@example.org";
    let user = env.user(email, "alpha", "Presse").await;
    assert_eq!(user.get(roles).await.status(), StatusCode::FORBIDDEN);
    assert!(
        admin
            .post(
                "/api/v1/spaces/beta/members",
                json!({"email":email,"role":"Presse"})
            )
            .await
            .status()
            .is_client_error()
    );
    assert_eq!(
        admin
            .send(Method::DELETE, &format!("{roles}/{id}"), json!({}))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    let page = env.page("alpha", "Accueil", "/home").await;
    let base = format!(
        "/api/v1/spaces/alpha/contents/{}",
        page["id"].as_str().unwrap()
    );
    assert_eq!(user.get(&base).await.status(), StatusCode::OK);
    let mut document = page["document"].clone();
    document["fields"]["body"] = json!([]);
    assert_eq!(
        user.post(
            &format!("{base}/revisions"),
            json!({"expectedVersion":2,"document":document})
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        user.patch(&base, json!({"archived":true})).await.status(),
        StatusCode::FORBIDDEN
    );
    env.page("beta", "Accueil", "/home").await;
    let search = "/api/v1/spaces/alpha/search?q=hero%20ACCUEIL";
    let found = user.json(search).await;
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!(found[0]["id"], page["id"]);
    assert_eq!(
        found[0]["blockId"],
        page["document"]["fields"]["body"][0]["id"]
    );
    assert_eq!(
        user.get("/api/v1/spaces/beta/search?q=accueil")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        user.post(&format!("{base}/publish"), json!({"revision":2}))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    role["scopes"] = json!(["assets:read"]);
    admin.ok(Method::POST, roles, role.clone()).await;
    assert_eq!(admin.post(roles, role).await.status(), StatusCode::CONFLICT);
    assert_eq!(user.get(&base).await.status(), StatusCode::FORBIDDEN);
    assert_eq!(user.json(search).await, json!([]));
    admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/members",
            json!({"email":email,"role":"viewer"}),
        )
        .await;
    assert_eq!(
        admin
            .send(Method::DELETE, &format!("{roles}/{id}"), json!({}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
}
