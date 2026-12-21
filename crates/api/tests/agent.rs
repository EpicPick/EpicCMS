//! Epic, the conversational assistant: plans are staged through the assistant MCP
//! endpoint with the user's rights, never written until applied, and applied through
//! the ordinary use cases.
mod common;
use common::*;
use epiccms_api::config::Config;
use epiccms_application::App;
use epiccms_application::agent::{ChatFuture, ChatProvider, ChatRun};
use epiccms_application::agent_local::SimulatedChat;
use epiccms_application::cache::Cache;
use reqwest::{Method, StatusCode};
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex, OnceLock};

type Client = rmcp::service::RunningService<rmcp::RoleClient, ()>;

async fn connect(base: &str, token: &str) -> Client {
    let cfg = StreamableHttpClientTransportConfig::with_uri(format!("{base}/assistant-mcp"))
        .auth_header(token.to_string());
    let transport = StreamableHttpClientTransport::with_client(reqwest::Client::new(), cfg);
    ().serve(transport).await.expect("assistant mcp connects")
}

async fn call(c: &Client, name: &str, args: Value) -> (bool, Value) {
    let map: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    let r = c
        .call_tool(CallToolRequestParams::new(name.to_string()).with_arguments(map))
        .await
        .expect("tool call transport");
    (
        r.is_error.unwrap_or(false),
        r.structured_content.unwrap_or(Value::Null),
    )
}

/// Plays the role of the CLI: calls the assistant MCP endpoint with the session token.
#[derive(Default)]
struct Scripted {
    base: OnceLock<String>,
    tokens: Mutex<Vec<String>>,
    log: Mutex<Vec<(String, bool, Value)>>,
}

