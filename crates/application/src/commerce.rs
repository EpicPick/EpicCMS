//! Shop connected to a space (ADR-010). EpicCMS stores product references only; the
//! shop stays the source of names, prices and stock. The CMS calls the shop solely
//! to search products for the picker, never while rendering.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::webhooks::{is_forbidden_ip, validate_url};
use crate::{App, SpaceAccess, audit};
use epiccms_domain::auth::Scope;
use epiccms_domain::document::{PRODUCT_PROVIDERS, valid_prestashop_id, valid_product_id};
use epiccms_persistence::spaces as repo;
use epiccms_shared_contracts::{
    CommerceCategoryDto, CommerceDto, CommerceProductDto, PutCommerceRequest,
};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::time::Duration;

const MAX_RESPONSE: usize = 2 * 1024 * 1024;

struct Stored {
    provider: String,
    store_url: String,
    access_key: String,
    allow_private_network: bool,
}

fn parse(v: &Value) -> Option<Stored> {
    Some(Stored {
        provider: v.get("provider")?.as_str()?.to_string(),
        store_url: v.get("storeUrl")?.as_str()?.to_string(),
        access_key: v.get("accessKey")?.as_str()?.to_string(),
        allow_private_network: v
            .get("allowPrivateNetwork")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn dto(s: &Stored) -> CommerceDto {
    CommerceDto {
        provider: s.provider.clone(),
        store_url: s.store_url.clone(),
        has_access_key: !s.access_key.is_empty(),
        allow_private_network: s.allow_private_network,
    }
}

async fn stored(app: &App, access: &SpaceAccess) -> AppResult<Option<Stored>> {
    Ok(repo::commerce(&app.db, access.id())
        .await?
        .as_ref()
        .and_then(parse))
}

/// The connected shop, without its access key.
pub async fn get(app: &App, access: &SpaceAccess) -> AppResult<Option<CommerceDto>> {
    access.require(Scope::SpacesRead)?;
    Ok(stored(app, access).await?.as_ref().map(dto))
}

fn valid_access_key(key: &str) -> bool {
    (8..=128).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Connects the space to a shop, or updates the connection.
pub async fn put(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: PutCommerceRequest,
) -> AppResult<CommerceDto> {
    access.require(Scope::SettingsWrite)?;
    if req.allow_private_network && !access.can(Scope::MembersWrite) {
        return Err(AppError::forbidden(
            "allowing a private network requires the members:write permission",
        ));
    }
    if !PRODUCT_PROVIDERS.contains(&req.provider.as_str()) {
        return Err(AppError::invalid(
            "/provider",
            "invalid_provider",
            "provider must be `shopware` or `prestashop`",
        ));
    }
    let mut url = validate_url(&req.store_url, req.allow_private_network, true)
        .map_err(|_| AppError::invalid("/storeUrl", "invalid_url", "invalid shop URL"))?;
    url.set_query(None);
    url.set_fragment(None);
    let store_url = url.as_str().trim_end_matches('/').to_string();
    let current = stored(app, access).await?;
    let access_key = match req.access_key.as_deref().map(str::trim) {
        Some(k) if valid_access_key(k) => k.to_string(),
        Some(_) => {
            return Err(AppError::invalid(
                "/accessKey",
                "invalid_access_key",
                "the Store API access key is 8 to 128 letters or digits",
            ));
        }
        None => current
            .as_ref()
            .filter(|c| c.provider == req.provider && c.store_url == store_url)
            .map(|c| c.access_key.clone())
            .ok_or_else(|| {
                AppError::invalid("/accessKey", "missing_access_key", "access key required")
            })?,
    };
    let s = Stored {
        provider: req.provider,
        store_url,
        access_key,
        allow_private_network: req.allow_private_network,
    };
    let value = json!({
        "provider": s.provider,
        "storeUrl": s.store_url,
        "accessKey": s.access_key,
        "allowPrivateNetwork": s.allow_private_network,
    });
    repo::set_commerce(&app.db, access.id(), Some(&value)).await?;
    // never the key itself
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "space.commerce_connected",
        None,
        json!({"provider": s.provider, "storeUrl": s.store_url,
               "allowPrivateNetwork": s.allow_private_network,
               "keyChanged": current.map(|c| c.access_key != s.access_key).unwrap_or(true)}),
    )
    .await?;
    Ok(dto(&s))
}

/// Disconnects the shop. Product references already in content are kept.
pub async fn delete(app: &App, actor: &Actor, access: &SpaceAccess) -> AppResult<()> {
    access.require(Scope::SettingsWrite)?;
    repo::set_commerce(&app.db, access.id(), None).await?;
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "space.commerce_disconnected",
        None,
        json!({}),
    )
    .await
}

/// Searches products of the connected shop (Shopware Store API).
pub async fn search_products(
    app: &App,
    access: &SpaceAccess,
    q: &str,
    limit: Option<u32>,
) -> AppResult<Vec<CommerceProductDto>> {
    access.require(Scope::ContentWrite)?;
    let shop = stored(app, access)
        .await?
        .ok_or_else(|| AppError::not_found("connected shop"))?;
    let q = q.trim();
    if q.chars().count() > 100 {
        return Err(AppError::bad("search text is limited to 100 characters"));
    }
    let limit = limit.unwrap_or(12).clamp(1, 24);
    if shop.provider == "prestashop" {
        let res = prestashop(&shop, "products", q, limit).await?;
        let mut rows: Vec<CommerceProductDto> = serde_json::from_value(res)
            .map_err(|_| AppError::Unavailable("shop: invalid product list".into()))?;
        rows.retain(|p| {
            p.provider == "prestashop"
                && valid_prestashop_id(&p.id)
                && p.name.chars().count() <= 200
        });
        rows.truncate(limit as usize);
        for row in &mut rows {
            row.image_url = row
                .image_url
                .take()
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"));
        }
        return Ok(rows);
    }
    let includes = json!({
        "product": ["id", "productNumber", "name", "translated", "cover", "calculatedPrice",
                    "availableStock", "available", "parentId"],
        "product_media": ["media"],
        "media": ["url", "thumbnails"],
        "media_thumbnail": ["url", "width"],
        "calculated_price": ["unitPrice"],
    });
    // variants come one by one: fetch more, then group them by parent product
    let fetch = (limit * 3).min(60);
    let (path, body) = if q.is_empty() {
        (
            "/store-api/product",
            json!({"limit": fetch, "includes": includes}),
        )
    } else {
        (
            "/store-api/search",
            json!({"search": q, "limit": fetch, "includes": includes}),
        )
    };
    let res = call(&shop, path, &body).await?;
    let mut list = products(&res);
    list.truncate(limit as usize);
    Ok(list)
}

/// Which of these products the Shopware sales channel still sells. `None`: no such shop.
pub async fn available_products(
    app: &App,
    access: &SpaceAccess,
    ids: &[&str],
) -> AppResult<Option<std::collections::HashSet<String>>> {
    let Some(shop) = stored(app, access)
        .await?
        .filter(|s| s.provider == "shopware" && !ids.is_empty())
    else {
        return Ok(None);
    };
    let mut found = std::collections::HashSet::new();
    for chunk in ids.chunks(50) {
        let body = json!({"ids": chunk, "limit": 50, "includes": {"product": ["id"]}});
        let res = call(&shop, "/store-api/product", &body).await?;
        let rows = res.get("elements").and_then(Value::as_array);
        found.extend(
            rows.into_iter()
                .flatten()
                .filter_map(|p| p.get("id")?.as_str().map(str::to_string)),
        );
    }
    Ok(Some(found))
}

/// Searches categories of the connected shop by name.
pub async fn search_categories(
    app: &App,
    access: &SpaceAccess,
    q: &str,
) -> AppResult<Vec<CommerceCategoryDto>> {
    access.require(Scope::ContentWrite)?;
    let shop = stored(app, access)
        .await?
        .ok_or_else(|| AppError::not_found("connected shop"))?;
    let q = q.trim();
    if q.chars().count() > 100 {
        return Err(AppError::bad("search text is limited to 100 characters"));
    }
    if shop.provider == "prestashop" {
        let res = prestashop(&shop, "categories", q, 25).await?;
        let mut rows: Vec<CommerceCategoryDto> = serde_json::from_value(res)
            .map_err(|_| AppError::Unavailable("shop: invalid category list".into()))?;
        rows.retain(|c| {
            c.provider == "prestashop"
                && valid_prestashop_id(&c.id)
                && c.name.chars().count() <= 200
        });
        rows.truncate(25);
        return Ok(rows);
    }
    let mut body = json!({
        "limit": 25,
        "includes": {"category": ["id", "name", "translated", "breadcrumb", "level"]},
        "sort": [{"field": "level", "order": "ASC"}],
    });
    if !q.is_empty() {
        body["filter"] = json!([{"type": "contains", "field": "name", "value": q}]);
    }
    let res = call(&shop, "/store-api/category", &body).await?;
    Ok(categories(&res))
}

fn image(p: &Value) -> Option<String> {
    let media = p.pointer("/cover/media")?;
    let thumbs = media
        .get("thumbnails")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let thumb = thumbs
        .iter()
        .filter(|t| t.get("width").and_then(Value::as_i64).unwrap_or(0) >= 200)
        .min_by_key(|t| t.get("width").and_then(Value::as_i64).unwrap_or(i64::MAX))
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str);
    thumb
        .or_else(|| media.get("url").and_then(Value::as_str))
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .map(str::to_string)
}

/// Products of a Store API listing, one entry per parent product, ignoring anything
/// that is not a valid reference.
pub fn products(res: &Value) -> Vec<CommerceProductDto> {
    let mut out: Vec<(String, CommerceProductDto)> = Vec::new();
    for p in res
        .get("elements")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let Some(id) = p
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| valid_product_id(id))
        else {
            continue;
        };
        let group = p
            .get("parentId")
            .and_then(Value::as_str)
            .filter(|id| valid_product_id(id))
            .unwrap_or(id)
            .to_string();
        if let Some((_, existing)) = out.iter_mut().find(|(g, _)| *g == group) {
            existing.variants += 1;
            continue;
        }
        let name = p
            .pointer("/translated/name")
            .and_then(Value::as_str)
            .or_else(|| p.get("name").and_then(Value::as_str))
            .unwrap_or(id);
        let is_variant = group != id;
        out.push((
            group,
            CommerceProductDto {
                provider: "shopware".into(),
                id: id.to_string(),
                name: name.chars().take(200).collect(),
                product_number: p
                    .get("productNumber")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                image_url: image(p),
                price: p
                    .pointer("/calculatedPrice/unitPrice")
                    .and_then(Value::as_f64),
                available: p.get("available").and_then(Value::as_bool).unwrap_or(true),
                stock: p.get("availableStock").and_then(Value::as_i64),
                variants: u32::from(is_variant),
            },
        ));
    }
    out.into_iter().map(|(_, p)| p).collect()
}

