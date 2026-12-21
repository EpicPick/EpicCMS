//! Report made before publication: blocking errors, then advice, tied to blocks.
mod common;
use common::*;
use reqwest::Method;
use serde_json::{Value, json};

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn reports_what_blocks_and_what_visitors_notice(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let base = "/api/v1/spaces/alpha";
    env.admin
        .ok(
            Method::POST,
            &format!("{base}/kits/starter/install"),
            json!({}),
        )
        .await;
    let online = env.page("alpha", "En ligne", "/en-ligne").await;
    env.publish("alpha", online["id"].as_str().unwrap(), 2)
        .await;
    let draft = env.page("alpha", "Brouillon", "/brouillon").await;
    let page = env.page("alpha", "Page", "/page").await;
    let id = page["id"].as_str().unwrap();
    let block = |fields: Value| json!({"op":"add_block","field":"body","block":{"component":"cta_banner","fields":fields}});
    let link = |url: &str| json!({"kind":"url","url":url,"label":"x"});
    env.admin
        .ok(
            Method::POST,
            &format!("{base}/contents/{id}/revisions"),
            json!({"expectedVersion":2,"operations":[
                {"op":"set_seo","seo":{"title":"t".repeat(70),"description":"Une description."}},
                block(json!({"text":"Lorem ipsum","primary":link("/en-ligne?x=1#y")})),
                block(json!({"title":"A","primary":link("/absente")})),
                block(json!({"title":"B","primary":{"kind":"content","contentId":draft["id"],"label":"x"}})),
                block(json!({"title":"C","primary":link("http://localhost:3000/")}))]}),
        )
        .await;
    let list = env
        .admin
        .json(&format!("{base}/contents/{id}/checks"))
        .await;
    let list = list.as_array().unwrap();
    let codes: Vec<&str> = list.iter().map(|c| c["code"].as_str().unwrap()).collect();
    for expected in [
        "required",
        "filler_text",
        "unknown_link",
        "unpublished_link",
        "local_link",
        "seo_title",
    ] {
        assert_eq!(
            codes.iter().filter(|c| **c == expected).count(),
            1,
            "{expected}: {list:?}"
        );
    }
    assert!(!codes.contains(&"seo_description"));
    let blocking = &list[0];
    assert_eq!(blocking["severity"], "error");
    assert_eq!(blocking["field"], "title");
    assert!(blocking["blockId"].is_string());
}
