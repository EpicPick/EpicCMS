//! Read-only Management API. Credentials never become client defaults.
use super::*;
use reqwest::{Client, Response, header::HeaderValue};
use std::time::Duration;
use url::Url;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Connection {
    region: String,
    space_id: String,
    token: String,
}

pub(super) struct Reader {
    http: Client,
    remaining: usize,
}

fn unavailable() -> AppError {
    AppError::bad("Storyblok inaccessible. Vérifiez la connexion et réessayez.")
}
fn invalid() -> AppError {
    AppError::bad("Réponse Storyblok incomplète ou invalide. Relancez la simulation.")
}
fn too_large() -> AppError {
    AppError::PayloadTooLarge("Limite de taille ou de nombre d’éléments Storyblok dépassée.".into())
}

impl Reader {
    async fn get(
        &mut self,
        url: Url,
        auth: Option<&HeaderValue>,
        limit: usize,
    ) -> AppResult<(Vec<u8>, Option<usize>)> {
        let mut retries = 0;
        let mut response: Response = loop {
            let mut request = self.http.get(url.clone());
            if let Some(token) = auth {
                request = request.header(reqwest::header::AUTHORIZATION, token.clone());
                tokio::time::sleep(Duration::from_millis(340)).await;
            }
            let res = request.send().await.map_err(|_| unavailable())?;
            match res.status().as_u16() {
                200 => break res,
                429 if retries < 2 => {
                    retries += 1;
                    let delay = res
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                        .unwrap_or(2);
                    if delay > 15 {
                        return Err(AppError::bad(
                            "Quota Storyblok atteint. Réessayez plus tard.",
                        ));
                    }
                    tokio::time::sleep(Duration::from_secs(delay.max(1))).await;
                }
                429 => {
                    return Err(AppError::bad(
                        "Quota Storyblok atteint. Réessayez plus tard.",
                    ));
                }
                _ if auth.is_none() => {
                    return Err(AppError::bad(
                        "Média Storyblok inaccessible. Vérifiez son accès public.",
                    ));
                }
                401 | 403 => {
                    return Err(AppError::bad(
                        "Accès Storyblok refusé. Vérifiez le jeton et ses droits.",
                    ));
                }
                404 => {
                    return Err(AppError::bad(
                        "Espace ou story introuvable. Vérifiez la région et l’identifiant.",
                    ));
                }
                _ => return Err(unavailable()),
            }
        };
        let total = response
            .headers()
            .get("total")
            .map(|v| {
                v.to_str()
                    .map_err(|_| invalid())?
                    .parse::<usize>()
                    .map_err(|_| invalid())
            })
            .transpose()?;
        let max = limit.min(self.remaining);
        if response.content_length().is_some_and(|n| n > max as u64) {
            return Err(too_large());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
            if chunk.len() > max - bytes.len() {
                return Err(too_large());
            }
            bytes.extend_from_slice(&chunk);
        }
        self.remaining -= bytes.len();
        Ok((bytes, total))
    }

    async fn json(
        &mut self,
        url: String,
        token: &HeaderValue,
    ) -> AppResult<(Value, Option<usize>)> {
        let (bytes, total) = self
            .get(
                Url::parse(&url).map_err(|_| invalid())?,
                Some(token),
                16 * 1024 * 1024,
            )
            .await?;
        Ok((
            serde_json::from_slice(&bytes).map_err(|_| invalid())?,
            total,
        ))
    }

    async fn source(&mut self, base: &str, token: &HeaderValue) -> AppResult<Source> {
        let (defs, _) = self.json(format!("{base}/components"), token).await?;
        let mut components = array(defs, "components")?;
        if components.len() > 500 {
            return Err(too_large());
        }
        if components.is_empty() {
            return Err(invalid());
        }
        components.sort_by_key(|v| v["id"].as_u64());
        let mut index = BTreeMap::new();
        let mut page = 1;
        let mut expected = None;
        loop {
            let (list, total) = self
                .json(format!("{base}/stories?page={page}&per_page=100"), token)
                .await?;
            if total.is_some_and(|n| n > 5000) {
                return Err(too_large());
            }
            if page == 1 {
                expected = total
            }
            if expected != total {
                return Err(invalid());
            }
            let rows = array(list, "stories")?;
            if rows.is_empty() {
                break;
            }
            for row in rows {
                if index
                    .insert(row["id"].as_u64().ok_or_else(invalid)?, row)
                    .is_some()
                {
                    return Err(invalid());
                }
                if index.len() > 5000 {
                    return Err(too_large());
                }
            }
            if Some(index.len()) == expected {
                break;
            }
            page += 1;
        }
        if index.is_empty() || expected.is_some_and(|n| n != index.len()) {
            return Err(invalid());
        }
        let mut stories = Vec::with_capacity(index.len());
        for (id, row) in index {
            let mut story = if row["is_folder"] == true {
                row
            } else {
                let (mut detail, _) = self.json(format!("{base}/stories/{id}"), token).await?;
                if detail["story"]["id"] != id || !detail["story"]["content"].is_object() {
                    return Err(invalid());
                }
                detail["story"].take()
            };
            // Exclude volatile editor and lock metadata from confirmation.
            story.as_object_mut().ok_or_else(invalid)?.retain(|k, _| {
                matches!(
                    k.as_str(),
                    "uuid" | "name" | "full_slug" | "slug" | "lang" | "content" | "is_folder"
                )
            });
            stories.push(story);
        }
        Ok(Source {
            components,
            stories,
            files: HashMap::new(),
        })
    }

