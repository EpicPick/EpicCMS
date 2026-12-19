//! Phase 3 gate with a real MCP client (official rmcp SDK over Streamable HTTP):
//! schema, draft page, blocks, dry-run, idempotency, preview, publication request,
//! human approval, refusals and audit.
mod common;
use common::*;
use reqwest::{Method, StatusCode};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ReadResourceRequestParams};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Map, Value, json};

type Client = rmcp::service::RunningService<rmcp::RoleClient, ()>;

async fn connect(base: &str, token: &str) -> Client {
    let cfg = StreamableHttpClientTransportConfig::with_uri(format!("{base}/mcp"))
        .auth_header(token.to_string());
    let transport = StreamableHttpClientTransport::with_client(reqwest::Client::new(), cfg);
    ().serve(transport).await.expect("mcp client connects")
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

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn agent_drafts_human_publishes(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", Some("http://localhost:4000/")).await;
    env.space("beta", None).await;
    // approval_required policy, MCP token with publish scope but no destructive scope
    env.admin
        .ok(
            Method::PATCH,
            "/api/v1/spaces/alpha",
            json!({"agentPublishPolicy": "approval_required"}),
        )
        .await;
    let token = env
        .token(
            "alpha",
            "mcp",
            &[
                "spaces:read",
                "schemas:read",
                "schemas:write",
                "content:read",
                "content:write",
                "content:publish",
                "assets:read",
                "assets:write",
                "preview:read",
            ],
        )
        .await;

    // unauthenticated / wrong token kind is refused at the HTTP layer
    let r = reqwest::Client::new()
        .post(format!("{}/mcp", env.base))
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let delivery = env.token("alpha", "delivery", &[]).await;
    let r = reqwest::Client::new()
        .post(format!("{}/mcp", env.base))
        .bearer_auth(&delivery)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    let c = connect(&env.base, &token).await;
    let tools = c.list_all_tools().await.unwrap();
    let names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
    assert!(names.contains(&"create_component".to_string()));
    assert!(
        !names.contains(&"remove_block".to_string()),
        "destructive tool hidden without content:destructive"
    );
    assert!(
        !names.contains(&"export_space".to_string()),
        "export hidden without export:read"
    );

    // the agent only sees its own space
    let (err, spaces) = call(&c, "list_spaces", json!({})).await;
    assert!(!err);
    assert_eq!(spaces["items"].as_array().unwrap().len(), 1);
    let (err, res) = call(&c, "list_contents", json!({"space": "beta"})).await;
    assert!(err);
    assert_eq!(res["status"], 404);

    // 1. schema
    let (err, comp) = call(&c, "create_component", json!({"space": "alpha", "schema": {"key": "banner", "kind": "nested", "name": "Bannière", "fields": [{"key": "message", "type": "text", "required": true, "maxLength": 80}]}})).await;
    assert!(!err, "{comp}");
    // invalid arguments are rejected with context
    let (err, res) = call(
        &c,
        "create_content",
        json!({"space": "alpha", "type": "page", "name": "x", "unexpected": true}),
    )
    .await;
    assert!(err);
    assert_eq!(res["error"], "validation-failed");

    // 2. draft page
    let (err, page) = call(
        &c,
        "create_content",
        json!({"space": "alpha", "type": "page", "name": "Offre IA", "path": "/offre"}),
    )
    .await;
    assert!(!err, "{page}");
    let id = page["id"].as_str().unwrap().to_string();
    assert_eq!(page["version"], 1);

    // 3. blocks: dry-run writes nothing
    let (err, dry) = call(&c, "add_block", json!({"space": "alpha", "content_id": id, "expected_revision": 1, "field": "body", "component": "hero", "fields": {"title": "Proposé par un agent"}, "dry_run": true})).await;
    assert!(!err, "{dry}");
    assert_eq!(dry["dryRun"], true);
    assert_eq!(dry["version"], 1);
    let (_, current) = call(
        &c,
        "get_content",
        json!({"space": "alpha", "content_id": id}),
    )
    .await;
    assert_eq!(current["version"], 1);

    // idempotent add
    let args = json!({"space": "alpha", "content_id": id, "expected_revision": 1, "field": "body", "component": "hero", "fields": {"title": "Proposé par un agent"}, "idempotency_key": "agent-key-1"});
    let (err, added) = call(&c, "add_block", args.clone()).await;
    assert!(!err, "{added}");
    assert_eq!(added["version"], 2);
    let (err, again) = call(&c, "add_block", args).await;
    assert!(!err);
    assert_eq!(
        again["version"], 2,
        "same idempotency key returns the same result"
    );
    let block = added["createdBlocks"][0].as_str().unwrap().to_string();

    // stale revision -> conflict
    let (err, res) = call(&c, "update_block", json!({"space": "alpha", "content_id": id, "expected_revision": 1, "block_id": block, "fields": {"title": "x"}})).await;
    assert!(err);
    assert_eq!(res["status"], 409);
    assert_eq!(res["currentVersion"], 2);
    let (err, upd) = call(&c, "update_block", json!({"space": "alpha", "content_id": id, "expected_revision": 2, "block_id": block, "fields": {"title": "Titre affiné"}})).await;
    assert!(!err, "{upd}");
    assert_eq!(upd["version"], 3);
    // MCP cannot do what REST forbids: invalid values are rejected the same way
    let (err, res) = call(&c, "update_block", json!({"space": "alpha", "content_id": id, "expected_revision": 3, "block_id": block, "fields": {"variant": "neon"}})).await;
    assert!(err);
    assert_eq!(res["issues"][0]["code"], "invalid_option");
    // destructive tool refused (scope)
    let (err, res) = call(
        &c,
        "remove_block",
        json!({"space": "alpha", "content_id": id, "expected_revision": 3, "block_id": block}),
    )
    .await;
    assert!(err);
    assert_eq!(res["status"], 403);

    // 4. preview and validation
    let (err, preview) = call(
        &c,
        "preview_content",
        json!({"space": "alpha", "content_id": id}),
    )
    .await;
    assert!(!err, "{preview}");
    assert!(
        preview["previewUrl"]
            .as_str()
            .unwrap()
            .contains("epic_preview=")
    );
    assert!(
        !preview.to_string().contains("ecms_prv_"),
        "the preview token is not leaked to the agent"
    );
    assert_eq!(
        preview["draft"]["data"]["content"]["body"][0]["fields"]["title"],
        "Titre affiné"
    );
    let (err, report) = call(
        &c,
        "validate_content",
        json!({"space": "alpha", "content_id": id}),
    )
    .await;
    assert!(!err);
    assert_eq!(report["valid"], true);
    let (_, diff) = call(
        &c,
        "compare_revisions",
        json!({"space": "alpha", "content_id": id, "from": 2, "to": 3}),
    )
    .await;
    assert_eq!(
        diff["diff"]["blocksChanged"][0]["fields"][0]["field"],
        "title"
    );

    // 5. publication: refused without approval, request, human approves, then allowed
    let (err, res) = call(
        &c,
        "publish_content",
        json!({"space": "alpha", "content_id": id, "revision": 3}),
    )
    .await;
    assert!(err);
    assert_eq!(res["status"], 403);
    let (err, req) = call(
        &c,
        "request_publication",
        json!({"space": "alpha", "content_id": id, "revision": 3, "note": "prêt"}),
    )
    .await;
    assert!(!err, "{req}");
    let req_id = req["id"].as_str().unwrap();
    // the agent cannot approve its own request through REST either (MCP token refused there)
    let r = reqwest::Client::new()
        .post(format!(
            "{}/api/v1/spaces/alpha/publication-requests/{req_id}/decision",
            env.base
        ))
        .bearer_auth(&token)
        .json(&json!({"decision": "approve"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    // a newer revision is not covered by the approval of revision 3
    env.admin
        .ok(
            Method::POST,
            &format!("/api/v1/spaces/alpha/publication-requests/{req_id}/decision"),
            json!({"decision": "approve"}),
        )
        .await;
    let (err, _) = call(&c, "update_block", json!({"space": "alpha", "content_id": id, "expected_revision": 3, "block_id": block, "fields": {"title": "Changé après approbation"}})).await;
    assert!(!err);
    let (err, res) = call(
        &c,
        "publish_content",
        json!({"space": "alpha", "content_id": id, "revision": 4}),
    )
    .await;
    assert!(err, "approval of rev 3 must not authorise rev 4");
    assert_eq!(res["status"], 403);
    let (err, pubd) = call(
        &c,
        "publish_content",
        json!({"space": "alpha", "content_id": id, "revision": 3}),
    )
    .await;
    assert!(!err, "{pubd}");
    assert_eq!(pubd["publishedVersion"], 3);
    let (s, body) = env
        .delivery(&delivery, "/delivery/v1/alpha/content?slug=/offre")
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        body["data"]["content"]["body"][0]["fields"]["title"],
        "Titre affiné"
    );

    // resources apply scopes too
    let r = c
        .read_resource(ReadResourceRequestParams::new(
            "epiccms://spaces/alpha/guidelines",
        ))
        .await
        .unwrap();
    assert!(!r.contents.is_empty());
    assert!(
        c.read_resource(ReadResourceRequestParams::new(
            "epiccms://spaces/beta/schemas"
        ))
        .await
        .is_err()
    );

    // every agent write is audited as an MCP actor
    let audit = env
        .admin
        .json("/api/v1/spaces/alpha/audit?actor=mcp&limit=100")
        .await;
    let actions: Vec<&str> = audit["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    for a in [
        "component.created",
        "content.created",
        "content.revision_created",
        "publication.requested",
        "content.published",
    ] {
        assert!(actions.contains(&a), "missing MCP audit {a}: {actions:?}");
    }
    c.cancel().await.ok();
}

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn publish_forbidden_by_default_policy(pool: sqlx::PgPool) {
    let env = start(pool).await;
    env.space("alpha", None).await;
    let page = env.page("alpha", "A", "/a").await;
    let id = page["id"].as_str().unwrap();
    let token = env
        .token("alpha", "mcp", &["content:read", "content:publish"])
        .await;
    let c = connect(&env.base, &token).await;
    let (err, res) = call(
        &c,
        "publish_content",
        json!({"space": "alpha", "content_id": id, "revision": 2}),
    )
    .await;
    assert!(err);
    assert_eq!(res["status"], 403);
    assert!(
        res["message"]
            .as_str()
            .unwrap()
            .contains("request_publication")
    );
    c.cancel().await.ok();
}