impl Scripted {
    async fn run(&self, run: &ChatRun) -> Result<String, String> {
        self.tokens.lock().unwrap().push(run.token.clone());
        let c = connect(self.base.get().unwrap(), &run.token).await;
        let text = run.messages.last().unwrap().content.clone();
        let record = |name: &str, r: (bool, Value)| {
            self.log
                .lock()
                .unwrap()
                .push((name.into(), r.0, r.1.clone()));
            r
        };
        if let Some(home) = text.strip_prefix("soldes:") {
            let (_, banner) = record(
                "propose_saved_block",
                call(&c, "propose_saved_block", json!({"name":"Bannière soldes","mode":"synced","blocks":[
                    {"component":"hero","fields":{"title":"Soldes d'hiver"},"style":{"background":"accent"}}]})).await,
            );
            let place = |field: &str| json!({"op":"add_block","field":field,"index":0,"block":banner["use"]});
            record(
                "propose_changes",
                call(
                    &c,
                    "propose_changes",
                    json!({"content_id":home,"operations":[place("body")]}),
                )
                .await,
            );
            record("propose_page", call(&c, "propose_page", json!({"type":"page","name":"Soldes","path":"/soldes","fields":{"body":[banner["use"]]}})).await);
            record("campaign(unknown path)", call(&c, "propose_campaign", json!({"name":"X","starts_at":"2099-01-06T08:00:00+01:00","contents":[{"path":"/nope"}]})).await);
            record("propose_campaign", call(&c, "propose_campaign", json!({"name":"Soldes d'hiver","starts_at":"2099-01-06T08:00:00+01:00","ends_at":"2099-02-02T20:00:00+01:00",
                "contents":[{"content_id":home},{"path":"/soldes"}]})).await);
            record(
                "check_content",
                call(&c, "check_content", json!({"content_id":home})).await,
            );
        } else if let Some(ids) = text.strip_prefix("ab:") {
            let (page, block) = ids.split_once('/').unwrap();
            let b = |title: &str| json!({"component":"hero","fields":{"title":title},"style":{"background":"dark"}});
            record(
                "propose_experiment",
                call(
                    &c,
                    "propose_experiment",
                    json!({"content_id":page,"block_id":block,"variant":b("Version B"),
                "name":"Titre direct","share":20,"hypothesis":"Un titre plus direct"}),
                )
                .await,
            );
        } else if let Some(id) = text.strip_prefix("ab-decide:") {
            record(
                "list_experiments",
                call(&c, "list_experiments", json!({})).await,
            );
            record(
                "finish(no winner)",
                call(
                    &c,
                    "propose_experiment_change",
                    json!({"experiment_id":id,"action":"finish","reason":"x"}),
                )
                .await,
            );
            record(
                "propose_experiment_change",
                call(
                    &c,
                    "propose_experiment_change",
                    json!({"experiment_id":id,"share":60,"reason":"Apprendre plus vite"}),
                )
                .await,
            );
        } else if text == "catalogue" {
            record(
                "search_products",
                call(&c, "search_products", json!({"query":"bol","limit":1})).await,
            );
            let (_, categories) = record(
                "search_categories",
                call(&c, "search_categories", json!({"query":"arts"})).await,
            );
            record("propose_page",call(&c,"propose_page",json!({"type":"page","name":"Collection","path":"/collection","fields":{"body":[
                {"component":"hero","fields":{"title":"Les arts de la table"}},
                {"component":"category_products","fields":{"category":{"provider":"shopware","id":categories["items"][0]["id"],"label":categories["items"][0]["name"]},"limit":4}},
                {"component":"new_products","fields":{"heading":"Nouveautés"}},
                {"component":"sale_products","fields":{"heading":"Promotions"}},
                {"component":"best_sellers","fields":{"heading":"Meilleures ventes"}}
            ]}})).await);
        } else if let Some(asset) = text.strip_prefix("images:") {
            let site = |hero: &str| {
                json!({"name":"Atelier","tagline":"Sur mesure","pages":[
                    {"path":"/","label":"Accueil","title":"Bonjour","intro":"Notre atelier","seo_title":"Atelier","description":"Menuiserie",
                     "image":{"asset":hero,"alt":"L'établi"},"sections":[
                        {"heading":"Métiers","cards":[{"title":"Bois","body":"Sur mesure","image":{"asset":asset}},{"title":"Pose","body":"Chez vous"}]},
                        {"heading":"L'atelier","text":"Depuis 2009.","image":{"asset":asset,"alt":"Copeaux"}},
                        {"heading":"Réalisations","gallery":[{"image":{"asset":asset},"caption":"Table"},{"image":{"asset":asset}}]}
                    ]},
                    {"path":"/contact","label":"Contact","title":"Contact","intro":"Écrivez-nous","seo_title":"Contact","description":"Nous joindre","sections":[]}
                ]})
            };
            record(
                "unknown asset",
                call(&c, "propose_site", site(&uuid::Uuid::now_v7().to_string())).await,
            );
            let mut bad = site(asset);
            bad["pages"][0]["sections"][0]["image"] = json!({"asset": asset});
            record("image without text", call(&c, "propose_site", bad).await);
            record("propose_site", call(&c, "propose_site", site(asset)).await);
        } else if let Some(id) = text.strip_prefix("theme-only:") {
            record("propose_changes",call(&c,"propose_changes",json!({"content_id":id,"operations":[{"op":"set_field","field":"motion","value":"none"}]})).await);
        } else if text == "retouche" {
            // removing /contact would break the home page's call to action
            record(
                "revise(broken)",
                call(&c, "revise_site", json!({"remove": ["/contact"]})).await,
            );
            record("revise", call(&c, "revise_site", json!({
                "theme": {"mood": "light", "accent": "#0055ff"},
                "pages": [
                    {"path":"/","label":"Accueil","title":"Retouché","intro":"Notre atelier","seo_title":"Atelier","description":"Menuiserie","cta":{"label":"Écrire","path":"/contact"},"sections":[]},
                    {"path":"/atelier","label":"L'atelier","title":"L'atelier","intro":"Nos machines","seo_title":"Atelier","description":"Atelier","sections":[]}
                ]
            })).await);
        } else if text == "relecture" {
            let tools = c.list_all_tools().await.expect("tools");
            let names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
            record("tools", (false, json!(names)));
            record(
                "review_proposal(none)",
                call(&c, "review_proposal", json!({"path": "/"})).await,
            );
            record(
                "review_proposal(viewport)",
                call(
                    &c,
                    "review_proposal",
                    json!({"path": "/", "viewport": "4k"}),
                )
                .await,
            );
        } else if text.starts_with("site:") {
            let input = if text == "site:initial" || text == "site:plain" {
                json!({"name":"Atelier","tagline":"Sur mesure","email":"contact@example.org",
                "theme":{"mood":"dark","background":"#101014","ink":"#f4efe6","accent":"#ff5a36","accent_2":"#ffd23f","display_font":"condensed","hero":"oversized","effect":"aurora","cards":"brutal","motion":"bold"},
                "pages":[
                    {"path":"/","label":"Accueil","title":"Bonjour","intro":"Notre atelier","seo_title":"Atelier","description":"Menuiserie","cta":{"label":"Écrire","path":"/contact"},"sections":[
                        {"heading":"Services","cards":[{"title":"Bois","body":"Sur mesure"}],"columns":2},
                        {"marquee":["Chêne","Noyer","Frêne"]},
                        {"heading":"Atouts","features":[{"icon":"leaf","title":"Local","body":"Bois français"}]},
                        {"heading":"Méthode","steps":[{"title":"Visite","body":"Chez vous"}]},
                        {"heading":"Un projet ?","banner":{"primary":{"label":"Écrire","path":"/contact"},"tone":"dark"}}
                    ]},
                    {"path":"/contact","label":"Contact","title":"Contact","intro":"Appelez-nous","contact":true,"seo_title":"Contact","description":"Nous joindre","sections":[]}
                ]})
            } else {
                let mut prev = call(&c, "get_site", json!({})).await.1["site"].clone();
                prev["pages"][0]["title"] = json!("Bienvenue");
                prev
            };
            let result = call(&c, "propose_site", input.clone()).await;
            assert!(!result.0, "{:?}", result.1);
            let mut bad = input.clone();
            bad["pages"][0]["cta"]["path"] = json!("/absent");
            assert!(call(&c, "propose_site", bad).await.0);
            if text == "site:initial" {
                for (pointer, value) in [
                    ("/theme/effect", json!("laser")),
                    ("/theme/accent", json!("red")),
                    ("/pages/0/sections/1/text", json!("deux types")),
                    ("/pages/0/sections/4/banner/primary/path", json!("/absent")),
                    ("/pages/0/sections/2/heading", Value::Null),
                ] {
                    let mut bad = input.clone();
                    let (parent, key) = pointer.rsplit_once('/').unwrap();
                    bad.pointer_mut(parent).unwrap()[key] = value;
                    assert!(call(&c, "propose_site", bad).await.0, "{pointer}");
                }
                // the valid proposal stays staged after rejected attempts
                assert!(!call(&c, "propose_site", input).await.0);
            }
        } else if text == "modèle" {
            record(
                "list_templates",
                call(&c, "list_templates", json!({})).await,
            );
            record(
                "propose_page",
                call(
                    &c,
                    "propose_page",
                    json!({"type":"page","name":"Nouvelle page","template":"modele"}),
                )
                .await,
            );
        } else if text.starts_with("page") {
            record(
                "list_components",
                call(&c, "list_components", json!({})).await,
            );
            record(
                "propose_page(bad)",
                call(&c, "propose_page", json!({"type": "page", "name": "X", "fields": {"body": [{"component": "nope"}]}})).await,
            );
            record(
                "propose_page",
                call(&c, "propose_page", json!({"type": "page", "name": "Services", "path": "/services", "fields": {"body": [
                    {"component": "hero", "fields": {"title": "Le bois, travaillé à la main"}},
                    {"component": "cards", "fields": {"heading": "Métiers", "items": [
                        {"component": "card", "fields": {"title": "Menuiserie"}},
                        {"component": "card", "fields": {"title": "Restauration"}}
                    ]}}
                ]}})).await,
            );
        } else if let Some(rest) = text.strip_prefix("modifie ") {
            let id = run.context.content_id.unwrap();
            let doc = record(
                "get_content",
                call(&c, "get_content", json!({"content_id": id})).await,
            );
            let hero = doc.1["document"]["fields"]["body"][0]["id"].clone();
            record(
                "propose_changes",
                call(
                    &c,
                    "propose_changes",
                    json!({"content_id": id, "operations": [
                        {"op": "update_block", "block_id": hero, "fields": {"title": rest}}
                    ]}),
                )
                .await,
            );
            let added = record(
                "propose_changes",
                call(&c, "propose_changes", json!({"content_id": id, "operations": [
                    {"op": "add_block", "field": "body", "block": {"component": "text", "fields": {"heading": "Ajouté"}}}
                ]})).await,
            );
            let text_block = added.1["createdBlocks"][0].clone();
            // The translation sees the pending changes (the new block)…
            record("propose_translation", call(&c, "propose_translation", json!({"content_id": id, "target_locale": "en-GB", "operations": [
                {"op": "update_block", "block_id": hero, "fields": {"title": "Handcrafted wood"}}
            ]})).await);
            // …and later changes on the staged translation extend it.
            record("propose_changes(en)", call(&c, "propose_changes", json!({"content_id": id, "locale": "en-GB", "operations": [
                {"op": "update_block", "block_id": text_block, "fields": {"heading": "Added"}}
            ]})).await);
        } else if let Some(id) = text.strip_prefix("lis ") {
            record(
                "get_content",
                call(&c, "get_content", json!({"content_id": id})).await,
            );
            record("propose_changes", call(&c, "propose_changes", json!({"content_id": id, "operations": [{"op": "set_field", "field": "title", "value": "x"}]})).await);
        } else if text.starts_with("composant") {
            record(
                "propose_component",
                call(&c, "propose_component", json!({"schema": {"key": "timeline", "kind": "root", "name": "Frise", "fields": [
                    {"key": "title", "type": "text", "label": "Titre", "required": true},
                    {"key": "label", "type": "text", "label": "Étape"}
                ]}})).await,
            );
            record(
                "propose_page",
                call(&c, "propose_page", json!({"type": "timeline", "name": "Histoire", "fields": {"label": "Création de l'atelier"}})).await,
            );
        }
        let _ = c.cancel().await;
        Ok("Voici ma proposition.".into())
    }
}