    pub(super) async fn download(
        &mut self,
        raw: &str,
        limit: usize,
    ) -> AppResult<(String, Vec<u8>)> {
        let url = media_url(raw)?;
        let name = assets::sanitize_filename(url.path().rsplit('/').next().unwrap_or_default())?;
        let (bytes, _) = self.get(url, None, limit).await?;
        Ok((name, bytes))
    }
}

fn media_url(raw: &str) -> AppResult<Url> {
    let denied = || {
        AppError::bad(
            "Seuls les médias publics HTTPS du CDN Storyblok sont acceptés. Utilisez un ZIP pour les autres médias.",
        )
    };
    let url = if raw.starts_with("//") {
        Url::parse(&format!("https:{raw}"))
    } else {
        Url::parse(raw)
    }
    .map_err(|_| denied())?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(
            url.host_str(),
            Some(
                "a.storyblok.com"
                    | "a2.storyblok.com"
                    | "a2-us.storyblok.com"
                    | "a2-ap.storyblok.com"
                    | "a-us.storyblok.com"
                    | "a-ca.storyblok.com"
                    | "a-ap.storyblok.com"
                    | "a.storyblokchina.cn"
            )
        )
        || !(url.path().starts_with("/f/") || url.path().starts_with("/g/"))
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(denied());
    }
    Ok(url)
}

pub(super) async fn load(data: &[u8]) -> AppResult<(Source, String, Reader)> {
    let c: Connection =
        serde_json::from_slice(data).map_err(|_| AppError::bad("Connexion Storyblok invalide."))?;
    let host = match c.region.as_str() {
        "eu" => "mapi.storyblok.com",
        "us" => "api-us.storyblok.com",
        "ca" => "api-ca.storyblok.com",
        "ap" => "api-ap.storyblok.com",
        "cn" => "app.storyblokchina.cn",
        _ => return Err(AppError::bad("Région Storyblok invalide.")),
    };
    let id = c
        .space_id
        .parse::<std::num::NonZeroU64>()
        .map_err(|_| AppError::bad("Space ID numérique requis."))?;
    if c.token.is_empty() || !c.token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(AppError::bad("Jeton personnel Storyblok invalide."));
    }
    let mut token = HeaderValue::from_str(&c.token).map_err(|_| invalid())?;
    token.set_sensitive(true);
    let base = format!("https://{host}/v1/spaces/{id}");
    let http = Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| unavailable())?;
    let mut reader = Reader {
        http,
        remaining: MAX_IMPORT_BYTES,
    };
    let source = reader.source(&base, &token).await?;
    let hash = sha256_hex(
        &serde_json::to_vec(&(base, &source.components, &source.stories)).map_err(|_| invalid())?,
    );
    Ok((source, hash, reader))
}

#[cfg(all(test, feature = "axum"))]
mod tests {
    use super::*;
    use axum::{Json, Router, extract::Request, routing::get};

    #[test]
    fn only_public_storyblok_files() {
        assert!(media_url("https://a.storyblok.com/f/123/hero.png").is_ok());
        assert_eq!(
            media_url("//a2-us.storyblok.com/g/123/photo.jpg")
                .unwrap()
                .scheme(),
            "https"
        );
        for raw in [
            "http://a.storyblok.com/f/a",
            "https://a.storyblok.com.example.org/f/a",
            "https://127.0.0.1/f/a",
            "https://a.storyblok.com/f/a?token=x",
            "https://a.storyblok.com:8443/f/x",
            "https://user@a.storyblok.com/f/a",
        ] {
            assert!(media_url(raw).is_err());
        }
    }

    #[tokio::test]
    async fn paged_index_details_and_anonymous_media() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let router = Router::new()
            .route(
                "/components",
                get(|req: Request| async move {
                    assert_eq!(req.headers()["authorization"], "synthetic");
                    Json(json!({"components":[{"id":1,"name":"page","is_root":true,"schema":{}}]}))
                }),
            )
            .route(
                "/stories",
                get(|req: Request| async move {
                    assert_eq!(req.headers()["authorization"], "synthetic");
                    let row = match req.uri().query().unwrap() {
                        "page=1&per_page=100" => {
                            json!({"id":4,"is_folder":true,"full_slug":"docs"})
                        }
                        "page=2&per_page=100" => json!({"id":5}),
                        _ => panic!("unexpected page"),
                    };
                    ([("total", "2")], Json(json!({"stories":[row]})))
                }),
            )
            .route(
                "/stories/5",
                get(|req: Request| async move {
                    assert_eq!(req.headers()["authorization"], "synthetic");
                    Json(json!({"story":{"id":5,"name":"Page","content":{"component":"page"}}}))
                }),
            )
            .route(
                "/photo",
                get(|req: Request| async move {
                    assert!(!req.headers().contains_key("authorization"));
                    "photo"
                }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut reader = Reader {
            http: Client::new(),
            remaining: 1024,
        };
        let src = reader
            .source(&base, &HeaderValue::from_static("synthetic"))
            .await
            .unwrap();
        assert_eq!(src.components.len(), 1);
        assert_eq!(src.stories.len(), 2);
        assert_eq!(src.stories[1]["content"]["component"], "page");
        let file = Url::parse(&format!("{base}/photo")).unwrap();
        assert_eq!(reader.get(file.clone(), None, 5).await.unwrap().0, b"photo");
        reader.remaining = 4;
        assert!(reader.get(file, None, 5).await.is_err());
        server.abort();
    }
}