/// Categories of a Store API listing, with their breadcrumb (root excluded).
pub fn categories(res: &Value) -> Vec<CommerceCategoryDto> {
    res.get("elements")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|c| {
            let id = c.get("id")?.as_str().filter(|id| valid_product_id(id))?;
            let name = c
                .pointer("/translated/name")
                .and_then(Value::as_str)
                .or_else(|| c.get("name").and_then(Value::as_str))
                .unwrap_or(id);
            let crumbs: Vec<&str> = c
                .pointer("/translated/breadcrumb")
                .or_else(|| c.get("breadcrumb"))
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let path = crumbs
                .iter()
                .skip(1)
                .copied()
                .collect::<Vec<_>>()
                .join(" › ");
            Some(CommerceCategoryDto {
                provider: "shopware".into(),
                id: id.to_string(),
                name: name.chars().take(200).collect(),
                path: if path.is_empty() {
                    name.chars().take(200).collect()
                } else {
                    path
                },
            })
        })
        .collect()
}

async fn prestashop(shop: &Stored, kind: &str, query: &str, limit: u32) -> AppResult<Value> {
    call(
        shop,
        "index.php?fc=module&module=epiccms&controller=catalog",
        &json!({"kind":kind,"query":query,"limit":limit}),
    )
    .await
}

