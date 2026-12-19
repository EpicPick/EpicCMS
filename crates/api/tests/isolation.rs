//! Tenant isolation: no cross-space reads or writes, by users, tokens or forged ids.
mod common;
use common::*;
use reqwest::{Client, Method, StatusCode};
use serde_json::json;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn spaces_are_isolated(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let alice = env.user("alice@test.local", "alpha", "editor").await;
    let a_page = env.page("alpha", "A", "/a").await;
    let b_page = env.page("beta", "B", "/b").await;
    let a_id = a_page["id"].as_str().unwrap();
    let b_id = b_page["id"].as_str().unwrap();
    env.publish("beta", b_id, 2).await;

    // a member of alpha does not see beta at all (404, not 403: no existence leak)
    let spaces = alice.json("/api/v1/spaces").await;
    assert_eq!(spaces.as_array().unwrap().len(), 1);
    assert_eq!(
        alice.get("/api/v1/spaces/beta").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        alice
            .get(&format!("/api/v1/spaces/beta/contents/{b_id}"))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    // IDOR: beta's content id through alpha's route
    assert_eq!(
        alice
            .get(&format!("/api/v1/spaces/alpha/contents/{b_id}"))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let r = alice.post(&format!("/api/v1/spaces/alpha/contents/{b_id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "field": "title", "value": "pwned"}]})).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    // relation to a content of another space is rejected
    let r = alice
        .post(&format!("/api/v1/spaces/alpha/contents/{a_id}/revisions"), json!({"expectedVersion": 2, "operations": [{"op": "set_field", "field": "related", "value": [{"contentId": b_id}]}]}))
        .await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body: serde_json::Value = r.json().await.unwrap();
    assert_eq!(body["errors"][0]["code"], "unknown_content");

    // tokens are bound to their space
    let a_delivery = env.token("alpha", "delivery", &[]).await;
    let (s, _) = env
        .delivery(&a_delivery, "/delivery/v1/beta/content?slug=/b")
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = env
        .delivery(&a_delivery, &format!("/delivery/v1/alpha/contents/{b_id}"))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let a_mgmt = env
        .token("alpha", "management", &["content:read", "content:write"])
        .await;
    let r = Client::new()
        .get(format!("{}/api/v1/spaces/beta/contents", env.base))
        .bearer_auth(&a_mgmt)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    let r = Client::new()
        .get(format!("{}/api/v1/spaces/alpha/contents", env.base))
        .bearer_auth(&a_mgmt)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    // a delivery token cannot use the management API, a management token cannot use delivery
    let r = Client::new()
        .get(format!("{}/api/v1/spaces/alpha/contents", env.base))
        .bearer_auth(&a_delivery)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let (s, _) = env
        .delivery(&a_mgmt, "/delivery/v1/alpha/content?slug=/a")
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // assets of another space are invisible
    let r = alice.get("/api/v1/spaces/beta/assets").await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    // audit of beta does not leak to alpha
    let audit = env.admin.json("/api/v1/spaces/alpha/audit?limit=200").await;
    assert!(
        audit["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["targetId"] != json!(b_id))
    );
    let _ = Method::GET;
}
