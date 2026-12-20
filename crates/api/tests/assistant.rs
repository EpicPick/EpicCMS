//! Editor assistant (F1): proposals are never written, acceptance is one ordinary
//! revision, and rights, isolation, validation and concurrency rules all still apply.
mod common;
use common::*;
use epiccms_api::config::Config;
use epiccms_application::App;
use epiccms_application::assistant::{
    AssistantProvider, ProviderFuture, RewriteInput, RewriteOutput,
};
use epiccms_application::cache::Cache;
use reqwest::{Method, StatusCode};
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex};

/// Scripted provider: the instruction selects the answer, every input is recorded.
#[derive(Default)]
struct Scripted {
    seen: Mutex<Vec<RewriteInput>>,
}

impl AssistantProvider for Scripted {
    fn name(&self) -> &str {
        "scripted"
    }
    fn rewrite<'a>(&'a self, input: &'a RewriteInput) -> ProviderFuture<'a> {
        self.seen.lock().unwrap().push(input.clone());
        Box::pin(async move {
            let p = |v: Value| Ok(RewriteOutput::Proposal(v.as_object().unwrap().clone()));
            if input.component == "Traduction" {
                if input.instruction.ends_with("Consigne : champ") {
                    return p(json!({"s999": "x"}));
                }
                let mut out = Map::new();
                for f in &input.fields {
                    out.insert(f.key.clone(), Value::String(format!("EN {}", f.value)));
                }
                return Ok(RewriteOutput::Proposal(out));
            }
            if input.component == "SEO" {
                let hint = input
                    .instruction
                    .split("Consigne : ")
                    .nth(1)
                    .unwrap_or_default();
                return match hint {
                    "refuse" => Ok(RewriteOutput::Refused("pas assez de texte".into())),
                    "robots" => p(json!({"robots": "noindex"})),
                    "long" => p(json!({"title": "x".repeat(61)})),
                    _ => p(
                        json!({"title": "Atelier Lumen — ébénisterie", "description": "Mobilier sur mesure à Lyon."}),
                    ),
                };
            }
            match input.instruction.as_str() {
                "refuse" => Ok(RewriteOutput::Refused("je ne peux pas".into())),
                "panne" => Err("upstream timeout".into()),
                "champ interdit" => p(json!({"variant": "light"})),
                "trop long" => p(json!({"title": "x".repeat(200)})),
                "vide" => p(json!({"title": ""})),
                other => p(json!({"title": format!("{other} !")})),
            }
        })
    }
}

async fn start_assistant(pool: sqlx::PgPool) -> (Env, Arc<Scripted>) {
    let cfg = Config::for_tests("unused");
    let provider = Arc::new(Scripted::default());
    let app = App::new(
        pool,
        epiccms_storage::Storage::memory(),
        Cache::disabled(),
        cfg.app_config(),
    )
    .with_assistant(provider.clone());
    (start_with(app, cfg).await, provider)
}

