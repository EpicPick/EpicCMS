//! Campaigns: grouped start, previous versions put back, failures and overlaps.
mod common;
use common::*;
use epiccms_worker::{WorkerConfig, tick};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

const C: &str = "/api/v1/spaces/alpha/campaigns";
const P: &str = "/api/v1/spaces/alpha/contents";

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn undated_group(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let c = env.admin.ok(Method::POST, C, json!({"name":"Now"})).await;
    let url = format!("{C}/{}", c["id"].as_str().unwrap());
    let mut ids = Vec::new();
    for path in ["/one", "/two", "/three"] {
        let p = env.page("alpha", path, path).await;
        let id = p["id"].as_str().unwrap();
        if path != "/two" {
            env.publish("alpha", id, 2).await;
        }
        set_title(&env, id, "Group").await;
        env.admin
            .ok(
                Method::PUT,
                &format!("{url}/items"),
                json!({"contentId":id}),
            )
            .await;
        ids.push(id.to_owned());
    }
    assert_eq!(
        env.admin
            .post(&format!("{url}/schedule"), json!({}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    env.admin
        .ok(Method::POST, &format!("{url}/publish"), json!({}))
        .await;
    for path in ["/one", "/two", "/three"] {
        assert_eq!(online(&env, &token, path).await.unwrap(), "Group");
    }
    let v = set_title(&env, &ids[2], "Manual").await;
    env.publish("alpha", &ids[2], v).await;
    let ended = env
        .admin
        .ok(Method::POST, &format!("{url}/stop"), json!({}))
        .await;
    assert!(
        ended["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["contentId"] == ids[2] && i["preserved"] == true)
    );
    assert_eq!(online(&env, &token, "/one").await.unwrap(), "Hero /one");
    assert_eq!(online(&env, &token, "/two").await, None);
    assert_eq!(online(&env, &token, "/three").await.unwrap(), "Manual");
}

fn at(hours: i64) -> String {
    (OffsetDateTime::now_utc() + Duration::hours(hours))
        .format(&Rfc3339)
        .unwrap()
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn independent_heads(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let p = env.page("alpha", "Page", "/page").await;
    let id = p["id"].as_str().unwrap();
    env.publish("alpha", id, 2).await;
    let c = env
        .admin
        .ok(Method::POST, C, json!({"name":"Branch"}))
        .await;
    let cid = c["id"].as_str().unwrap();
    env.admin
        .ok(
            Method::PUT,
            &format!("{C}/{cid}/items"),
            json!({"contentId":id}),
        )
        .await;
    let url = format!("{P}/{id}?campaignId={cid}");
    let mut doc = env.admin.json(&url).await["document"].clone();
    doc["fields"]["body"][0]["fields"]["title"] = json!("Branch");
    let req = json!({"document":doc,"expectedVersion":2});
    let save = format!("{P}/{id}/revisions?campaignId={cid}");
    assert_eq!(
        env.admin.ok(Method::POST, &save, req.clone()).await["version"],
        3
    );
    assert_eq!(
        env.admin.post(&save, req).await.status(),
        StatusCode::CONFLICT
    );
    let ordinary = env.admin.json(&format!("{P}/{id}")).await;
    assert_eq!(ordinary["version"], 2);
    assert_eq!(ordinary["publishedVersion"], 2);
    assert_eq!(set_title(&env, id, "Normal").await, 4);
    assert_eq!(env.admin.json(&url).await["document"], doc);
    env.publish("alpha", id, 4).await;
    let action = format!("{C}/{cid}/publish");
    let confirm = format!("{C}/{cid}/confirm");
    assert_eq!(
        env.admin.post(&action, json!({})).await.status(),
        StatusCode::CONFLICT
    );
    let item = &env.admin.json(C).await["campaigns"][0]["items"][0];
    assert_eq!(item["conflict"], true);
    let mut choice =
        json!({"contentId":id,"locale":item["locale"],"revision":3,"onlineRevision":2});
    assert_eq!(
        env.admin.post(&confirm, choice.clone()).await.status(),
        StatusCode::CONFLICT
    );
    choice["onlineRevision"] = json!(4);
    env.admin.ok(Method::POST, &confirm, choice).await;
    env.admin.ok(Method::POST, &action, json!({})).await;
    env.admin
        .ok(Method::POST, &format!("{C}/{cid}/stop"), json!({}))
        .await;
    assert_eq!(
        env.admin.json(&format!("{P}/{id}")).await["publishedVersion"],
        4
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn worker_rechecks_online_revision_and_rolls_back_the_batch(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let admin = &env.admin;
    let group = admin
        .ok(Method::POST, C, json!({"name":"Delayed","startsAt":at(1)}))
        .await;
    let base = format!("{C}/{}", group["id"].as_str().unwrap());
    let first = env.page("alpha", "First", "/first").await;
    let second = env.page("alpha", "Second", "/second").await;
    for item in [&first, &second] {
        admin
            .ok(
                Method::PUT,
                &format!("{base}/items"),
                json!({"contentId":item["id"]}),
            )
            .await;
    }
    admin
        .ok(Method::POST, &format!("{base}/schedule"), json!({}))
        .await;
    let id = second["id"].as_str().unwrap();
    let version = set_title(&env, id, "Correction").await;
    env.publish("alpha", id, version).await;
    pass(&env, "starts_at").await;
    assert_eq!(admin.json(C).await["campaigns"][0]["status"], "failed");
    let token = env.token("alpha", "delivery", &[]).await;
    assert_eq!(online(&env, &token, "/first").await, None);
    assert_eq!(
        online(&env, &token, "/second").await.as_deref(),
        Some("Correction")
    );
}

async fn set_title(env: &Env, id: &str, title: &str) -> i64 {
    let page = env.admin.json(&format!("{P}/{id}")).await;
    let hero = page["document"]["fields"]["body"][0]["id"].clone();
    env.admin
        .ok(
            Method::POST,
            &format!("{P}/{id}/revisions"),
            json!({"expectedVersion": page["version"], "operations":[
                {"op":"set_field","block_id":hero,"field":"title","value":title}]}),
        )
        .await["version"]
        .as_i64()
        .unwrap()
}

async fn online(env: &Env, token: &str, path: &str) -> Option<String> {
    let (status, d) = env
        .delivery(token, &format!("/delivery/v1/alpha/content?slug={path}"))
        .await;
    (status == StatusCode::OK).then(|| {
        d["data"]["content"]["body"][0]["fields"]["title"]
            .as_str()
            .unwrap()
            .to_string()
    })
}

/// Moves a date of the campaign into the past, then runs the worker once.
async fn pass(env: &Env, column: &str) {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE campaigns SET {}",
        if column == "starts_at" {
            "starts_at = now() - interval '1 second' WHERE status = 'scheduled'"
        } else {
            "starts_at = now() - interval '1 minute', ends_at = now() - interval '1 second'"
        }
    )))
    .execute(&env.app.db)
    .await
    .unwrap();
    tick(&env.app, &WorkerConfig::default()).await.unwrap();
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn starts_together_then_puts_everything_back(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", Some("http://localhost:4000/")).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    let home = env.page("alpha", "Accueil", "/accueil").await;
    let promo = env.page("alpha", "Promo", "/promo").await;
    let (hid, pid) = (home["id"].as_str().unwrap(), promo["id"].as_str().unwrap());
    env.publish("alpha", hid, 2).await;
    let sale = set_title(&env, hid, "Soldes").await;

    let c = editor
        .ok(
            Method::POST,
            C,
            json!({"name":"Soldes","startsAt":at(1),"endsAt":at(48)}),
        )
        .await;
    let url = format!("{C}/{}", c["id"].as_str().unwrap());
    let schedule = format!("{url}/schedule");
    // empty, or without the right to publish: refused
    assert_eq!(
        env.admin.post(&schedule, json!({})).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    editor
        .ok(
            Method::PUT,
            &format!("{url}/items"),
            json!({"contentId":hid,"resetDraft":true}),
        )
        .await;
    let c = editor
        .ok(
            Method::PUT,
            &format!("{url}/items"),
            json!({"contentId":pid}),
        )
        .await;
    assert_eq!(c["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        editor.post(&schedule, json!({})).await.status(),
        StatusCode::FORBIDDEN
    );
    // the draft went back to the version online: ordinary work continues
    let draft = env.admin.json(&format!("{P}/{hid}")).await;
    assert_eq!(draft["version"], sale + 1);
    assert_eq!(
        draft["document"]["fields"]["body"][0]["fields"]["title"],
        "Hero Accueil"
    );
    // the preview shows the campaign version
    let session = env
        .admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/preview-sessions",
            json!({"contentId":hid,"campaignId":c["id"]}),
        )
        .await;
    let (_, preview) = env
        .delivery(
            session["token"].as_str().unwrap(),
            &format!("/preview/v1/alpha/contents/{hid}"),
        )
        .await;
    assert_eq!(
        preview["data"]["content"]["body"][0]["fields"]["title"],
        "Soldes"
    );

    let bearer = session["token"].as_str().unwrap();
    for path in [
        "content?slug=/promo",
        "contents",
        "sitemap",
        &format!("contents/{pid}"),
    ] {
        let (status, body) = env
            .delivery(bearer, &format!("/preview/v1/alpha/{path}"))
            .await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        assert!(body.to_string().contains(pid));
    }
    let outside = env.page("alpha", "Outside", "/outside").await;
    let oid = outside["id"].as_str().unwrap();
    let endpoint = format!("/preview/v1/alpha/contents/{oid}");
    assert_eq!(
        env.delivery(bearer, &endpoint).await.0,
        StatusCode::NOT_FOUND
    );
    env.publish("alpha", oid, 2).await;
    set_title(&env, oid, "Private").await;
    assert_eq!(
        env.delivery(bearer, &endpoint).await.1["data"]["content"]["body"][0]["fields"]["title"],
        "Hero Outside"
    );
    assert_eq!(online(&env, &token, "/promo").await, None);
    let c = env.admin.ok(Method::POST, &schedule, json!({})).await;
    assert_eq!(c["status"], "scheduled");
    // the rehearsal published nothing
    tick(&env.app, &WorkerConfig::default()).await.unwrap();
    assert_eq!(
        online(&env, &token, "/accueil").await.unwrap(),
        "Hero Accueil"
    );
    assert_eq!(online(&env, &token, "/promo").await, None);
    assert_eq!(
        env.admin
            .send(Method::DELETE, &url, json!({}))
            .await
            .status(),
        StatusCode::CONFLICT
    );

    pass(&env, "starts_at").await;
    assert_eq!(online(&env, &token, "/accueil").await.unwrap(), "Soldes");
    assert!(online(&env, &token, "/promo").await.is_some());
    assert_eq!(env.admin.json(C).await["campaigns"][0]["status"], "live");

    pass(&env, "ends_at").await;
    assert_eq!(
        online(&env, &token, "/accueil").await.unwrap(),
        "Hero Accueil"
    );
    assert_eq!(online(&env, &token, "/promo").await, None);
    assert_eq!(env.admin.json(C).await["campaigns"][0]["status"], "ended");
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn keeps_later_choices_and_fails_as_a_whole(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let token = env.token("alpha", "delivery", &[]).await;
    let a = env.page("alpha", "A", "/a").await;
    let b = env.page("alpha", "B", "/b").await;
    let (aid, bid) = (a["id"].as_str().unwrap(), b["id"].as_str().unwrap());
    let make = async |name: &str, ids: &[&str]| -> String {
        let c = env
            .admin
            .ok(
                Method::POST,
                C,
                json!({"name":name,"startsAt":at(1),"endsAt":at(5)}),
            )
            .await;
        let url = format!("{C}/{}", c["id"].as_str().unwrap());
        for id in ids {
            env.admin
                .ok(
                    Method::PUT,
                    &format!("{url}/items"),
                    json!({"contentId":id}),
                )
                .await;
        }
        url
    };
    let first = make("Une", &[aid, bid]).await;
    env.admin
        .ok(Method::POST, &format!("{first}/schedule"), json!({}))
        .await;
    // same page, same period
    let second = make("Deux", &[aid]).await;
    let clash = env
        .admin
        .post(&format!("{second}/schedule"), json!({}))
        .await;
    assert_eq!(clash.status(), StatusCode::CONFLICT);

    // B becomes unpublishable before the start: A must not go online alone
    env.admin
        .ok(
            Method::PATCH,
            "/api/v1/spaces/alpha",
            json!({"siteBlocks":{}}),
        )
        .await;
    pass(&env, "starts_at").await;
    assert_eq!(online(&env, &token, "/a").await, None);
    let list = env.admin.json(C).await;
    let failed: &Value = list["campaigns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "Une")
        .unwrap();
    assert_eq!(failed["status"], "failed");
    assert!(failed["failure"].as_str().unwrap().contains("hero"));

    env.admin
        .ok(
            Method::PATCH,
            "/api/v1/spaces/alpha",
            json!({"siteBlocks":{"hero":[1]}}),
        )
        .await;
    env.admin
        .ok(Method::POST, &format!("{first}/schedule"), json!({}))
        .await;
    pass(&env, "starts_at").await;
    assert!(online(&env, &token, "/a").await.is_some());
    // a correction published during the campaign survives its end
    let v = set_title(&env, aid, "Corrigé").await;
    env.publish("alpha", aid, v).await;
    env.admin
        .ok(Method::POST, &format!("{first}/stop"), json!({}))
        .await;
    assert_eq!(online(&env, &token, "/a").await.unwrap(), "Corrigé");
    assert_eq!(online(&env, &token, "/b").await, None);
}
