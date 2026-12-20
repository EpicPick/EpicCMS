mod common;
use epiccms_persistence::{request_scope, select_space};
use uuid::Uuid;

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn restricted_connection_reuse(owner: sqlx::PgPool) {
    // This NOLOGIN role exists only for this isolated database test.
    let role = format!("rls_{}", Uuid::now_v7().simple());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE ROLE {role} NOLOGIN;
        GRANT USAGE ON SCHEMA public TO {role};
        GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA public TO {role}"
    )))
    .execute(&owner)
    .await
    .unwrap();
    let opts = (*owner.connect_options())
        .clone()
        .options([("role", role.as_str())]);
    let restricted = epiccms_persistence::connect_rls(opts, 2).await.unwrap();
    let env = common::start(restricted.clone()).await;
    let a = env.space("alpha", Some("http://localhost:4000/")).await;
    let b = env.space("beta", None).await;
    let page = env.page("alpha", "A", "/a").await;
    env.page("beta", "B", "/b").await;
    let id = page["id"].as_str().unwrap();
    let token = env.token("alpha", "delivery", &[]).await;
    let path = format!("/delivery/v1/alpha/contents/{id}");
    assert_eq!(
        env.delivery(&token, &path).await.0,
        reqwest::StatusCode::NOT_FOUND
    );
    let preview = env
        .admin
        .ok(
            reqwest::Method::POST,
            "/api/v1/spaces/alpha/preview-sessions",
            serde_json::json!({"contentId":id}),
        )
        .await;
    assert_eq!(
        env.delivery(
            preview["token"].as_str().unwrap(),
            &format!("/preview/v1/alpha/contents/{id}")
        )
        .await
        .0,
        reqwest::StatusCode::OK
    );
    env.publish("alpha", id, 2).await;
    assert_eq!(env.delivery(&token, &path).await.0, reqwest::StatusCode::OK);
    let a: Uuid = serde_json::from_value(a["id"].clone()).unwrap();
    let b: Uuid = serde_json::from_value(b["id"].clone()).unwrap();
    let db = &restricted;
    let concurrent = |id| {
        request_scope(async move {
            select_space(id);
            let mut tx = db.begin().await.unwrap();
            tokio::task::yield_now().await;
            let rows: Vec<Uuid> = sqlx::query_scalar("SELECT space_id FROM content_items")
                .fetch_all(&mut *tx)
                .await
                .unwrap();
            assert_eq!(rows, vec![id]);
            tx.rollback().await.unwrap();
        })
    };
    tokio::join!(concurrent(a), concurrent(b));
    let pinned = restricted.acquire().await.unwrap();
    for id in [Some(a), None, Some(b), Some(a), None] {
        request_scope(async {
            if let Some(id) = id {
                select_space(id)
            }
            let rows: Vec<Uuid> = sqlx::query_scalar("SELECT space_id FROM content_items")
                .fetch_all(&restricted)
                .await
                .unwrap();
            assert_eq!(rows, id.into_iter().collect::<Vec<_>>());
            if id == Some(a) {
                let err = sqlx::query(
                    "INSERT INTO redirects(id,space_id,from_path,to_path) VALUES($1,$2,'/a','/b')",
                )
                .bind(Uuid::now_v7())
                .bind(b)
                .execute(&restricted)
                .await
                .unwrap_err();
                assert_eq!(
                    err.as_database_error().unwrap().code().as_deref(),
                    Some("42501")
                );
            }
        })
        .await;
    }
    drop(pinned);
    restricted.close().await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP OWNED BY {role}; DROP ROLE {role}"
    )))
    .execute(&owner)
    .await
    .unwrap();
}
