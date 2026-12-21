//! Client review links: one draft only, comments, answer tied to the version read.
mod common;
use common::*;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};

const C: &str = "/api/v1/spaces/alpha/contents";

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn group_review_is_scoped_and_revocable(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", Some("http://localhost:4000/")).await;
    let base = "/api/v1/spaces/alpha/campaigns";
    let c = env
        .admin
        .ok(Method::POST, base, json!({"name":"Group"}))
        .await;
    let url = format!("{base}/{}", c["id"].as_str().unwrap());
    for path in ["/one", "/two"] {
        let p = env.page("alpha", path, path).await;
        env.admin
            .ok(
                Method::PUT,
                &format!("{url}/items"),
                json!({"contentId":p["id"]}),
            )
            .await;
    }
    let secret = env.page("alpha", "Outside", "/private").await;
    let reviews = format!("{url}/reviews");
    let link = env
        .admin
        .ok(Method::POST, &reviews, json!({"label":"Test","days":7}))
        .await;
    let token = link["url"].as_str().unwrap().split_once('#').unwrap().1;
    let (status, first) = client(&env, token, "", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["pages"].as_array().unwrap().len(), 2);
    let second = first["pages"][1]["id"].as_str().unwrap();
    let preview = first["session"]["token"].as_str().unwrap();
    let hidden = format!(
        "/preview/v1/alpha/contents/{}",
        secret["id"].as_str().unwrap()
    );
    assert_eq!(
        env.delivery(preview, &hidden).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        client(
            &env,
            token,
            &format!("?page={}", secret["id"].as_str().unwrap()),
            json!({})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        client(
            &env,
            token,
            &format!("/decision?page={second}"),
            json!({"decision":"approved","author":"Test","revision":2})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(client(&env, token, "", json!({})).await.1["review"]["decision"].is_null());
    assert_eq!(
        client(&env, token, &format!("?page={second}"), json!({}))
            .await
            .1["review"]["decision"]["decision"],
        "approved"
    );
    let note = client(
        &env,
        token,
        &format!("/comments?page={second}"),
        json!({"author":"Test","message":"Remarque sur la deuxième page"}),
    )
    .await;
    assert_eq!(note.0, StatusCode::OK);
    let listed = env.admin.json(&reviews).await;
    assert!(!listed.to_string().contains(token));
    let pages = listed.as_array().unwrap();
    assert!(
        pages
            .iter()
            .all(|p| p["review"]["comments"].as_array().unwrap().len()
                == usize::from(p["page"]["id"] == second))
    );
    assert_eq!(
        env.admin
            .send(
                Method::DELETE,
                &format!("{reviews}/{}", link["id"].as_str().unwrap()),
                json!({})
            )
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        client(&env, token, "", json!({})).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.delivery(preview, "/preview/v1/alpha/contents").await.0,
        StatusCode::UNAUTHORIZED
    );
}

async fn client(env: &Env, token: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let r = Client::new()
        .post(format!("{}/api/v1/client-review{path}", env.base))
        .header("x-review-token", token)
        .json(&body)
        .send()
        .await
        .unwrap();
    (r.status(), r.json().await.unwrap_or_default())
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn a_client_reads_comments_and_answers(pool: sqlx::PgPool) {
    let env = start(pool.clone()).await;
    env.space("alpha", Some("http://localhost:4000/")).await;
    env.space("beta", Some("http://localhost:4000/")).await;
    let viewer = env.user("reader@example.org", "alpha", "viewer").await;
    let page = env.page("alpha", "Accueil", "/accueil").await;
    let other = env.page("alpha", "Secret", "/secret").await;
    let id = page["id"].as_str().unwrap();
    let base = format!("{C}/{id}/reviews");
    let req = json!({"label":"Dupont","days":14});
    assert_eq!(
        viewer.post(&base, req.clone()).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.admin
            .post(
                &format!("/api/v1/spaces/beta/contents/{id}/reviews"),
                req.clone()
            )
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let link = env.admin.ok(Method::POST, &base, req).await;
    let url = link["url"].as_str().unwrap();
    let (address, token) = url.split_once('#').unwrap();
    assert!(address.ends_with("/relecture"));
    assert!(env.admin.json(&base).await[0].get("url").is_none());

    let (status, review) = client(&env, token, "", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{review}");
    assert_eq!(review["revision"], 2);
    let preview = review["session"]["token"].as_str().unwrap();
    // the draft of this page, and nothing else
    let read = async |content: &Value| {
        env.delivery(
            preview,
            &format!(
                "/preview/v1/alpha/contents/{}",
                content["id"].as_str().unwrap()
            ),
        )
        .await
        .0
    };
    assert_eq!(read(&page).await, StatusCode::OK);
    assert_eq!(read(&other).await, StatusCode::NOT_FOUND);
    assert_eq!(
        Client::new()
            .get(format!("{}{C}", env.base))
            .bearer_auth(token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    let block = page["document"]["fields"]["body"][0]["id"].clone();
    let (status, _) = client(
        &env,
        token,
        "/comments",
        json!({"author":" ","message":"x"}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, c) = client(
        &env,
        token,
        "/comments",
        json!({"author":"Mme Dupont","message":"Plus grand","blockId":block}),
    )
    .await;
    assert_eq!((status, &c["revision"]), (StatusCode::OK, &json!(2)));
    let one = format!("{base}/comments/{}", c["id"].as_str().unwrap());
    assert_eq!(
        env.admin
            .patch(&one, json!({"resolved":true}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );

    // an answer about an older version is refused
    let answer =
        |revision: i64| json!({"author":"Mme Dupont","decision":"approved","revision":revision});
    assert_eq!(
        client(&env, token, "/decision", answer(1)).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        client(&env, token, "/decision", answer(2)).await.0,
        StatusCode::OK
    );
    let listed = env.admin.json(&base).await;
    assert_eq!(listed[0]["decision"]["decision"], "approved");
    assert_eq!(listed[0]["comments"][0]["resolved"], true);
    // approving publishes nothing
    let content = env.admin.json(&format!("{C}/{id}")).await;
    assert_eq!(content["publishedVersion"], json!(null));

    let revoke = format!("{base}/{}", listed[0]["id"].as_str().unwrap());
    assert_eq!(
        env.admin
            .send(Method::DELETE, &revoke, json!({}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        client(&env, token, "", json!({})).await.0,
        StatusCode::NOT_FOUND
    );

    let link = env
        .admin
        .ok(Method::POST, &base, json!({"label":"Martin","days":1}))
        .await;
    let token = link["url"].as_str().unwrap().split_once('#').unwrap().1;
    sqlx::query("UPDATE review_links SET expires_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        client(&env, token, "", json!({})).await.0,
        StatusCode::NOT_FOUND
    );
}
