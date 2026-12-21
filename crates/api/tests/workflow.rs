mod common;
use common::*;
use epiccms_worker::{WorkerConfig, tick};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

const FLOW: &str = "/api/v1/spaces/alpha/workflow";
fn workflow() -> Value {
    json!({"version":0,"steps":[
        {"key":"draft","label":"Brouillon","roles":["owner","publisher"]},
        {"key":"review","label":"Relecture","roles":["editor","owner"]},
        {"key":"ready","label":"Validé","roles":["publisher","owner"]}
    ]})
}
fn transition(from: &str, to: &str) -> Value {
    json!({"from":from,"to":to,"locale":"fr-FR","expectedVersion":2,"workflowVersion":1})
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn campaign_validation_is_independent(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let a = &env.admin;
    let p = env.page("alpha", "Page", "/page").await;
    let id = p["id"].as_str().unwrap();
    let page = format!("/api/v1/spaces/alpha/contents/{id}");
    let campaigns = "/api/v1/spaces/alpha/campaigns";
    let c = a
        .ok(Method::POST, campaigns, json!({"name":"Campaign"}))
        .await;
    let cid = c["id"].as_str().unwrap();
    a.ok(
        Method::PUT,
        &format!("{campaigns}/{cid}/items"),
        json!({"contentId":id}),
    )
    .await;
    a.ok(Method::POST, FLOW, workflow()).await;
    let publish = format!("{campaigns}/{cid}/publish");
    assert_eq!(
        a.post(&publish, json!({})).await.status(),
        StatusCode::CONFLICT
    );
    let transitions = format!("{page}/transitions?campaignId={cid}");
    a.ok(Method::POST, &transitions, transition("draft", "review"))
        .await;
    a.ok(Method::POST, &transitions, transition("review", "ready"))
        .await;
    assert_eq!(a.json(&page).await["workflowState"], "draft");
    a.ok(Method::POST, &publish, json!({})).await;
}
fn schedule() -> Value {
    let future = time::OffsetDateTime::now_utc() + time::Duration::hours(1);
    json!({"revision":2,"publishAt":future.format(&time::format_description::well_known::Rfc3339).unwrap()})
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn roles_revision_locale_and_legacy_guards(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let editor = env.user("reviewer@example.org", "alpha", "editor").await;
    let publisher = env.user("boss@example.org", "alpha", "publisher").await;
    let page = env.page("alpha", "Page", "/page").await;
    let id = page["id"].as_str().unwrap();
    let base = format!("/api/v1/spaces/alpha/contents/{id}");
    let next = format!("{base}/transitions");
    let publish = format!("{base}/publish");
    let admin = &env.admin;
    admin
        .ok(
            Method::POST,
            &format!("{base}/translations"),
            json!({"sourceLocale":"fr-FR","targetLocale":"en-GB"}),
        )
        .await;
    assert_eq!(
        editor.post(FLOW, workflow()).await.status(),
        StatusCode::FORBIDDEN
    );
    let mut invalid = workflow();
    invalid["steps"][2]["roles"] = json!(["editor"]);
    assert_eq!(
        admin.post(FLOW, invalid).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(admin.ok(Method::POST, FLOW, workflow()).await["version"], 1);
    assert_eq!(
        admin.post(FLOW, workflow()).await.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        admin.json("/api/v1/spaces/beta/workflow").await["steps"],
        json!([])
    );
    assert_eq!(
        admin
            .post(
                &next.replace("alpha", "beta"),
                transition("draft", "review")
            )
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        editor
            .patch(&base, json!({"workflowState":"ready"}))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    editor
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/publication-requests",
            json!({"contentId":id,"revision":2}),
        )
        .await;
    assert_eq!(admin.json(&base).await["workflowState"], "draft");
    assert_eq!(
        admin.post(&publish, json!({"revision":2})).await.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        admin
            .post(&format!("{base}/schedule"), schedule())
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        publisher
            .post(&next, transition("draft", "ready"))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        editor
            .ok(Method::POST, &next, transition("draft", "review"))
            .await["workflowState"],
        "review"
    );
    assert_eq!(
        editor
            .post(&next, transition("draft", "review"))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        editor
            .post(&next, transition("review", "ready"))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    publisher
        .ok(Method::POST, &next, transition("review", "draft"))
        .await;
    editor
        .ok(Method::POST, &next, transition("draft", "review"))
        .await;
    publisher
        .ok(Method::POST, &next, transition("review", "ready"))
        .await;
    let history = admin.json(&format!("{base}/discussion")).await;
    assert_eq!(history["events"].as_array().unwrap().len(), 4);
    assert_eq!(history["events"][0]["kind"], "transition");
    assert_eq!(history["events"][0]["message"], "review → ready");
    assert_eq!(history["events"][0]["revision"], 2);
    assert_eq!(
        admin.post(&publish, json!({"revision":1})).await.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        admin
            .post(&publish, json!({"revision":1,"locale":"en-GB"}))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    env.publish("alpha", id, 2).await;
    let mut changed = workflow();
    changed["version"] = json!(1);
    changed["steps"][1]["label"] = json!("Client");
    admin.ok(Method::POST, FLOW, changed).await;
    let current = admin.json(&base).await;
    assert_eq!(current["workflowState"], "draft");
    assert_eq!(current["publishedVersion"], 2);
    assert_eq!(
        editor
            .post(&next, transition("draft", "review"))
            .await
            .status(),
        StatusCode::CONFLICT
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn scheduler_rechecks_review_on_the_exact_revision(pool: sqlx::PgPool) {
    let env = start(pool).await;
    let space = env.space("alpha", None).await;
    let sid = space["id"].as_str().unwrap().parse::<Uuid>().unwrap();
    let admin = &env.admin;
    admin.ok(Method::POST, FLOW, workflow()).await;
    let mut pages = vec![];
    for path in ["/edited", "/approved"] {
        let page = env.page("alpha", "Page", path).await;
        let base = format!(
            "/api/v1/spaces/alpha/contents/{}",
            page["id"].as_str().unwrap()
        );
        let next = format!("{base}/transitions");
        admin
            .ok(Method::POST, &next, transition("draft", "review"))
            .await;
        admin
            .ok(Method::POST, &next, transition("review", "ready"))
            .await;
        admin
            .ok(Method::POST, &format!("{base}/schedule"), schedule())
            .await;
        pages.push(base);
    }
    assert_eq!(
        admin
            .post(FLOW, json!({"version":1,"steps":[]}))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    let edited = &pages[0];
    admin.ok(Method::POST,&format!("{edited}/revisions"),json!({"expectedVersion":2,"operations":[{"op":"set_field","field":"title","value":"New draft"}]})).await;
    assert_eq!(admin.json(edited).await["workflowState"], "draft");
    assert_eq!(
        admin
            .post(
                &format!("{edited}/transitions"),
                transition("draft", "review")
            )
            .await
            .status(),
        StatusCode::CONFLICT
    );
    sqlx::query("UPDATE publication_schedules SET publish_at=now() WHERE space_id=$1")
        .bind(sid)
        .execute(&env.app.db)
        .await
        .unwrap();
    tick(&env.app, &WorkerConfig::default()).await.unwrap();
    assert!(admin.json(edited).await["publishedVersion"].is_null());
    assert_eq!(
        admin.json(&format!("{edited}/schedule")).await["failure"],
        "conflict"
    );
    assert_eq!(admin.json(&pages[1]).await["publishedVersion"], 2);
    admin
        .ok(Method::POST, FLOW, json!({"version":1,"steps":[]}))
        .await;
    assert_eq!(admin.json(FLOW).await["steps"], json!([]));
}
