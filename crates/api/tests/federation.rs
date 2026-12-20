mod common;
use aws_lc_rs::{
    rsa::KeySize,
    signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair},
};
use axum::{
    Json, Router,
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use epiccms_application::{
    App,
    cache::Cache,
    federation::{Federation, authenticate_mcp},
    security,
};
use epiccms_domain::auth::Scope;
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[sqlx::test(migrator = "epiccms_persistence::MIGRATOR")]
async fn oidc_and_mcp_with_local_provider(pool: sqlx::PgPool) {
    let cfg = epiccms_api::config::Config::for_tests("unused");
    let mut app = App::new(
        pool,
        epiccms_storage::Storage::memory(),
        Cache::disabled(),
        cfg.app_config(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let uid = uuid::Uuid::now_v7();
    epiccms_persistence::identity::insert_user(&app.db, uid, "sso@example.org", "SSO", None, false)
        .await
        .unwrap();
    let config = json!({
        "oidc":{"issuer":issuer,"client_id":"web","client_secret":security::random_secret(),"users":{"alice":uid},
            "authorization_endpoint":format!("{issuer}/authorize"),"token_endpoint":format!("{issuer}/token"),"jwks_uri":format!("{issuer}/keys")},
        "oauth":{"issuer":issuer,"client_id":"mcp","client_secret":security::random_secret(),"introspection_endpoint":format!("{issuer}/check")}
    });
    // Plain HTTP is only used by this in-process fixture.
    assert!(
        Federation::parse(&serde_json::to_vec(&config).unwrap(), "https://cms.example").is_err()
    );
    app.federation = Arc::new(serde_json::from_value(config).unwrap());
    let env = common::start_with(app, cfg).await;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let init = client
        .get(format!("{}/api/v1/auth/oidc/start", env.base))
        .send()
        .await
        .unwrap();
    assert_eq!(init.status(), StatusCode::SEE_OTHER);
    let cookie = init.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let url = reqwest::Url::parse(init.headers()["location"].to_str().unwrap()).unwrap();
    let params = url
        .query_pairs()
        .into_owned()
        .collect::<std::collections::HashMap<_, _>>();
    assert_eq!(params["code_challenge_method"], "S256");
    let challenge = params["code_challenge"].clone();
    let key = RsaKeyPair::generate(KeySize::Rsa2048).unwrap();
    let jwks = json!({"keys":[{"kid":"test","kty":"RSA","alg":"RS256",
        "n":B64.encode(key.public_key().modulus().big_endian_without_leading_zero()),
        "e":B64.encode(key.public_key().exponent().big_endian_without_leading_zero())}]});
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let claims = json!({"sub":"alice","nonce":params["nonce"],"aud":"web","iss":issuer,"iat":now,"exp":now+120});
    let data = format!(
        "{}.{}",
        B64.encode(r#"{"alg":"RS256","kid":"test"}"#),
        B64.encode(claims.to_string())
    );
    let mut sig = vec![0; key.public_modulus_len()];
    key.sign(
        &RSA_PKCS1_SHA256,
        &aws_lc_rs::rand::SystemRandom::new(),
        data.as_bytes(),
        &mut sig,
    )
    .unwrap();
    let token = json!({"id_token":format!("{data}.{}",B64.encode(sig))});
    let response = Arc::new(Mutex::new(Value::Null));
    let mock = response.clone();
    let provider =
        Router::new()
            .route("/keys", get(move || async move { Json(jwks) }))
            .route(
                "/token",
                post(
                    move |axum::Form(form): axum::Form<
                        std::collections::HashMap<String, String>,
                    >| async move {
                        assert_eq!(
                            B64.encode(security::sha256(form["code_verifier"].as_bytes())),
                            challenge
                        );
                        Json(token)
                    },
                ),
            )
            .route(
                "/check",
                post(move || async move { Json(mock.lock().unwrap().clone()) }),
            );
    let server = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let callback = |cookie: &str| {
        client
            .post(format!("{}/api/v1/auth/oidc/callback", env.base))
            .header("cookie", cookie)
            .form(&[("code", "one-time"), ("state", &params["state"])])
            .send()
    };
    assert_eq!(
        callback("").await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let login = callback(cookie).await.unwrap();
    assert_eq!(login.status(), StatusCode::SEE_OTHER);
    let session = login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let info: Value = client
        .get(format!("{}/api/v1/auth/session", env.base))
        .header("cookie", session)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["user"]["id"], json!(uid));
    assert_eq!(
        callback(cookie).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    let space = env.space("alpha", None).await;
    let path = "/api/v1/spaces/alpha/tokens";
    let binding = json!({"name":"delegated","kind":"mcp","scopes":["content:read"],"oauth":{"clientId":"desk","subject":"alice"}});
    let grant = env
        .admin
        .ok(reqwest::Method::POST, path, binding.clone())
        .await;
    assert_eq!(grant["secret"], "");
    assert_eq!(
        env.admin.post(path, binding).await.status(),
        StatusCode::CONFLICT
    );
    let resource = env.app.url("/mcp");
    assert_eq!(
        env.admin
            .json("/.well-known/oauth-protected-resource/mcp")
            .await["resource"],
        resource
    );
    let request = client
        .post(format!("{}/mcp", env.base))
        .send()
        .await
        .unwrap();
    assert!(
        request.headers()["www-authenticate"]
            .to_str()
            .unwrap()
            .contains("resource_metadata")
    );
    let valid = json!({"iss":issuer,"aud":[resource],"active":true,"exp":now+120,"token_type":"Bearer",
        "space_id":space["id"],"client_id":"desk","sub":"alice","scope":"content:read content:write"});
    let bearer = security::random_secret();
    for (field, wrong) in [
        ("active", json!(false)),
        ("exp", json!(now - 1)),
        ("aud", json!("different")),
        ("iss", json!("different")),
        ("sub", json!("bob")),
        ("client_id", json!("other")),
        ("space_id", json!(uid)),
        ("scope", json!("content:write")),
    ] {
        let mut bad = valid.clone();
        bad[field] = wrong;
        *response.lock().unwrap() = bad;
        assert!(
            authenticate_mcp(&env.app, &bearer).await.is_err(),
            "{field}"
        );
    }
    *response.lock().unwrap() = valid;
    let actor = authenticate_mcp(&env.app, &bearer).await.unwrap();
    let access = env.app.access(&actor, "alpha").await.unwrap();
    assert!(access.can(Scope::ContentRead));
    assert!(!access.can(Scope::ContentWrite));
    use rmcp::{
        ServiceExt,
        transport::{
            StreamableHttpClientTransport,
            streamable_http_client::StreamableHttpClientTransportConfig,
        },
    };
    let transport = StreamableHttpClientTransport::with_client(
        Client::new(),
        StreamableHttpClientTransportConfig::with_uri(format!("{}/mcp", env.base))
            .auth_header(bearer.clone()),
    );
    let mcp = ().serve(transport).await.unwrap();
    assert!(!mcp.list_all_tools().await.unwrap().is_empty());
    mcp.cancel().await.unwrap();
    env.admin
        .ok(
            reqwest::Method::DELETE,
            &format!("{path}/{}", grant["token"]["id"].as_str().unwrap()),
            Value::Null,
        )
        .await;
    assert!(authenticate_mcp(&env.app, &bearer).await.is_err());
    server.abort();
}
