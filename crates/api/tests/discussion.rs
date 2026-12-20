mod common;
use common::*;
use reqwest::StatusCode;
use serde_json::json;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn private_discussion_and_receipts(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    let uid = editor.json("/api/v1/auth/session").await["user"]["id"].clone();
    let viewer = env.user("viewer@example.org", "alpha", "viewer").await;
    let page = env.page("alpha", "Page", "/page").await;
    let id = page["id"].as_str().unwrap();
    let url = format!("/api/v1/spaces/alpha/contents/{id}/discussion");
    let inbox = "/api/v1/spaces/alpha/notifications";
    let assign = json!({"locale":"fr-FR","expectedVersion":2,"kind":"assign","recipientId":uid});
    let other = env.user("other@example.org", "beta", "editor").await;
    let mut invalid = assign.clone();
    invalid["recipientId"] = other.json("/api/v1/auth/session").await["user"]["id"].clone();
    assert_eq!(
        env.admin.post(&url, invalid).await.status(),
        StatusCode::NOT_FOUND
    );
    let token = env.token("alpha", "management", &["content:read"]).await;
    assert_eq!(
        reqwest::Client::new()
            .get(format!("{}{url}", env.base))
            .bearer_auth(token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        viewer.post(&url, assign.clone()).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.admin.post(&url, assign.clone()).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        env.admin.post(&url, assign).await.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        env.admin.get(&url.replace("alpha", "beta")).await.status(),
        StatusCode::NOT_FOUND
    );
    let event = editor.json(inbox).await[0]["id"].clone();
    assert!(env.admin.json(inbox).await.as_array().unwrap().is_empty());
    let read = format!("{inbox}/{}/read", event.as_str().unwrap());
    assert!(editor.post(&read, json!({})).await.status().is_success());
    assert_eq!(editor.json(inbox).await, json!([]));
    let mut req = json!({"locale":"fr-FR","expectedVersion":2,"expectedEvent":event,"kind":"correction","message":"Titre à revoir"});
    assert!(
        env.admin
            .post(&url, req.clone())
            .await
            .status()
            .is_success()
    );
    let thread = editor.json(&url).await;
    assert_eq!(thread["correctionPending"], true);
    assert_eq!(editor.json(inbox).await[0]["message"], "Titre à revoir");
    req["kind"] = json!("resolved");
    req["expectedEvent"] = thread["events"][0]["id"].clone();
    assert!(editor.post(&url, req).await.status().is_success());
    assert_eq!(viewer.json(&url).await["correctionPending"], false);
}