struct Shared(Arc<Scripted>);
impl ChatProvider for Shared {
    fn name(&self) -> &str {
        "scripted"
    }
    fn chat<'a>(&'a self, run: &'a ChatRun) -> ChatFuture<'a> {
        Box::pin(self.0.run(run))
    }
}

async fn start_chat(pool: sqlx::PgPool, provider: Arc<dyn ChatProvider>) -> Env {
    let cfg = Config::for_tests("unused");
    let app = App::new(
        pool,
        epiccms_storage::Storage::memory(),
        Cache::disabled(),
        cfg.app_config(),
    )
    .with_chat(provider);
    start_with(app, cfg).await
}

fn say(text: &str) -> Value {
    json!({"messages": [{"role": "user", "content": text}]})
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn assistant_reads_connected_shop(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    env.space("shop", None).await;
    env.consent("shop").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let shop = axum::Router::new().route(
        "/store-api/search",
        axum::routing::post(|axum::Json(body): axum::Json<Value>| async move {
            assert_eq!(body["search"], "bol");
            axum::Json(
                json!({"elements":[{"id":"0123456789abcdef0123456789abcdef","name":"Bol bleu"}]}),
            )
        }),
    );
    let shop = shop.route("/store-api/category",axum::routing::post(||async {
        axum::Json(json!({"elements":[{"id":"0123456789abcdef0123456789abcdef","name":"Arts de la table"}]}))
    }));
    tokio::spawn(async move { axum::serve(listener, shop).await.unwrap() });
    env.admin
        .ok(
            Method::POST,
            "/api/v1/spaces/shop/kits/starter/install",
            json!({}),
        )
        .await;
    env.admin
        .ok(
            Method::PUT,
            "/api/v1/spaces/shop/commerce",
            json!({
                "provider":"shopware","storeUrl":format!("http://{addr}"),
                "accessKey":"SWTESTCATALOGUE0000","allowPrivateNetwork":true
            }),
        )
        .await;
    env.admin
        .ok(
            Method::POST,
            "/api/v1/spaces/shop/assistant/chat",
            say("catalogue"),
        )
        .await;
    let log = scripted.log.lock().unwrap();
    assert!(!log[0].1, "{log:?}");
    assert!(log[0].2.to_string().contains("Bol bleu"), "{log:?}");
    assert!(!log[0].2.to_string().contains("SWTESTCATALOGUE"));
    assert!(log[1].2.to_string().contains("Arts de la table"), "{log:?}");
    assert!(!log[2].1, "{log:?}");
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn whole_site_revision_and_approval(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    let admin = &env.admin;
    admin
        .ok(
            Method::POST,
            "/api/v1/spaces",
            json!({"name":"studio","organization":"acme","locales":["fr-FR"]}),
        )
        .await;
    env.consent("studio").await;
    let root = "/api/v1/spaces/studio";
    let chat = format!("{root}/assistant/chat");
    let first = admin.ok(Method::POST, &chat, say("site:initial")).await;
    assert_eq!(first["plan"]["actions"][0]["kind"], "install_kit");
    let theme = &first["plan"]["site"]["theme"];
    assert_eq!(theme["effect"], "aurora");
    assert_eq!(
        theme["shape"], "soft",
        "defaults complete the theme: {theme}"
    );
    let home = &first["plan"]["site"]["pages"][0]["fields"]["body"];
    let kinds: Vec<&str> = home
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["component"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "hero",
            "cards",
            "marquee",
            "features",
            "steps",
            "cta_banner"
        ]
    );
    assert_eq!(home[2]["fields"]["items"], "Chêne\nNoyer\nFrêne");
    assert_eq!(
        first["plan"]["site"]["pages"][1]["fields"]["body"][0]["component"],
        "page_header"
    );
    let mut refine = say("site:edit");
    refine["previousSite"] = first["plan"]["id"].clone();
    let other = env.user("other@example.org", "studio", "owner").await;
    assert_eq!(
        other.post(&chat, refine.clone()).await.status(),
        StatusCode::NOT_FOUND
    );
    env.space("beta", None).await;
    env.consent("beta").await;
    assert_eq!(
        admin
            .post("/api/v1/spaces/beta/assistant/chat", refine.clone())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let next = admin.ok(Method::POST, &chat, refine).await;
    assert_eq!(
        next["plan"]["site"]["pages"][0]["fields"]["body"][0]["fields"]["title"],
        "Bienvenue"
    );
    assert_eq!(count(&env, "studio").await, 0);
    let apply = |r: &Value| {
        format!(
            "{root}/assistant/plans/{}/apply",
            r["plan"]["id"].as_str().unwrap()
        )
    };
    let result = admin.ok(Method::POST, &apply(&next), json!({})).await;
    assert!(result["failed"].is_null(), "{result}");
    assert_eq!(count(&env, "studio").await, 5);
    let home = admin
        .json(&format!(
            "{root}/contents/{}",
            result["applied"][1]["contentId"].as_str().unwrap()
        ))
        .await;
    assert_eq!(home["state"], "draft");
    assert_eq!(home["document"]["seo"]["title"], "Atelier");
    let header = admin
        .json(&format!(
            "{root}/contents/{}",
            result["applied"][3]["contentId"].as_str().unwrap()
        ))
        .await;
    assert_eq!(header["path"], "/globals/header");
    assert_eq!(
        header["document"]["fields"]["items"][1]["fields"]["link"]["url"],
        "/contact"
    );
    let theme = admin
        .json(&format!(
            "{root}/contents/{}",
            result["applied"][5]["contentId"].as_str().unwrap()
        ))
        .await;
    assert_eq!(theme["path"], "/globals/theme");
    assert_eq!(theme["document"]["fields"]["mood"], "dark");
    let edit = admin
        .ok(
            Method::POST,
            &chat,
            say(&format!("theme-only:{}", theme["id"].as_str().unwrap())),
        )
        .await;
    let preview = &edit["plan"]["preview"];
    assert_eq!(preview["theme"]["motion"], "none", "{edit}");
    assert_eq!(preview["pages"][0]["key"], "/");
    assert_eq!(preview["pages"][0]["fields"], home["document"]["fields"]);
    assert_eq!(preview["pages"].as_array().unwrap().len(), 1);
    let old = admin.ok(Method::POST, &chat, say("site:initial")).await;
    let newer = admin.ok(Method::POST, &chat, say("site:initial")).await;
    assert_eq!(old["plan"]["actions"][0]["destructive"], true);
    assert!(admin.ok(Method::POST, &apply(&newer), json!({})).await["failed"].is_null());
    assert_eq!(
        admin.ok(Method::POST, &apply(&old), json!({})).await["failed"]["index"],
        0
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn connected_site_keeps_its_own_design(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    let admin = &env.admin;
    admin
        .ok(
            Method::POST,
            "/api/v1/spaces",
            json!({"name":"vitrine","organization":"acme","locales":["fr-FR"]}),
        )
        .await;
    env.consent("vitrine").await;
    let root = "/api/v1/spaces/vitrine";
    let chat = format!("{root}/assistant/chat");
    let has_theme = |r: &Value| {
        r["plan"]["actions"].as_array().unwrap().iter().any(|a| {
            a["title"].as_str().unwrap().contains("/globals/theme")
                || a["title"].as_str().unwrap().contains("Thème")
        })
    };
    // No connected site: the theme drives the preview and the export.
    let free = admin.ok(Method::POST, &chat, say("site:plain")).await;
    assert_eq!(free["plan"]["site"]["theme"]["mood"], "dark");
    assert!(has_theme(&free), "{}", free["plan"]["actions"]);
    // A site that renders the blocks but not the theme keeps its design.
    let mut blocks: Map<String, Value> = [
        "hero",
        "page_header",
        "card",
        "cards",
        "marquee",
        "feature_item",
        "features",
        "step_item",
        "steps",
        "cta_banner",
        "link_item",
        "contact",
    ]
    .iter()
    .map(|k| (k.to_string(), json!([1])))
    .collect();
    admin
        .ok(Method::PATCH, root, json!({"siteBlocks": blocks}))
        .await;
    let own = admin.ok(Method::POST, &chat, say("site:plain")).await;
    assert!(own["plan"]["site"]["theme"].is_null(), "{own}");
    assert!(!has_theme(&own));
    // Declaring site_theme lets Epic propose one again.
    blocks.insert("site_theme".into(), json!([1]));
    admin
        .ok(Method::PATCH, root, json!({"siteBlocks": blocks}))
        .await;
    let themed = admin.ok(Method::POST, &chat, say("site:plain")).await;
    assert_eq!(themed["plan"]["site"]["theme"]["effect"], "aurora");
    // A preview URL without a declaration: the design is unknown, so no theme.
    admin
        .ok(
            Method::PATCH,
            root,
            json!({"siteBlocks": null, "previewUrl": "https://site.example.org"}),
        )
        .await;
    let unknown = admin.ok(Method::POST, &chat, say("site:plain")).await;
    assert!(unknown["plan"]["site"]["theme"].is_null(), "{unknown}");
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn visual_review_tools_need_a_browser(pool: sqlx::PgPool) {
    // Without a configured browser the review tools are not offered.
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    env.space("alpha", None).await;
    env.consent("alpha").await;
    env.admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/assistant/chat",
            say("relecture"),
        )
        .await;
    let names = scripted.log.lock().unwrap()[0].2.clone();
    assert!(
        !names
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap().starts_with("review_")),
        "{names}"
    );
    assert_eq!(
        reqwest::Client::new()
            .get(format!("{}/assistant-review", env.base))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn visual_review_tools_fail_cleanly(pool: sqlx::PgPool) {
    // With a browser configured, the tools are listed and fail cleanly: no proposal,
    // bad viewport, forged ticket.
    let scripted = Arc::new(Scripted::default());
    let cfg = Config::for_tests("unused");
    let app = App::new(
        pool,
        epiccms_storage::Storage::memory(),
        Cache::disabled(),
        cfg.app_config(),
    )
    .with_chat(Arc::new(Shared(scripted.clone())))
    .with_review_browser("epiccms-no-such-browser");
    let env = start_with(app, cfg).await;
    scripted.base.set(env.base.clone()).unwrap();
    env.space("beta", None).await;
    env.consent("beta").await;
    env.admin
        .ok(
            Method::POST,
            "/api/v1/spaces/beta/assistant/chat",
            say("relecture"),
        )
        .await;
    let log = scripted.log.lock().unwrap().clone();
    let names = &log[0].2;
    assert!(
        names
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "review_proposal"),
        "{names}"
    );
    assert!(names.as_array().unwrap().iter().any(|n| n == "review_page"));
    assert!(
        log[1].1
            && log[1].2["message"]
                .as_str()
                .unwrap()
                .contains("nothing is staged"),
        "{:?}",
        log[1]
    );
    assert!(log[2].1, "{:?}", log[2]);
    // the review page exists but a job needs a valid, unused ticket
    assert_eq!(
        reqwest::Client::new()
            .get(format!("{}/assistant-review", env.base))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let job = reqwest::Client::new()
        .post(format!("{}/assistant-review/job", env.base))
        .header("x-review-ticket", "ecms_rev_forged")
        .send()
        .await
        .unwrap();
    assert_eq!(job.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn live_stream_follows_epic(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    let admin = &env.admin;
    admin
        .ok(
            Method::POST,
            "/api/v1/spaces",
            json!({"name":"direct","organization":"acme","locales":["fr-FR"]}),
        )
        .await;
    env.consent("direct").await;
    let stream = uuid::Uuid::new_v4();
    let url = format!("/api/v1/spaces/direct/assistant/streams/{stream}");
    let mut live = admin.get(&url).await;
    assert_eq!(live.status(), StatusCode::OK);
    assert!(
        live.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/event-stream")
    );
    // The id is bound to its owner: another user cannot follow it.
    let other = env.user("other@example.org", "direct", "owner").await;
    assert_eq!(other.get(&url).await.status(), StatusCode::NOT_FOUND);
    let reader = tokio::spawn(async move {
        let mut text = String::new();
        while let Ok(Some(chunk)) = live.chunk().await {
            text.push_str(&String::from_utf8_lossy(&chunk));
            if text.contains("\"type\":\"done\"") {
                break;
            }
        }
        text
    });
    let mut req = say("site:initial");
    req["stream"] = json!(stream);
    let r = admin
        .ok(Method::POST, "/api/v1/spaces/direct/assistant/chat", req)
        .await;
    assert!(r["plan"]["site"].is_object());
    let text = tokio::time::timeout(std::time::Duration::from_secs(10), reader)
        .await
        .expect("the stream ends with done")
        .unwrap();
    let events: Vec<Value> = text
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .map(|d| serde_json::from_str(d).unwrap())
        .collect();
    let kinds: Vec<&str> = events.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert!(
        kinds.contains(&"step") && kinds.contains(&"site"),
        "{kinds:?}"
    );
    assert_eq!(kinds.last(), Some(&"done"));
    assert!(
        events.iter().any(|e| e["text"] == "Compose le site"),
        "{events:?}"
    );
    // the rejected attempts are shown as corrections, not hidden
    assert!(events.iter().any(|e| e["error"] == true));
    let site = events.iter().find(|e| e["type"] == "site").unwrap();
    assert_eq!(site["site"]["theme"]["effect"], "aurora");
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn site_uses_images_of_the_media_library(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    env.space("alpha", None).await;
    env.consent("alpha").await;
    let a = &env.admin;
    let ticket = a
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/assets/uploads",
            json!({"filename":"atelier.png","mime":"image/png"}),
        )
        .await;
    let asset = ticket["asset"]["id"].as_str().unwrap().to_string();
    let path = format!("/api/v1/spaces/alpha/assets/{asset}");
    let upload = reqwest::Client::new()
        .put(format!("{}{path}/content", env.base))
        .header("x-upload-token", ticket["uploadToken"].as_str().unwrap())
        .body(include_bytes!("../../../tests/fixtures/sample-photo.png").to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(upload.status(), StatusCode::NO_CONTENT);
    a.ok(Method::POST, &format!("{path}/complete"), json!({}))
        .await;
    let r = a
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/assistant/chat",
            say(&format!("images:{asset}")),
        )
        .await;
    let log = scripted.log.lock().unwrap().clone();
    assert!(
        log[0].1 && log[0].2.to_string().contains("unknown_asset"),
        "{:?}",
        log[0]
    );
    assert!(
        log[1].1
            && log[1].2["message"]
                .as_str()
                .unwrap()
                .contains("goes with text"),
        "{:?}",
        log[1]
    );
    assert!(!log[2].1, "{:?}", log[2]);
    let site = &r["plan"]["site"];
    let body = &site["pages"][0]["fields"]["body"];
    assert_eq!(body[0]["fields"]["image"]["assetId"], asset.as_str());
    assert_eq!(body[0]["fields"]["image"]["alt"], "L'établi");
    let kinds: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["component"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["hero", "cards", "text_image", "gallery"]);
    assert_eq!(
        body[1]["fields"]["items"][0]["fields"]["image"]["assetId"],
        asset.as_str()
    );
    assert!(body[1]["fields"]["items"][1]["fields"]["image"].is_null());
    assert_eq!(body[3]["fields"]["columns"], "2");
    // The preview carries one signed URL per image, nothing else.
    let assets = site["assets"].as_object().unwrap();
    assert_eq!(assets.len(), 1);
    let url = assets[&asset]["url"].as_str().unwrap();
    assert!(url.contains("sig=") && url.contains(&asset), "{url}");
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn revise_site_changes_only_what_is_given(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    let admin = &env.admin;
    admin
        .ok(
            Method::POST,
            "/api/v1/spaces",
            json!({"name":"retouche","organization":"acme","locales":["fr-FR"]}),
        )
        .await;
    env.consent("retouche").await;
    let chat = "/api/v1/spaces/retouche/assistant/chat";
    let first = admin.ok(Method::POST, chat, say("site:initial")).await;
    let mut req = say("retouche");
    req["previousSite"] = first["plan"]["id"].clone();
    let r = admin.ok(Method::POST, chat, req).await;
    let log = scripted.log.lock().unwrap().clone();
    let broken = log.iter().find(|l| l.0 == "revise(broken)").unwrap();
    assert!(broken.1, "{broken:?}");
    let ok = log.iter().find(|l| l.0 == "revise").unwrap();
    assert!(!ok.1, "{ok:?}");
    let site = &r["plan"]["site"];
    // changed keys only: the rest of the theme is kept
    assert_eq!(site["theme"]["mood"], "light");
    assert_eq!(site["theme"]["accent"], "#0055ff");
    assert_eq!(site["theme"]["effect"], "aurora");
    let keys: Vec<&str> = site["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["/", "/contact", "/atelier"]);
    assert_eq!(
        site["pages"][0]["fields"]["body"][0]["fields"]["title"],
        "Retouché"
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn content_goes_to_the_model_only_with_consent(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    env.space("alpha", None).await;
    let a = &env.admin;
    let chat = "/api/v1/spaces/alpha/assistant/chat";
    let status = a.json("/api/v1/spaces/alpha/assistant").await;
    assert_eq!(status["consent"], false);
    assert_eq!(status["canConsent"], true);
    let refused = a.post(chat, say("relecture")).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    let body: Value = refused.json().await.unwrap();
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .contains("assistant_consent_required"),
        "{body}"
    );
    assert!(
        scripted.tokens.lock().unwrap().is_empty(),
        "nothing reached the model"
    );
    // only someone who manages the settings can agree
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    let url = "/api/v1/spaces/alpha/assistant/consent";
    assert_eq!(
        editor.send(Method::PUT, url, json!({})).await.status(),
        StatusCode::FORBIDDEN
    );
    let given = a.ok(Method::PUT, url, json!({})).await;
    assert_eq!(given["consent"], true);
    a.ok(Method::POST, chat, say("relecture")).await;
    let withdrawn = a.ok(Method::DELETE, url, json!({})).await;
    assert_eq!(withdrawn["consent"], false);
    assert_eq!(
        a.post(chat, say("relecture")).await.status(),
        StatusCode::FORBIDDEN
    );
    let audit = a.json("/api/v1/spaces/alpha/audit?limit=50").await;
    let actions: Vec<String> = audit["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap().to_string())
        .collect();
    assert!(
        actions.iter().any(|x| x == "assistant.consent_given"),
        "{actions:?}"
    );
    assert!(actions.iter().any(|x| x == "assistant.consent_withdrawn"));
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn assistant_requests_have_a_daily_quota(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let cfg = Config::for_tests("unused");
    let mut app_cfg = cfg.app_config();
    app_cfg.assistant_daily_limit = 1;
    let app = App::new(
        pool,
        epiccms_storage::Storage::memory(),
        Cache::disabled(),
        app_cfg,
    )
    .with_chat(Arc::new(Shared(scripted.clone())));
    let env = start_with(app, cfg).await;
    scripted.base.set(env.base.clone()).unwrap();
    env.space("alpha", None).await;
    env.consent("alpha").await;
    let chat = "/api/v1/spaces/alpha/assistant/chat";
    env.admin.ok(Method::POST, chat, say("relecture")).await;
    let second = env.admin.post(chat, say("relecture")).await;
    assert_eq!(second.status(), StatusCode::TOO_MANY_REQUESTS);
    let body: Value = second.json().await.unwrap();
    assert!(body["detail"].as_str().unwrap().contains("Quota"), "{body}");
}

async fn count(env: &Env, space: &str) -> usize {
    env.admin
        .json(&format!("/api/v1/spaces/{space}/contents?limit=100"))
        .await["data"]
        .as_array()
        .unwrap()
        .len()
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn template_is_previewed_before_applying(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    env.space("alpha", None).await;
    env.consent("alpha").await;
    let p = env.page("alpha", "Accueil", "/home").await;
    let admin = &env.admin;
    admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/templates",
            json!({"name":"Modele","from":{"contentId":p["id"]}}),
        )
        .await;
    let chat = admin
        .ok(
            Method::POST,
            "/api/v1/spaces/alpha/assistant/chat",
            say("modèle"),
        )
        .await;
    {
        let log = scripted.log.lock().unwrap();
        assert!(
            log.iter().any(|(n, err, v)| n == "list_templates"
                && !*err
                && v.to_string().contains("modele")),
            "{log:?}"
        );
    }
    let plan = &chat["plan"];
    assert_eq!(plan["actions"][0]["details"][1], "Bloc : Hero");
    assert_eq!(count(&env, "alpha").await, 1);
    let result = admin
        .ok(
            Method::POST,
            &format!(
                "/api/v1/spaces/alpha/assistant/plans/{}/apply",
                plan["id"].as_str().unwrap()
            ),
            json!({}),
        )
        .await;
    let id = result["applied"][0]["contentId"].as_str().unwrap();
    let new = admin
        .json(&format!("/api/v1/spaces/alpha/contents/{id}"))
        .await;
    assert_eq!(new["document"]["fields"]["title"], "Nouvelle page");
    assert_eq!(
        new["document"]["fields"]["body"][0]["fields"]["title"],
        "Hero Accueil"
    );
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn chat_disabled_by_default(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    env.consent("alpha").await;
    assert_eq!(
        env.admin.json("/api/v1/spaces/alpha/assistant").await["chat"],
        false
    );
    let r = env
        .admin
        .post("/api/v1/spaces/alpha/assistant/chat", say("bonjour"))
        .await;
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn plans_are_staged_then_applied(pool: sqlx::PgPool) {
    let scripted = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(scripted.clone()))).await;
    scripted.base.set(env.base.clone()).unwrap();
    env.space("alpha", None).await;
    env.consent("alpha").await;
    env.space("beta", None).await;
    env.consent("beta").await;
    let admin = &env.admin;
    let chat = "/api/v1/spaces/alpha/assistant/chat";
    assert_eq!(
        admin.json("/api/v1/spaces/alpha/assistant").await["chat"],
        true
    );
    let before = count(&env, "alpha").await;

    // A new page: invalid proposals are reported to the model, valid ones staged.
    let r = admin.ok(Method::POST, chat, say("page")).await;
    assert_eq!(r["provider"], "scripted");
    let plan = r["plan"].clone();
    assert_eq!(plan["actions"].as_array().unwrap().len(), 1);
    assert_eq!(plan["actions"][0]["kind"], "create_page");
    assert_eq!(plan["actions"][0]["details"][1], "Bloc : Hero");
    assert_eq!(plan["preview"]["pages"][0]["key"], "/services");
    assert_eq!(
        plan["preview"]["pages"][0]["fields"]["body"][0]["fields"]["title"],
        "Le bois, travaillé à la main"
    );
    {
        let log = scripted.log.lock().unwrap();
        assert!(
            log.iter().any(|(n, err, v)| n == "propose_page(bad)"
                && *err
                && v["issues"][0]["code"] == "unknown_component"),
            "{log:?}"
        );
        assert!(log.iter().any(|(n, err, _)| n == "propose_page" && !*err));
    }
    assert_eq!(
        count(&env, "alpha").await,
        before,
        "nothing written before apply"
    );

    // The session token dies with the request.
    let token = scripted.tokens.lock().unwrap().last().unwrap().clone();
    let r = reqwest::Client::new()
        .post(format!("{}/assistant-mcp", env.base))
        .bearer_auth(&token)
        .header("accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "get_plan", "arguments": {}}}))
        .send()
        .await
        .unwrap();
    let body = r.text().await.unwrap_or_default();
    assert!(
        !body.contains("Services") && !body.contains("\"actions\""),
        "{body}"
    );

    // Another user cannot apply it; the author applies it once.
    let editor = env.user("editor@example.org", "alpha", "editor").await;
    let apply = format!(
        "/api/v1/spaces/alpha/assistant/plans/{}/apply",
        plan["id"].as_str().unwrap()
    );
    assert_eq!(
        editor.post(&apply, json!({})).await.status(),
        StatusCode::NOT_FOUND
    );
    let done = admin.ok(Method::POST, &apply, json!({})).await;
    assert_eq!(done["failed"], Value::Null);
    let page_id = done["applied"][0]["contentId"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(done["applied"][0]["version"], 1);
    let page = admin
        .json(&format!("/api/v1/spaces/alpha/contents/{page_id}"))
        .await;
    assert_eq!(page["path"], "/services");
    assert_eq!(page["publishedVersion"], Value::Null);
    let body = &page["document"]["fields"]["body"];
    assert_eq!(body[0]["fields"]["title"], "Le bois, travaillé à la main");
    assert_eq!(body[1]["fields"]["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        admin.post(&apply, json!({})).await.status(),
        StatusCode::NOT_FOUND
    );

    // Changes accumulate into one action, translations are staged too.
    let r = admin
        .ok(
            Method::POST,
            chat,
            json!({"messages": [{"role": "user", "content": "modifie Le bois, à Lyon"}], "context": {"contentId": page_id}}),
        )
        .await;
    let actions = r["plan"]["actions"].as_array().unwrap().clone();
    assert_eq!(actions.len(), 2, "{actions:?}");
    assert_eq!(actions[0]["kind"], "update_content");
    assert_eq!(actions[1]["kind"], "create_translation");
    let plan_id = r["plan"]["id"].as_str().unwrap().to_string();
    // The plan shows both pages as they will look once applied.
    let pages = r["plan"]["preview"]["pages"].as_array().unwrap().clone();
    assert!(r["plan"]["site"].is_null());
    let keys: Vec<&str> = pages.iter().map(|p| p["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["/services", "/services?en-GB"], "{pages:?}");
    assert_eq!(
        pages[0]["fields"]["body"][0]["fields"]["title"],
        "Le bois, à Lyon"
    );
    assert_eq!(pages[0]["fields"]["body"].as_array().unwrap().len(), 3);
    assert_eq!(
        pages[1]["fields"]["body"][0]["fields"]["title"],
        "Handcrafted wood"
    );
    assert_eq!(pages[1]["fields"]["body"][2]["fields"]["heading"], "Added");
    // Discarding writes nothing.
    let discard = format!("/api/v1/spaces/alpha/assistant/plans/{plan_id}");
    assert_eq!(
        admin
            .send(Method::DELETE, &discard, json!({}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        admin
            .json(&format!("/api/v1/spaces/alpha/contents/{page_id}"))
            .await["version"],
        1
    );
    // Same request again, then a concurrent edit makes the plan fail cleanly.
    let r = admin
        .ok(
            Method::POST,
            chat,
            json!({"messages": [{"role": "user", "content": "modifie Le bois, à Lyon"}], "context": {"contentId": page_id}}),
        )
        .await;
    let apply = format!(
        "/api/v1/spaces/alpha/assistant/plans/{}/apply",
        r["plan"]["id"].as_str().unwrap()
    );
    let good = admin.ok(Method::POST, &apply, json!({})).await;
    assert_eq!(good["failed"], Value::Null, "{good}");
    assert_eq!(
        good["applied"][0]["version"], 2,
        "one revision for both changes"
    );
    let fr = admin
        .json(&format!("/api/v1/spaces/alpha/contents/{page_id}"))
        .await;
    assert_eq!(
        fr["document"]["fields"]["body"][0]["fields"]["title"],
        "Le bois, à Lyon"
    );
    assert_eq!(
        fr["document"]["fields"]["body"][2]["fields"]["heading"],
        "Ajouté"
    );
    let en = admin
        .json(&format!(
            "/api/v1/spaces/alpha/contents/{page_id}?locale=en-GB"
        ))
        .await;
    assert_eq!(
        en["document"]["fields"]["body"][0]["fields"]["title"],
        "Handcrafted wood"
    );
    assert_eq!(
        en["document"]["fields"]["body"][2]["fields"]["heading"], "Added",
        "the translation includes the pending block and its later change"
    );
    {
        let log = scripted.log.lock().unwrap();
        let en = log
            .iter()
            .find(|(n, _, _)| n == "propose_changes(en)")
            .unwrap();
        assert!(!en.1, "{:?}", en.2);
    }
    let r = admin
        .ok(Method::POST, chat, json!({"messages": [{"role": "user", "content": "modifie Encore"}], "context": {"contentId": page_id}}))
        .await;
    admin
        .ok(
            Method::POST,
            &format!("/api/v1/spaces/alpha/contents/{page_id}/revisions"),
            json!({"expectedVersion": 2, "operations": [{"op": "set_field", "field": "title", "value": "Ailleurs"}]}),
        )
        .await;
    let apply = format!(
        "/api/v1/spaces/alpha/assistant/plans/{}/apply",
        r["plan"]["id"].as_str().unwrap()
    );
    let late = admin.ok(Method::POST, &apply, json!({})).await;
    assert_eq!(late["applied"], json!([]));
    assert_eq!(late["failed"]["index"], 0);
    assert_eq!(
        admin
            .json(&format!("/api/v1/spaces/alpha/contents/{page_id}"))
            .await["version"],
        3
    );

    // Isolation: the session cannot read or stage in another space.
    let other = env.page("beta", "Autre", "/autre").await;
    let other_id = other["id"].as_str().unwrap();
    let r = admin
        .ok(Method::POST, chat, say(&format!("lis {other_id}")))
        .await;
    assert_eq!(r["plan"], Value::Null);
    {
        let log = scripted.log.lock().unwrap();
        let last: Vec<_> = log.iter().rev().take(2).collect();
        assert!(
            last.iter().all(|(_, err, v)| *err && v["status"] == 404),
            "{last:?}"
        );
    }

    // Components: staged, usable in a staged page, created first on apply.
    let r = admin.ok(Method::POST, chat, say("composant")).await;
    let actions = r["plan"]["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 2, "{r}");
    let apply = format!(
        "/api/v1/spaces/alpha/assistant/plans/{}/apply",
        r["plan"]["id"].as_str().unwrap()
    );
    let done = admin.ok(Method::POST, &apply, json!({})).await;
    assert_eq!(done["failed"], Value::Null, "{done}");
    assert_eq!(done["applied"][0]["kind"], "create_component");
    admin.json("/api/v1/spaces/alpha/components/timeline").await;

    // Rights: an editor may not stage components; viewers and tokens may not chat.
    let r = editor.ok(Method::POST, chat, say("composant")).await;
    assert!(
        r["plan"].is_null()
            || r["plan"]["actions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|a| a["kind"] != "create_component"),
        "{r}"
    );
    let viewer = env.user("viewer@example.org", "alpha", "viewer").await;
    assert_eq!(
        viewer.post(chat, say("page")).await.status(),
        StatusCode::FORBIDDEN
    );
    let token = env
        .token("alpha", "management", &["content:read", "content:write"])
        .await;
    let r = reqwest::Client::new()
        .post(format!("{}{chat}", env.base))
        .bearer_auth(&token)
        .json(&say("page"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // A forged or MCP token is refused by the assistant endpoint.
    let r = reqwest::Client::new()
        .post(format!("{}/assistant-mcp", env.base))
        .bearer_auth("ecms_ast_forged")
        .header("accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "get_plan", "arguments": {}}}))
        .send()
        .await
        .unwrap();
    assert!(!r.text().await.unwrap_or_default().contains("\"actions\""));

    // Audit.
    let audit = admin
        .json("/api/v1/spaces/alpha/audit?action=assistant.plan_applied&limit=50")
        .await;
    assert_eq!(audit["data"].as_array().unwrap().len(), 4);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn simulated_epic_end_to_end(pool: sqlx::PgPool) {
    let env = start_chat(pool, Arc::new(SimulatedChat)).await;
    env.space("alpha", None).await;
    env.consent("alpha").await;
    let admin = &env.admin;
    let chat = "/api/v1/spaces/alpha/assistant/chat";
    let r = admin.ok(Method::POST, chat, say("Bonjour")).await;
    assert_eq!(r["plan"], Value::Null);
    let r = admin
        .ok(
            Method::POST,
            chat,
            say("Crée une page Services (menuiserie, restauration, agencement)"),
        )
        .await;
    assert_eq!(
        r["plan"]["actions"][0]["title"],
        "Créer la page « Services »"
    );
    let apply = format!(
        "/api/v1/spaces/alpha/assistant/plans/{}/apply",
        r["plan"]["id"].as_str().unwrap()
    );
    let done = admin.ok(Method::POST, &apply, json!({})).await;
    let id = done["applied"][0]["contentId"]
        .as_str()
        .unwrap()
        .to_string();
    let page = admin
        .json(&format!("/api/v1/spaces/alpha/contents/{id}"))
        .await;
    let cards = &page["document"]["fields"]["body"][1]["fields"]["items"];
    assert_eq!(cards[2]["fields"]["title"], "Agencement");
    let r = admin
        .ok(Method::POST, chat, json!({"messages": [{"role": "user", "content": "Traduis cette page en anglais"}], "context": {"contentId": id}}))
        .await;
    assert_eq!(r["plan"]["actions"][0]["kind"], "create_translation");
    assert_eq!(r["plan"]["actions"][0]["locale"], "en-GB");
    // The parent grid is implemented but its nested cards are missing.
    admin
        .ok(
            Method::PATCH,
            "/api/v1/spaces/alpha",
            json!({"siteBlocks":{"hero":[1],"cards":[1]}}),
        )
        .await;
    let response = admin
        .post(
            chat,
            say("Crée une page Services (menuiserie, restauration, agencement)"),
        )
        .await;
    let result = response.json::<Value>().await.unwrap();
    assert!(result["plan"].is_null());
    assert_eq!(count(&env, "alpha").await, 1);
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn epic_prepares_a_campaign_with_a_shared_banner(pool: sqlx::PgPool) {
    let script = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(script.clone()))).await;
    script.base.set(env.base.clone()).unwrap();
    env.space("alpha", None).await;
    env.consent("alpha").await;
    let base = "/api/v1/spaces/alpha";
    env.admin
        .ok(
            Method::POST,
            &format!("{base}/kits/starter/install"),
            json!({}),
        )
        .await;
    let home = env.page("alpha", "Accueil", "/").await;
    let id = home["id"].as_str().unwrap();
    env.publish("alpha", id, 2).await;
    let chat = env
        .admin
        .ok(
            Method::POST,
            &format!("{base}/assistant/chat"),
            say(&format!("soldes:{id}")),
        )
        .await;
    for (name, failed, value) in script.log.lock().unwrap().iter() {
        assert_eq!(*failed, name == "campaign(unknown path)", "{name}: {value}");
    }
    let plan = &chat["plan"];
    let kinds: Vec<&str> = plan["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "save_block",
            "update_content",
            "create_page",
            "create_campaign"
        ]
    );
    // the preview shows the banner itself, not a reference
    let shown = &plan["preview"]["pages"][0]["fields"]["body"][0];
    assert_eq!(shown["fields"]["title"], "Soldes d'hiver", "{plan}");
    // nothing before the approval
    assert_eq!(
        env.admin.json(&format!("{base}/campaigns")).await["campaigns"],
        json!([])
    );
    let applied = env
        .admin
        .ok(
            Method::POST,
            &format!(
                "{base}/assistant/plans/{}/apply",
                plan["id"].as_str().unwrap()
            ),
            json!({}),
        )
        .await;
    assert_eq!(applied["failed"], json!(null), "{applied}");
    let campaigns = env.admin.json(&format!("{base}/campaigns")).await;
    let campaign = &campaigns["campaigns"][0];
    assert_eq!(campaign["status"], "draft", "never scheduled by Epic");
    assert_eq!(campaign["items"].as_array().unwrap().len(), 3, "{campaign}");
    // the ordinary draft of the home page is back to its online version
    let draft = env.admin.json(&format!("{base}/contents/{id}")).await;
    assert_eq!(
        draft["document"]["fields"]["body"][0]["fields"]["title"],
        "Hero Accueil"
    );
    // and the person can schedule it as it is
    let url = format!(
        "{base}/campaigns/{}/schedule",
        campaign["id"].as_str().unwrap()
    );
    let scheduled = env.admin.ok(Method::POST, &url, json!({})).await;
    assert_eq!(scheduled["status"], "scheduled");
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn epic_proposes_and_adjusts_an_ab_test(pool: sqlx::PgPool) {
    let script = Arc::new(Scripted::default());
    let env = start_chat(pool, Arc::new(Shared(script.clone()))).await;
    script.base.set(env.base.clone()).unwrap();
    env.space("alpha", None).await;
    env.consent("alpha").await;
    let base = "/api/v1/spaces/alpha";
    env.admin
        .ok(
            Method::POST,
            &format!("{base}/kits/starter/install"),
            json!({}),
        )
        .await;
    let home = env.page("alpha", "Accueil", "/").await;
    let id = home["id"].as_str().unwrap();
    let block = home["document"]["fields"]["body"][0]["id"]
        .as_str()
        .unwrap();
    let ask = async |text: String| {
        let chat = env
            .admin
            .ok(Method::POST, &format!("{base}/assistant/chat"), say(&text))
            .await;
        chat["plan"].clone()
    };
    let apply = async |plan: &Value| {
        let url = format!(
            "{base}/assistant/plans/{}/apply",
            plan["id"].as_str().unwrap()
        );
        let r = env.admin.ok(Method::POST, &url, json!({})).await;
        assert_eq!(r["failed"], json!(null), "{r}");
    };
    let plan = ask(format!("ab:{id}/{block}")).await;
    assert!(plan.is_object(), "{:?}", script.log.lock().unwrap());
    // the preview of the proposal shows version B
    let shown = &plan["preview"]["pages"][0]["fields"]["body"][0];
    assert_eq!(shown["experiment"]["show"], "b", "{plan}");
    apply(&plan).await;
    let tests = env.admin.json(&format!("{base}/experiments")).await;
    let t = &tests[0];
    assert_eq!(
        (&t["status"], &t["share"], &t["name"]),
        (&json!("draft"), &json!(20), &json!("Titre direct"))
    );
    let doc = env.admin.json(&format!("{base}/contents/{id}")).await;
    let section = &doc["document"]["fields"]["body"][0];
    assert_eq!(
        section["fields"]["a"][0]["id"], block,
        "A keeps its identity"
    );
    assert_eq!(section["fields"]["b"][0]["style"]["background"], "dark");

    env.publish("alpha", id, doc["version"].as_i64().unwrap())
        .await;
    let test = t["id"].as_str().unwrap();
    env.admin
        .ok(
            Method::PUT,
            &format!("{base}/experiments/{test}"),
            json!({"action":"start"}),
        )
        .await;
    let plan = ask(format!("ab-decide:{test}")).await;
    // staged: the split does not move before the approval
    let share = async || env.admin.json(&format!("{base}/experiments")).await[0]["share"].clone();
    assert_eq!(share().await, 20);
    apply(&plan).await;
    assert_eq!(share().await, 60);
    let log = script.log.lock().unwrap();
    assert!(
        log.iter()
            .any(|(n, failed, _)| n == "finish(no winner)" && *failed)
    );
}
