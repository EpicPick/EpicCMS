//! Forms: anonymous answers to published pages, checks, spam traps, rights and export.
mod common;
use common::*;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};

const S: &str = "/api/v1/spaces/alpha";

async fn send(env: &Env, url: &str, answers: Value) -> (StatusCode, Value) {
    let r = Client::new()
        .post(format!("{}{url}", env.base))
        .json(&answers)
        .send()
        .await
        .unwrap();
    (r.status(), r.json().await.unwrap_or_default())
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn visitors_answer_published_forms_only(pool: sqlx::PgPool) {
    let env = start(pool.clone()).await;
    env.space("alpha", None).await;
    env.space("beta", None).await;
    let admin = &env.admin;
    let viewer = env.user("reader@example.org", "alpha", "viewer").await;
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    admin
        .ok(
            Method::POST,
            &format!("{S}/kits/starter/install"),
            json!({}),
        )
        .await;
    let page = admin
        .ok(
            Method::POST,
            &format!("{S}/contents"),
            json!({"type":"page","name":"Contact","path":"/contact"}),
        )
        .await;
    let id = page["id"].as_str().unwrap();
    let (form, name, mail, subject) = (
        "0193f6c2-7a1e-7c3b-9a1e-0000000000f1",
        "0193f6c2-7a1e-7c3b-9a1e-0000000000f2",
        "0193f6c2-7a1e-7c3b-9a1e-0000000000f3",
        "0193f6c2-7a1e-7c3b-9a1e-0000000000f4",
    );
    let field = |id: &str, fields: Value| json!({"op":"add_block","parent_id":form,"field":"items","block":{"component":"form_field","id":id,"fields":fields}});
    admin
        .ok(Method::POST, &format!("{S}/contents/{id}/revisions"), json!({"expectedVersion":1,"operations":[
            {"op":"add_block","field":"body","block":{"component":"form","id":form,"fields":{"heading":"Écrivez-nous","consent":"J’accepte","success":"Merci !"}}},
            field(name, json!({"label":"Nom","required":true})),
            field(mail, json!({"label":"E-mail","kind":"email"})),
            field(subject, json!({"label":"Sujet","kind":"choice","choices":"Devis\nAutre"}))]}))
        .await;
    let url = format!("/delivery/v1/alpha/forms/{id}/{form}");
    let good = json!({format!("f_{name}"):"=Zoé", format!("f_{mail}"):"zoe@exemple.fr", format!("f_{subject}"):"Devis", "consent":"oui", "website":"", "elapsed":"9000"});
    // a draft receives nothing
    assert_eq!(
        send(&env, &url, good.clone()).await.0,
        StatusCode::NOT_FOUND
    );
    env.publish("alpha", id, 2).await;
    let (status, body) = send(&env, &url, good.clone()).await;
    assert_eq!(
        (status, &body["message"]),
        (StatusCode::OK, &json!("Merci !"))
    );
    // another space, or a block that is not a form
    for other in [
        format!("/delivery/v1/beta/forms/{id}/{form}"),
        format!("/delivery/v1/alpha/forms/{id}/{name}"),
    ] {
        assert_eq!(
            send(&env, &other, good.clone()).await.0,
            StatusCode::NOT_FOUND
        );
    }
    let bad = json!({format!("f_{mail}"):"zoe", format!("f_{subject}"):"Pirate"});
    let (status, body) = send(&env, &url, bad).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["errors"].as_array().unwrap().len(), 4, "{body}");
    // robots get the usual reply, and nothing is kept
    for (key, value) in [("website", "http://spam"), ("elapsed", "20")] {
        let mut spam = good.clone();
        spam[key] = json!(value);
        assert_eq!(send(&env, &url, spam).await.0, StatusCode::OK);
    }
    // without script: an ordinary browser form
    let r = Client::new()
        .post(format!("{}{url}?locale=fr-FR", env.base))
        .header("referer", "https://boutique.example/contact?a=\"")
        .form(&[(format!("f_{name}"), "Léa"), ("consent".into(), "oui")])
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let html = r.text().await.unwrap();
    assert!(html.contains("Merci !") && html.contains("contact?a=&quot;"));

    let list = format!("{S}/forms/submissions?form={form}");
    assert_eq!(viewer.get(&list).await.status(), StatusCode::FORBIDDEN);
    let rows = editor.json(&list).await;
    assert_eq!(rows["data"].as_array().unwrap().len(), 2, "{rows}");
    let first = &rows["data"][1];
    assert_eq!(first["answers"][0], json!({"label":"Nom","value":"=Zoé"}));
    assert_eq!(first["path"], "/contact");
    let one = format!("{S}/forms/submissions/{}", first["id"].as_str().unwrap());
    editor.patch(&one, json!({"read":true})).await;
    let forms = editor.json(&format!("{S}/forms")).await;
    assert_eq!(
        (&forms[0]["name"], &forms[0]["total"], &forms[0]["unread"]),
        (&json!("Écrivez-nous"), &json!(2), &json!(1))
    );
    let csv = editor
        .get(&format!("{S}/forms/{form}/export"))
        .await
        .text()
        .await
        .unwrap();
    assert!(
        csv.contains("\"'=Zoé\"") && csv.contains("\"E-mail\""),
        "{csv}"
    );
    assert_eq!(
        editor.send(Method::DELETE, &one, json!({})).await.status(),
        StatusCode::NO_CONTENT
    );
    // events carry no answer, and old answers are deleted
    let event: Value = sqlx::query_scalar(
        "SELECT payload FROM outbox WHERE event_type = 'form.submitted' LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!event.to_string().contains("Zo"), "{event}");
    sqlx::query("UPDATE form_submissions SET created_at = now() - interval '400 days'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        epiccms_persistence::forms::purge(&pool, 365).await.unwrap(),
        1
    );
}
