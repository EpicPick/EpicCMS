mod common;
use common::*;
use epiccms_worker::{WorkerConfig, tick};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

async fn due(env: &Env, space: Uuid) {
    sqlx::query("UPDATE publication_schedules SET publish_at=now() WHERE space_id=$1")
        .bind(space)
        .execute(&env.app.db)
        .await
        .unwrap();
}

fn request() -> Value {
    let future = time::OffsetDateTime::now_utc() + time::Duration::hours(1);
    json!({"revision":2,"publishAt":future.format(&time::format_description::well_known::Rfc3339).unwrap()})
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn schedule_preserves_microseconds_and_normalizes_offset(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let page = env.page("alpha", "Date", "/date").await;
    let id = page["id"].as_str().unwrap();
    let url = format!("/api/v1/spaces/alpha/contents/{id}/schedule");
    let input = json!({"revision":2,"publishAt":"2099-01-01T00:30:00.123456+01:00"});
    assert_eq!(
        env.admin.post(&url, input).await.status(),
        StatusCode::CREATED
    );
    assert_eq!(
        env.admin.json(&url).await["publishAt"],
        "2098-12-31T23:30:00.123456Z"
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn publishes_once_without_exposing_later_edits(pool: sqlx::PgPool) {
    let env = start(pool).await;
    let space = env.space("alpha", None).await;
    let sid = space["id"].as_str().unwrap().parse().unwrap();
    let page = env.page("alpha", "Initial", "/initial").await;
    let id = page["id"].as_str().unwrap();
    let base = format!("/api/v1/spaces/alpha/contents/{id}");
    let url = format!("{base}/schedule");
    let token = env.token("alpha", "delivery", &[]).await;
    let delivery = "/delivery/v1/alpha/content?slug=/initial";
    let cfg = WorkerConfig::default();
    assert_eq!(
        env.admin.post(&url, request()).await.status(),
        StatusCode::CREATED
    );
    tick(&env.app, &cfg).await.unwrap();
    assert_eq!(
        env.delivery(&token, delivery).await.0,
        StatusCode::NOT_FOUND
    );
    env.admin.ok(Method::POST,&format!("{base}/revisions"),json!({"expectedVersion":2,"operations":[{"op":"set_field","field":"title","value":"Private"}]})).await;
    due(&env, sid).await;
    tokio::try_join!(tick(&env.app, &cfg), tick(&env.app, &cfg)).unwrap();
    let (status, result) = env.delivery(&token, delivery).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["data"]["revision"], 2);
    assert_eq!(result["data"]["name"], "Initial");
    assert!(!result.to_string().contains("Private"));
    assert_eq!(env.admin.json(&base).await["version"], 3);
    assert!(env.admin.json(&url).await.is_null());
    let count:i64=sqlx::query_scalar("SELECT count(*) FROM publication_events WHERE space_id=$1 AND item_id=$2 AND action='publish'")
        .bind(sid).bind(id.parse::<Uuid>().unwrap()).fetch_one(&env.app.db).await.unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn schedule_guards_and_revocation(pool: sqlx::PgPool) {
    let env = start(pool).await;
    let space = env.space("alpha", None).await;
    env.space("beta", None).await;
    let sid = space["id"].as_str().unwrap().parse().unwrap();
    let page = env.page("alpha", "Initial", "/initial").await;
    let id = page["id"].as_str().unwrap();
    let url = format!("/api/v1/spaces/alpha/contents/{id}/schedule");
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    assert_eq!(
        editor.post(&url, request()).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.admin
            .post(&url.replace("alpha", "beta"), request())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.admin
            .post(
                &url,
                json!({"revision":2,"publishAt":"2000-01-01T10:00:00Z"})
            )
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut stale = request();
    stale["revision"] = json!(1);
    assert_eq!(
        env.admin.post(&url, stale).await.status(),
        StatusCode::CONFLICT
    );
    let job = env.admin.ok(Method::POST, &url, request()).await;
    assert_eq!(
        env.admin.post(&url, request()).await.status(),
        StatusCode::CONFLICT
    );
    let cancel = format!("{url}/{}", job["id"].as_str().unwrap());
    assert_eq!(
        env.admin
            .send(Method::DELETE, &cancel, Value::Null)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    let publisher = env
        .user("publisher@example.org", "alpha", "publisher")
        .await;
    publisher.ok(Method::POST, &url, request()).await;
    assert_eq!(
        env.admin
            .send(Method::DELETE, &cancel, Value::Null)
            .await
            .status(),
        StatusCode::CONFLICT
    );
    sqlx::query("UPDATE memberships SET role='editor' WHERE space_id=$1 AND role='publisher'")
        .bind(sid)
        .execute(&env.app.db)
        .await
        .unwrap();
    due(&env, sid).await;
    tick(&env.app, &WorkerConfig::default()).await.unwrap();
    assert_eq!(env.admin.json(&url).await["failure"], "forbidden");
    assert!(env.admin.json(url.trim_end_matches("/schedule")).await["publishedVersion"].is_null());
    env.publish("alpha", id, 2).await;
    assert!(env.admin.json(&url).await.is_null());
}