async fn call(shop: &Stored, path: &str, body: &Value) -> AppResult<Value> {
    let unavailable = |msg: &str| AppError::Unavailable(format!("shop: {msg}"));
    let url = validate_url(
        &format!("{}/", shop.store_url),
        shop.allow_private_network,
        true,
    )?
    .join(path.trim_start_matches('/'))
    .map_err(|_| unavailable("invalid URL"))?;
    let host = url
        .host_str()
        .ok_or_else(|| unavailable("missing host"))?
        .to_string();
    let port = url.port_or_known_default().unwrap_or(443);
    // Pin only the checked addresses; allow fallback between IPv6 and IPv4.
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
        .await
        .map_err(|_| unavailable("host did not resolve"))?
        .collect();
    if addrs.is_empty() {
        return Err(unavailable("host did not resolve"));
    }
    if !shop.allow_private_network && addrs.iter().any(|a| is_forbidden_ip(a.ip())) {
        return Err(AppError::forbidden(
            "the shop resolves to a private or reserved address",
        ));
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .connect_timeout(Duration::from_secs(5))
        .resolve_to_addrs(&host, &addrs)
        .user_agent(concat!("EpicCMS/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| unavailable("client"))?;
    let mut res = client
        .post(url)
        .header(
            if shop.provider == "prestashop" {
                "x-epic-catalog-key"
            } else {
                "sw-access-key"
            },
            &shop.access_key,
        )
        .header("accept", "application/json")
        .json(body)
        .send()
        .await
        .map_err(|_| unavailable("unreachable"))?;
    if !res.status().is_success() {
        return Err(unavailable(&format!("HTTP {}", res.status().as_u16())));
    }
    let mut buf = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| unavailable("read"))? {
        if buf.len() + chunk.len() > MAX_RESPONSE {
            return Err(unavailable("response too large"));
        }
        buf.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&buf).map_err(|_| unavailable("invalid JSON"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_keeps_valid_products_only() {
        let res = json!({"elements": [
            {"id": "0123456789abcdef0123456789abcdef", "productNumber": "SW1",
             "translated": {"name": "Bol en grès"}, "cover": {"media": {"url": "https://shop.test/bol.jpg"}}},
            {"id": "../etc", "translated": {"name": "x"}},
            {"id": "fedcba9876543210fedcba9876543210", "name": "Tasse",
             "cover": {"media": {"url": "javascript:alert(1)"}}}
        ]});
        let p = products(&res);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].variants, 0);
        assert_eq!(p[0].name, "Bol en grès");
        assert_eq!(p[0].image_url.as_deref(), Some("https://shop.test/bol.jpg"));
        assert_eq!(p[1].name, "Tasse");
        assert_eq!(p[1].image_url, None);
    }

    #[test]
    fn variants_are_grouped_and_categories_keep_their_path() {
        let parent = "0123456789abcdef0123456789abcdef";
        let res = json!({"elements": [
            {"id": "11111111111111111111111111111111", "parentId": parent, "translated": {"name": "Pull"},
             "calculatedPrice": {"unitPrice": 49.9}, "availableStock": 3, "available": true,
             "cover": {"media": {"url": "https://shop.test/a.jpg", "thumbnails": [
                {"url": "https://shop.test/a-800.jpg", "width": 800}, {"url": "https://shop.test/a-280.jpg", "width": 280},
                {"url": "https://shop.test/a-100.jpg", "width": 100}]}}},
            {"id": "22222222222222222222222222222222", "parentId": parent, "translated": {"name": "Pull"}},
            {"id": "33333333333333333333333333333333", "translated": {"name": "Bonnet"}, "available": false}
        ]});
        let p = products(&res);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].id, "11111111111111111111111111111111");
        assert_eq!(p[0].variants, 2);
        assert_eq!(p[0].price, Some(49.9));
        assert_eq!(p[0].stock, Some(3));
        assert_eq!(
            p[0].image_url.as_deref(),
            Some("https://shop.test/a-280.jpg")
        );
        assert!(!p[1].available);
        let c = categories(&json!({"elements": [
            {"id": "a515ae260223466f8e37471d279e6406", "translated": {"name": "Clothing", "breadcrumb": ["Catalogue #1", "Clothing"]}},
            {"id": "bad", "translated": {"name": "x"}}
        ]}));
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].path, "Clothing");
    }

    #[test]
    fn access_keys_are_plain() {
        assert!(valid_access_key("SWSCYUH3BKFQZJN1OGXGT0LYTW"));
        assert!(!valid_access_key("short"));
        assert!(!valid_access_key("SWSC key with spaces"));
    }
}