fn rewrite(block: &str, instruction: &str, version: i64) -> Value {
    json!({"locale": "fr-FR", "blockId": block, "instruction": instruction, "expectedVersion": version})
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn disabled_by_default(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.consent("alpha").await;
    let page = env.page("alpha", "Page", "/page").await;
    let id = page["id"].as_str().unwrap();
    let hero = page["document"]["fields"]["body"][0]["id"]
        .as_str()
        .unwrap();
    let st = env.admin.json("/api/v1/spaces/alpha/assistant").await;
    assert_eq!(st["enabled"], false);
    assert_eq!(st["provider"], Value::Null);
    let r = env
        .admin
        .post(
            &format!("/api/v1/spaces/alpha/contents/{id}/assistant/rewrite"),
            rewrite(hero, "Pour Lyon", 2),
        )
        .await;
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn propose_accept_refuse_and_guards(pool: sqlx::PgPool) {
    let (env, provider) = start_assistant(pool).await;
    env.space("alpha", None).await;
    env.consent("alpha").await;
    env.space("beta", None).await;
    env.consent("beta").await;
    let admin = &env.admin;
    let page = env.page("alpha", "Page", "/page").await;
    let id = page["id"].as_str().unwrap().to_string();
    let hero = page["document"]["fields"]["body"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let base = format!("/api/v1/spaces/alpha/contents/{id}");
    let url = format!("{base}/assistant/rewrite");
    // A second block whose text must never reach the provider.
    admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"expectedVersion": 2, "operations": [{"op": "add_block", "field": "body", "block": {"component": "text", "fields": {"heading": "TEXTE-VOISIN"}}}]}),
        )
        .await;
    admin
        .ok(
            Method::POST,
            &format!("{base}/translations"),
            json!({"sourceLocale": "fr-FR", "targetLocale": "en-GB"}),
        )
        .await;
    let en_before = admin.json(&format!("{base}?locale=en-GB")).await["version"].clone();

    admin
        .ok(
            Method::PATCH,
            "/api/v1/spaces/alpha",
            json!({"guidelines": "Phrases courtes."}),
        )
        .await;
    let st = admin.json("/api/v1/spaces/alpha/assistant").await;
    assert_eq!(st["enabled"], true);
    assert_eq!(st["provider"], "scripted");

    // Proposal: nothing is written, the diff and the operation come back.
    let p = admin
        .ok(Method::POST, &url, rewrite(&hero, "Pour Lyon", 3))
        .await;
    assert_eq!(p["outcome"], "proposal");
    assert_eq!(p["baseVersion"], 3);
    assert_eq!(p["changes"][0]["field"], "title");
    assert_eq!(p["changes"][0]["before"], "Hero Page");
    assert_eq!(p["changes"][0]["after"], "Pour Lyon !");
    assert_eq!(p["operations"].as_array().unwrap().len(), 1);
    assert_eq!(p["operations"][0]["op"], "update_block");
    assert_eq!(admin.json(&base).await["version"], 3);
    {
        let seen = provider.seen.lock().unwrap();
        let input = seen.last().unwrap();
        assert_eq!(input.component, "Hero");
        assert_eq!(input.locale, "fr-FR");
        assert_eq!(input.guidelines, "Phrases courtes.");
        let keys: Vec<_> = input.fields.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(
            keys,
            ["eyebrow", "title"],
            "plain text fields of the block only"
        );
        let sent = format!("{input:?}");
        assert!(!sent.contains("TEXTE-VOISIN"), "context leaked: {sent}");
    }

    // Refusal by the editor = no call at all; refusal by the provider = no write.
    let r = admin
        .ok(Method::POST, &url, rewrite(&hero, "refuse", 3))
        .await;
    assert_eq!(r["outcome"], "refused");
    assert_eq!(r["reason"], "je ne peux pas");
    assert_eq!(r["operations"], json!([]));
    assert_eq!(admin.json(&base).await["version"], 3);

    // Invalid proposals are rejected before any write.
    for (instruction, code) in [
        ("champ interdit", "field_not_allowed"),
        ("trop long", "too_long"),
        ("vide", "empty_value"),
    ] {
        let r = admin.post(&url, rewrite(&hero, instruction, 3)).await;
        assert_eq!(
            r.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{instruction}"
        );
        let body: Value = r.json().await.unwrap();
        assert_eq!(body["errors"][0]["code"], code, "{body}");
    }
    // Provider failure → 503, nothing leaked.
    let r = admin.post(&url, rewrite(&hero, "panne", 3)).await;
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = r.text().await.unwrap();
    assert!(!body.contains("upstream"), "{body}");
    // Bad requests.
    assert_eq!(
        admin
            .post(&url, rewrite(&hero, &"a".repeat(501), 3))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        admin
            .post(&url, rewrite(&uuid::Uuid::now_v7().to_string(), "x", 3))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(admin.json(&base).await["version"], 3);

    // Stale version → 409 (or 412 with If-Match).
    let r = admin.post(&url, rewrite(&hero, "Pour Lyon", 2)).await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    let r = admin
        .client
        .post(format!("{}{url}", env.base))
        .header("x-csrf-token", &admin.csrf)
        .header("if-match", "\"2\"")
        .json(&json!({"locale": "fr-FR", "blockId": hero, "instruction": "Pour Lyon"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::PRECONDITION_FAILED);

    // Acceptance = one revision in the active locale, never a publication.
    let accepted = admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"locale": "fr-FR", "expectedVersion": p["baseVersion"], "operations": p["operations"], "message": "Assistant : Pour Lyon"}),
        )
        .await;
    assert_eq!(accepted["version"], 4);
    let fr = admin.json(&base).await;
    assert_eq!(fr["version"], 4);
    assert_eq!(
        fr["document"]["fields"]["body"][0]["fields"]["title"],
        "Pour Lyon !"
    );
    assert_eq!(
        fr["document"]["fields"]["body"][1]["fields"]["heading"],
        "TEXTE-VOISIN"
    );
    assert_eq!(fr["publishedVersion"], Value::Null);
    assert_eq!(
        admin.json(&format!("{base}?locale=en-GB")).await["version"],
        en_before
    );

    // A proposal made before a concurrent save cannot be accepted afterwards.
    let late = admin
        .ok(Method::POST, &url, rewrite(&hero, "Pour Paris", 4))
        .await;
    admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"expectedVersion": 4, "operations": [{"op": "set_field", "block_id": hero, "field": "eyebrow", "value": "Ailleurs"}]}),
        )
        .await;
    let r = admin
        .post(
            &format!("{base}/revisions"),
            json!({"expectedVersion": late["baseVersion"], "operations": late["operations"]}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    assert_eq!(admin.json(&base).await["version"], 5);

    // Rights: viewers and tokens cannot call the assistant.
    let viewer = env.user("viewer@example.org", "alpha", "viewer").await;
    assert_eq!(
        viewer.json("/api/v1/spaces/alpha/assistant").await["enabled"],
        false
    );
    assert_eq!(
        viewer
            .post(&url, rewrite(&hero, "Pour Lyon", 5))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let token = env
        .token("alpha", "management", &["content:read", "content:write"])
        .await;
    let r = reqwest::Client::new()
        .post(format!("{}{url}", env.base))
        .bearer_auth(&token)
        .json(&rewrite(&hero, "Pour Lyon", 5))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);

    // Isolation: another space's content is not found, and so is this space for outsiders.
    let other = env.page("beta", "Autre", "/autre").await;
    let other_id = other["id"].as_str().unwrap();
    let other_hero = other["document"]["fields"]["body"][0]["id"]
        .as_str()
        .unwrap();
    let r = admin
        .post(
            &format!("/api/v1/spaces/alpha/contents/{other_id}/assistant/rewrite"),
            rewrite(other_hero, "Pour Lyon", 2),
        )
        .await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    let outsider = env.user("outsider@example.org", "beta", "editor").await;
    assert_eq!(
        outsider
            .post(&url, rewrite(&hero, "Pour Lyon", 5))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(admin.json(&base).await["version"], 5);

    // Every provider call is audited with its outcome.
    let audit = admin
        .json("/api/v1/spaces/alpha/audit?action=assistant.proposed&limit=50")
        .await;
    let outcomes: Vec<String> = audit["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let changes: &Map<String, Value> = e["changes"].as_object().unwrap();
            changes["outcome"].as_str().unwrap().to_string()
        })
        .collect();
    assert_eq!(outcomes.iter().filter(|o| *o == "proposal").count(), 2);
    assert_eq!(outcomes.iter().filter(|o| *o == "refused").count(), 1);
    assert_eq!(outcomes.iter().filter(|o| *o == "invalid").count(), 3);
    assert!(
        admin
            .json("/api/v1/spaces/beta/audit?action=assistant.proposed")
            .await["data"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn seo_suggestion_from_page_text(pool: sqlx::PgPool) {
    let (env, provider) = start_assistant(pool).await;
    env.space("alpha", None).await;
    env.consent("alpha").await;
    env.space("beta", None).await;
    env.consent("beta").await;
    let admin = &env.admin;
    let page = env.page("alpha", "Page", "/page").await;
    let id = page["id"].as_str().unwrap().to_string();
    let base = format!("/api/v1/spaces/alpha/contents/{id}");
    let url = format!("{base}/assistant/seo");
    admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"expectedVersion": 2, "operations": [{"op": "set_seo", "seo": {"robots": "index, follow"}}]}),
        )
        .await;

    // Proposal from the page text; nothing is written.
    let p = admin
        .ok(
            Method::POST,
            &url,
            json!({"locale": "fr-FR", "expectedVersion": 3}),
        )
        .await;
    assert_eq!(p["outcome"], "proposal");
    assert_eq!(p["operations"][0]["op"], "set_seo");
    assert_eq!(p["operations"][0]["seo"]["robots"], "index, follow");
    assert_eq!(p["changes"][0]["label"], "Titre SEO");
    assert_eq!(p["changes"][1]["after"], "Mobilier sur mesure à Lyon.");
    assert_eq!(admin.json(&base).await["version"], 3);
    {
        let seen = provider.seen.lock().unwrap();
        let input = seen.last().unwrap();
        assert!(
            input.source.contains("Hero Page"),
            "page text is the source"
        );
        let keys: Vec<_> = input.fields.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys, ["title", "description"]);
        assert_eq!(input.fields[0].max_length, Some(60));
    }

    // Accepting is an ordinary revision of the returned operations.
    let saved = admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"expectedVersion": 3, "operations": p["operations"]}),
        )
        .await;
    assert_eq!(saved["version"], 4);
    let doc = admin.json(&base).await;
    assert_eq!(
        doc["document"]["seo"]["title"],
        "Atelier Lumen — ébénisterie"
    );
    assert_eq!(doc["document"]["seo"]["robots"], "index, follow");

    // Guards: refusal, forbidden field, length, stale version, editor rights, isolation.
    let ask =
        |hint: &str, v: i64| json!({"locale": "fr-FR", "expectedVersion": v, "instruction": hint});
    let r = admin.ok(Method::POST, &url, ask("refuse", 4)).await;
    assert_eq!(r["outcome"], "refused");
    for (hint, code) in [("robots", "field_not_allowed"), ("long", "too_long")] {
        let r = admin.post(&url, ask(hint, 4)).await;
        assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(r.json::<Value>().await.unwrap()["errors"][0]["code"], code);
    }
    // The same suggestion again changes nothing.
    let r = admin.post(&url, ask("", 4)).await;
    assert_eq!(
        r.json::<Value>().await.unwrap()["errors"][0]["code"],
        "no_change"
    );
    assert_eq!(
        admin.post(&url, ask("", 3)).await.status(),
        StatusCode::CONFLICT
    );
    let viewer = env.user("viewer@example.org", "alpha", "viewer").await;
    assert_eq!(
        viewer.post(&url, ask("", 4)).await.status(),
        StatusCode::FORBIDDEN
    );
    let other = format!("/api/v1/spaces/beta/contents/{id}/assistant/seo");
    assert_eq!(
        admin.post(&other, ask("", 4)).await.status(),
        StatusCode::NOT_FOUND
    );
    let audit = admin
        .json("/api/v1/spaces/alpha/audit?action=assistant.")
        .await;
    assert!(
        audit["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["changes"]["task"] == "seo")
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn translation_keeps_structure_and_protects_existing_texts(pool: sqlx::PgPool) {
    let (env, provider) = start_assistant(pool).await;
    env.space("alpha", None).await;
    env.consent("alpha").await;
    env.space("beta", None).await;
    env.consent("beta").await;
    let admin = &env.admin;
    let page = env.page("alpha", "Page", "/page").await;
    let id = page["id"].as_str().unwrap().to_string();
    let hero = page["document"]["fields"]["body"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let base = format!("/api/v1/spaces/alpha/contents/{id}");
    let url = format!("{base}/assistant/translate");
    admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"expectedVersion": 2, "operations": [
                {"op": "update_block", "block_id": hero, "fields": {"cta": {"kind": "url", "url": "/contact", "label": "Nous écrire"}}},
                {"op": "add_block", "field": "body", "block": {"component": "text", "fields": {"heading": "L'atelier",
                    "body": {"type": "doc", "content": [{"type": "paragraph", "content": [
                        {"type": "text", "text": "Du "}, {"type": "text", "text": "chêne", "marks": ["bold"]}]}]}}}},
                {"op": "set_seo", "seo": {"title": "Atelier", "robots": "index"}}]}),
        )
        .await;
    let fr = admin.json(&base).await;
    let text = fr["document"]["fields"]["body"][1]["id"]
        .as_str()
        .unwrap()
        .to_string();

    // New target: proposal only, computed from the source draft.
    let ask = |v: Value| v;
    let p = admin
        .ok(
            Method::POST,
            &url,
            ask(json!({"sourceLocale": "fr-FR", "targetLocale": "en-GB"})),
        )
        .await;
    assert_eq!(p["outcome"], "proposal");
    assert_eq!(p["createsTranslation"], true);
    assert_eq!(p["sourceVersion"], 3);
    assert_eq!(p["locale"], "en-GB");
    assert_eq!(p["changes"].as_array().unwrap().len(), 7);
    assert_eq!(p["changes"][0]["label"], "Page › Titre");
    let kinds: Vec<&str> = p["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["op"].as_str().unwrap())
        .collect();
    assert_eq!(kinds.iter().filter(|k| **k == "update_block").count(), 3);
    assert_eq!(kinds.last(), Some(&"set_seo"));
    assert!(
        admin
            .get(&format!("{base}?locale=en-GB"))
            .await
            .status()
            .is_client_error()
    );
    {
        let seen = provider.seen.lock().unwrap();
        let input = seen.last().unwrap();
        assert_eq!(input.locale, "en-GB");
        let texts: Vec<&str> = input.fields.iter().map(|f| f.value.as_str()).collect();
        assert!(
            texts.contains(&"Nous écrire")
                && texts.contains(&"Du ")
                && !texts.contains(&"/contact")
        );
    }

    // The source changed: creating from the stale proposal is refused.
    admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"expectedVersion": 3, "operations": [{"op": "set_field", "field": "title", "value": "Page d'accueil"}]}),
        )
        .await;
    let r = admin
        .post(
            &format!("{base}/translations"),
            json!({"sourceLocale": "fr-FR", "targetLocale": "en-GB", "expectedSourceVersion": 3}),
        )
        .await;
    assert_eq!(r.status(), StatusCode::CONFLICT);

    // Accept: copy at the expected source version, then one revision of the operations.
    let p = admin
        .ok(Method::POST, &url, json!({"targetLocale": "en-GB"}))
        .await;
    let created = admin
        .ok(
            Method::POST,
            &format!("{base}/translations"),
            json!({"sourceLocale": "fr-FR", "targetLocale": "en-GB", "expectedSourceVersion": p["sourceVersion"]}),
        )
        .await;
    admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"locale": "en-GB", "expectedVersion": created["version"], "operations": p["operations"]}),
        )
        .await;
    let en = admin.json(&format!("{base}?locale=en-GB")).await;
    let body = &en["document"]["fields"]["body"];
    assert_eq!(body[0]["id"], hero.as_str());
    assert_eq!(body[1]["id"], text.as_str());
    assert_eq!(body[0]["fields"]["title"], "EN Hero Page");
    assert_eq!(body[0]["fields"]["cta"]["url"], "/contact");
    assert_eq!(body[0]["fields"]["cta"]["label"], "EN Nous écrire");
    assert_eq!(
        body[1]["fields"]["body"]["content"][0]["content"][1]["marks"][0],
        "bold"
    );
    assert_eq!(en["document"]["seo"]["robots"], "index");
    let fr_after = admin.json(&base).await;
    assert_eq!(
        fr_after["document"]["fields"]["body"][0]["fields"]["title"],
        "Hero Page"
    );

    // Existing target: everything translated, then one text copied back from the source.
    let v = en["version"].as_i64().unwrap();
    let r = admin
        .post(&url, json!({"targetLocale": "en-GB", "expectedVersion": v}))
        .await;
    assert_eq!(
        r.json::<Value>().await.unwrap()["errors"][0]["code"],
        "nothing_to_translate"
    );
    admin
        .ok(
            Method::POST,
            &format!("{base}/revisions"),
            json!({"locale": "en-GB", "expectedVersion": v, "operations": [
                {"op": "update_block", "block_id": text, "fields": {"heading": "L'atelier"}},
                {"op": "update_block", "block_id": hero, "fields": {"title": "Welcome"}}]}),
        )
        .await;
    let p = admin
        .ok(
            Method::POST,
            &url,
            json!({"targetLocale": "en-GB", "expectedVersion": v + 1}),
        )
        .await;
    assert_eq!(p["createsTranslation"], false);
    assert_eq!(p["changes"].as_array().unwrap().len(), 1);
    assert_eq!(p["changes"][0]["after"], "EN L'atelier");
    assert_eq!(p["protected"], 6);
    assert_eq!(p["baseVersion"], v + 1);

    // Guards.
    let r = admin
        .post(&url, json!({"targetLocale": "en-GB", "expectedVersion": v}))
        .await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    let r = admin.post(&url, json!({"targetLocale": "fr-FR"})).await;
    assert_eq!(
        r.json::<Value>().await.unwrap()["errors"][0]["code"],
        "same_locale"
    );
    let r = admin
        .post(
            &url,
            json!({"targetLocale": "en-GB", "expectedVersion": v + 1, "instruction": "champ"}),
        )
        .await;
    assert_eq!(
        r.json::<Value>().await.unwrap()["errors"][0]["code"],
        "field_not_allowed"
    );
    let viewer = env.user("viewer@example.org", "alpha", "viewer").await;
    assert_eq!(
        viewer
            .post(&url, json!({"targetLocale": "en-GB"}))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let other = format!("/api/v1/spaces/beta/contents/{id}/assistant/translate");
    assert_eq!(
        admin
            .post(&other, json!({"targetLocale": "en-GB"}))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}
