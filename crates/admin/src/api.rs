//! HTTP client for the Management API (same origin, session cookie + CSRF header).
use epiccms_shared_contracts::Problem;
use gloo_net::http::{Method, Request, RequestBuilder};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::cell::RefCell;

thread_local! {
    static CSRF: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn set_csrf(token: &str) {
    CSRF.with(|c| *c.borrow_mut() = token.to_string());
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub status: u16,
    pub problem: Option<Problem>,
}

impl ApiError {
    pub fn message(&self) -> String {
        match &self.problem {
            Some(p) => {
                let mut m = p.detail.clone().unwrap_or_else(|| p.title.clone());
                if let Some(first) = p.errors.first() {
                    m = format!("{m} — {} ({})", first.message, first.path);
                }
                m
            }
            None if self.status == 0 => "Le serveur est injoignable.".into(),
            None => format!("Erreur HTTP {}", self.status),
        }
    }
    pub fn is_conflict(&self) -> bool {
        self.status == 409 || self.status == 412
    }
    pub fn current_version(&self) -> Option<i32> {
        self.problem.as_ref().and_then(|p| p.current_version)
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

fn url(path: &str) -> String {
    if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/api/v1/{path}")
    }
}

fn builder(method: Method, path: &str) -> RequestBuilder {
    let csrf = CSRF.with(|c| c.borrow().clone());
    RequestBuilder::new(&url(path))
        .method(method)
        .header("x-csrf-token", &csrf)
}

async fn finish<T: DeserializeOwned>(req: Request) -> ApiResult<T> {
    let res = req.send().await.map_err(|_| ApiError {
        status: 0,
        problem: None,
    })?;
    let status = res.status();
    let text = res.text().await.unwrap_or_default();
    if (200..300).contains(&status) {
        let body = if text.is_empty() { "null" } else { &text };
        serde_json::from_str(body).map_err(|e| ApiError {
            status,
            problem: Some(Problem {
                kind: "client".into(),
                title: "réponse illisible".into(),
                status,
                detail: Some(e.to_string()),
                request_id: None,
                errors: vec![],
                current_version: None,
            }),
        })
    } else {
        if status == 401 && !url_is_login() {
            crate::state::on_unauthorized();
        }
        Err(ApiError {
            status,
            problem: serde_json::from_str(&text).ok(),
        })
    }
}

fn url_is_login() -> bool {
    web_sys::window()
        .and_then(|w| w.location().pathname().ok())
        .is_some_and(|p| p.starts_with("/login"))
}

pub async fn get<T: DeserializeOwned>(path: &str) -> ApiResult<T> {
    finish(builder(Method::GET, path).build().map_err(|_| ApiError {
        status: 0,
        problem: None,
    })?)
    .await
}

pub async fn send<B: Serialize, T: DeserializeOwned>(
    method: Method,
    path: &str,
    body: &B,
) -> ApiResult<T> {
    let req = builder(method, path).json(body).map_err(|_| ApiError {
        status: 0,
        problem: None,
    })?;
    finish(req).await
}

pub async fn post<B: Serialize, T: DeserializeOwned>(path: &str, body: &B) -> ApiResult<T> {
    send(Method::POST, path, body).await
}

pub async fn patch<B: Serialize, T: DeserializeOwned>(path: &str, body: &B) -> ApiResult<T> {
    send(Method::PATCH, path, body).await
}

pub async fn delete(path: &str) -> ApiResult<()> {
    let _: serde_json::Value =
        finish(
            builder(Method::DELETE, path)
                .build()
                .map_err(|_| ApiError {
                    status: 0,
                    problem: None,
                })?,
        )
        .await?;
    Ok(())
}

/// Raw upload of a file to an upload ticket URL.
pub async fn upload(upload_url: &str, token: &str, file: &web_sys::File) -> ApiResult<()> {
    let path = upload_url
        .find("/api/")
        .map(|i| &upload_url[i..])
        .unwrap_or(upload_url)
        .to_string();
    let req = RequestBuilder::new(&path)
        .method(Method::PUT)
        .header("x-upload-token", token)
        .body(wasm_bindgen::JsValue::from(file.clone()))
        .map_err(|_| ApiError {
            status: 0,
            problem: None,
        })?;
    let _: serde_json::Value = finish(req).await?;
    Ok(())
}

pub fn enc(s: &str) -> String {
    js_sys::encode_uri_component(s)
        .as_string()
        .unwrap_or_default()
}

pub async fn storyblok(
    path: &str,
    body: wasm_bindgen::JsValue,
    confirm: Option<String>,
) -> ApiResult<epiccms_shared_contracts::StoryblokReport> {
    let mime = if body.is_string() {
        "application/json"
    } else {
        "application/octet-stream"
    };
    let mut request = builder(Method::POST, path).header("content-type", mime);
    if let Some(value) = confirm {
        request = request.header("x-import-confirm", &value);
    }
    let request = request.body(body).map_err(|_| ApiError {
        status: 0,
        problem: None,
    })?;
    finish(request).await
}
