//! A/B tests: split changed live, anonymous counts, winner shown to everyone.
mod common;
use common::*;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};

const S: &str = "/api/v1/spaces/alpha";
const TEST: &str = "0193f6c2-7a1e-7c3b-9a1e-0000000000e1";

async fn event(env: &Env, space: &str, variant: &str, event: &str) -> StatusCode {
    Client::new()
        .post(format!(
            "{}/delivery/v1/{space}/experiments/{TEST}",
            env.base
        ))
        .body(json!({"variant":variant,"event":event}).to_string())
        .send()
        .await
        .unwrap()
        .status()
}

/// A page whose only section is a test, saved as revision 2.
async fn page(env: &Env) -> String {
    env.admin
        .ok(
            Method::POST,
            &format!("{S}/kits/starter/install"),
            json!({}),
        )
        .await;
    let p = env
        .admin
        .ok(
            Method::POST,
            &format!("{S}/contents"),
            json!({"type":"page","name":"Accueil","path":"/"}),
        )
        .await;
    let id = p["id"].as_str().unwrap().to_string();
    let variant = |field: &str, title: &str| json!({"op":"add_block","parent_id":TEST,"field":field,"block":{"component":"hero","fields":{"title":title}}});
    env.admin
        .ok(
            Method::POST,
            &format!("{S}/contents/{id}/revisions"),
            json!({"expectedVersion":1,"operations":[
            {"op":"add_block","field":"body","block":{"component":"experiment","id":TEST}},
            variant("a", "Titre A"), variant("b", "Titre B")]}),
        )
        .await;
    id
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn the_split_changes_live_and_the_winner_stays(pool: sqlx::PgPool) {
    let env = start(pool.clone()).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    let token = env.token("alpha", "delivery", &[]).await;
    let id = page(&env).await;
    let url = format!("{S}/experiments/{TEST}");
    let shown = async || {
        env.delivery(&token, "/delivery/v1/alpha/content?slug=/")
            .await
            .1["data"]["content"]["body"][0]
            .clone()
    };
    // several settings sent at once for a new test: none is lost
    let sent = async |body: Value| editor.send(Method::PUT, &url, body).await.status();
    let (one, two, three) = tokio::join!(
        sent(json!({"contentId":id,"name":"Premier"})),
        sent(json!({"contentId":id,"share":12})),
        sent(json!({"contentId":id,"note":"Idée"}))
    );
    assert_eq!([one, two, three], [StatusCode::OK; 3]);
    let created = &env.admin.json(&format!("{S}/experiments")).await[0];
    assert_eq!(
        (&created["name"], &created["share"], &created["note"]),
        (&json!("Premier"), &json!(12), &json!("Idée"))
    );
    // prepared by an editor, but not started without the right to publish
    let draft = editor
        .ok(
            Method::PUT,
            &url,
            json!({"contentId":id,"name":"Titre","goal":"click","share":30}),
        )
        .await;
    assert_eq!(draft["status"], "draft");
    assert_eq!(
        env.admin
            .send(Method::PUT, &url, json!({"action":"start"}))
            .await
            .status(),
        StatusCode::CONFLICT,
        "the page is not online"
    );
    env.publish("alpha", &id, 2).await;
    // without start, visitors only receive A, as an ordinary block
    assert_eq!(shown().await["fields"]["title"], "Titre A");
    assert_eq!(
        editor
            .send(Method::PUT, &url, json!({"action":"start"}))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    env.admin
        .ok(Method::PUT, &url, json!({"action":"start"}))
        .await;
    let block = shown().await;
    assert_eq!(
        block["experiment"],
        json!({"id":TEST,"share":30,"goal":"click"})
    );
    let (_, html) = {
        let r = Client::new()
            .get(format!("{}/delivery/v1/alpha/render?slug=/", env.base))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        (r.status(), r.text().await.unwrap())
    };
    assert!(html.contains("data-epic-share=\"30\"") && html.contains("Titre B"));
    // the new split needs no publication
    env.admin.ok(Method::PUT, &url, json!({"share":80})).await;
    assert_eq!(shown().await["experiment"]["share"], 80);
    assert_eq!(
        env.admin
            .send(Method::PUT, &url, json!({"goal":"form"}))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    for bad in [0, 100] {
        assert_eq!(
            env.admin
                .send(Method::PUT, &url, json!({"share":bad}))
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    // anonymous counts: only the goal of the test, only in its space
    for (v, e, n) in [("a", "view", 3), ("b", "view", 4), ("b", "click", 2)] {
        for _ in 0..n {
            assert_eq!(event(&env, "alpha", v, e).await, StatusCode::NO_CONTENT);
        }
    }
    event(&env, "alpha", "b", "form").await;
    event(&env, "beta", "b", "click").await;
    assert_eq!(
        event(&env, "alpha", "c", "view").await,
        StatusCode::BAD_REQUEST
    );
    let list = env.admin.json(&format!("{S}/experiments")).await;
    let t = &list[0];
    assert_eq!(
        (&t["a"]["views"], &t["b"]["views"], &t["b"]["goals"]),
        (&json!(3), &json!(4), &json!(2)),
        "{t}"
    );
    assert_eq!(t["verdict"], "collecting", "far too early");
    assert_eq!(
        env.admin.json("/api/v1/spaces/beta/experiments").await,
        json!([])
    );

    // the winner is shown at once, and nothing more is counted
    env.admin
        .ok(Method::PUT, &url, json!({"action":"finish","winner":"b"}))
        .await;
    let block = shown().await;
    assert_eq!(block["fields"]["title"], "Titre B");
    assert!(block.get("experiment").is_none());
    event(&env, "alpha", "b", "view").await;
    let list = env.admin.json(&format!("{S}/experiments")).await;
    assert_eq!(list[0]["b"]["views"], 4);
    let told: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox WHERE payload#>>'{cause,experiment}' = $1 AND payload->>'path' = '/'",
    )
    .bind(TEST)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(told, 3, "start, split, finish");
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn a_clear_winner_and_a_test_shared_by_pages(pool: sqlx::PgPool) {
    let env = start(pool.clone()).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let id = page(&env).await;
    // the test becomes a synchronised block used by another page
    let block = env.admin.json(&format!("{S}/contents/{id}")).await["document"]["fields"]["body"]
        [0]
    .clone();
    let saved = env
        .admin
        .ok(
            Method::POST,
            &format!("{S}/saved-blocks"),
            json!({"name":"Bannière","mode":"synced","blocks":[block]}),
        )
        .await;
    let source = saved["id"].as_str().unwrap();
    let test = saved["blocks"][0]["id"].as_str().unwrap();
    env.publish("alpha", source, 1).await;
    for path in ["/un", "/deux"] {
        let p = env
            .admin
            .ok(
                Method::POST,
                &format!("{S}/contents"),
                json!({"type":"page","name":path,"path":path,"fields":{"body":[
                    {"id":uuid::Uuid::now_v7(),"component":"synced_block","schemaVersion":1,"fields":{"source":{"contentId":source}}}]}}),
            )
            .await;
        env.publish("alpha", p["id"].as_str().unwrap(), 1).await;
    }
    let url = format!("{S}/experiments/{test}");
    env.admin
        .ok(
            Method::PUT,
            &url,
            json!({"contentId":source,"action":"start"}),
        )
        .await;
    for path in ["/un", "/deux"] {
        let (_, d) = env
            .delivery(&token, &format!("/delivery/v1/alpha/content?slug={path}"))
            .await;
        let b = &d["data"]["content"]["body"][0];
        assert_eq!(b["experiment"]["id"], test, "same test on both pages: {b}");
        assert_ne!(b["id"], test);
    }
    sqlx::query("INSERT INTO experiment_counts (space_id, experiment_id, phase, variant, views, goals) SELECT space_id, id, 1, v, 2000, g FROM experiments, (VALUES ('a', 100), ('b', 170)) x(v, g)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE experiments SET started_at = now() - interval '9 days'")
        .execute(&pool)
        .await
        .unwrap();
    let list: Value = env.admin.json(&format!("{S}/experiments")).await;
    assert_eq!(list[0]["verdict"], "b", "{list}");
    assert_eq!(list[0]["lift"], 0.7);
}
