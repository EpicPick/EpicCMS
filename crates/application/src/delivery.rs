//! Content Delivery API: published content only, deterministic locale fallback,
//! bounded relation resolution with cycle protection, ETag and optional Redis cache.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::{App, SpaceAccess, security};
use epiccms_domain::Document;
use epiccms_domain::auth::Scope;
use epiccms_domain::document::scan_references;
use epiccms_domain::hash::sha256_hex;
use epiccms_domain::text::{normalize_locale, normalize_path};
use epiccms_persistence::cursor::{Cursor, page_size};
use epiccms_persistence::delivery::{self as repo, ResolvedRow};
use epiccms_persistence::{assets as asset_repo, contents as content_repo, spaces};
use epiccms_shared_contracts::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// Only the requested locale.
    None,
    /// Requested locale, then the configured fallback chain, then the default locale.
    Chain,
}

impl std::str::FromStr for Fallback {
    type Err = AppError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "none" => Ok(Fallback::None),
            "chain" | "default" => Ok(Fallback::Chain),
            _ => Err(AppError::bad("fallback must be `none` or `chain`")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub locale: Option<String>,
    pub fallback: Fallback,
    /// 0 = ids only, 1 = referenced contents with fields, 2 = and their references.
    pub resolve_depth: u8,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            locale: None,
            fallback: Fallback::Chain,
            resolve_depth: 1,
        }
    }
}

pub enum Lookup {
    Path(String),
    Id(Uuid),
}

/// Serialized response with its strong ETag.
#[derive(Debug, Clone)]
pub struct Cached {
    pub body: Vec<u8>,
    pub etag: String,
    pub cache_hit: bool,
}

const MAX_RESOLVED: usize = 50;

async fn delivery_access(app: &App, actor: &Actor, space_ref: &str) -> AppResult<SpaceAccess> {
    let space = app.cached_space(space_ref).await?;
    let access = app.access_to(actor, space).await?;
    access.require(Scope::ContentRead)?;
    Ok(access)
}

/// Locale candidates in resolution order (deterministic).
pub fn candidates(
    access: &SpaceAccess,
    requested: Option<&str>,
    fallback: Fallback,
) -> AppResult<Vec<String>> {
    let s = &access.space;
    let first = match requested {
        Some(l) => normalize_locale(l)
            .filter(|n| s.locales.contains(n))
            .ok_or_else(|| AppError::NotFound(format!("locale `{l}` is not available")))?,
        None => s.default_locale.clone(),
    };
    let mut out = vec![first.clone()];
    if fallback == Fallback::Chain {
        let map: BTreeMap<String, String> =
            serde_json::from_value(s.locale_fallbacks.clone()).unwrap_or_default();
        let mut cur = first;
        while let Some(next) = map.get(&cur) {
            if out.contains(next) {
                break;
            }
            out.push(next.clone());
            cur = next.clone();
        }
        if !out.contains(&s.default_locale) {
            out.push(s.default_locale.clone());
        }
    }
    Ok(out)
}

async fn cache_key(app: &App, space_id: Uuid, parts: &str) -> Option<String> {
    if !app.cache.enabled() {
        return None;
    }
    let generation = match app.cache.generation(space_id).await {
        Some(g) => g,
        None => {
            let g = spaces::generation(&app.db, space_id).await.ok()?;
            app.cache.set_generation(space_id, g).await;
            g
        }
    };
    Some(format!("epiccms:d:v2:{space_id}:{generation}:{parts}"))
}

async fn cached_or<F, Fut>(app: &App, space_id: Uuid, parts: String, build: F) -> AppResult<Cached>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = AppResult<Vec<u8>>>,
{
    let key = cache_key(app, space_id, &parts).await;
    if let Some(k) = &key
        && let Some(hit) = app.cache.get(k).await
    {
        metrics::counter!("epiccms_delivery_cache_total", "result" => "hit").increment(1);
        return Ok(Cached {
            etag: format!("\"{}\"", &sha256_hex(&hit)[..32]),
            body: hit,
            cache_hit: true,
        });
    }
    metrics::counter!("epiccms_delivery_cache_total", "result" => "miss").increment(1);
    let body = build().await?;
    if let Some(k) = &key {
        app.cache
            .set(k, &body, app.config.delivery_cache_ttl_secs)
            .await;
    }
    Ok(Cached {
        etag: format!("\"{}\"", &sha256_hex(&body)[..32]),
        body,
        cache_hit: false,
    })
}

pub fn public_asset_url(app: &App, space_slug: &str, id: Uuid, filename: &str) -> String {
    app.url(&format!(
        "/delivery/v1/{space_slug}/assets/{id}/{}",
        url_segment(filename)
    ))
}

pub fn signed_asset_url(app: &App, space_slug: &str, id: Uuid, filename: &str) -> String {
    let exp = time::OffsetDateTime::now_utc().unix_timestamp() + 3600;
    let sig = security::asset_signature(&app.config.secret_key, id, exp);
    format!(
        "{}?exp={exp}&sig={sig}",
        public_asset_url(app, space_slug, id, filename)
    )
}

fn url_segment(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// Public representation of a published row.
pub async fn build_content(
    app: &App,
    access: &SpaceAccess,
    row: ResolvedRow,
    candidates: &[String],
    depth: u8,
) -> AppResult<DeliveryContent> {
    build(
        app,
        access,
        row,
        candidates,
        depth,
        crate::saved::Sources::Public,
    )
    .await
}

pub async fn build_preview(
    app: &App,
    access: &SpaceAccess,
    row: ResolvedRow,
    candidates: &[String],
    campaign: Option<Uuid>,
) -> AppResult<DeliveryContent> {
    use crate::saved::Sources;
    build(
        app,
        access,
        row,
        candidates,
        1,
        campaign.map_or(Sources::Draft, Sources::Campaign),
    )
    .await
}

async fn build(
    app: &App,
    access: &SpaceAccess,
    row: ResolvedRow,
    candidates: &[String],
    depth: u8,
    blocks: crate::saved::Sources<'_>,
) -> AppResult<DeliveryContent> {
    use crate::saved::Sources;
    let signed_assets = !matches!(blocks, Sources::Public);
    let space_id = access.id();
    // Sources always follow the fallback chain: a page never loses a section because
    // its shared block has no translation of its own.
    let source_locales = self::candidates(access, Some(&row.locale), Fallback::Chain)
        .unwrap_or_else(|_| vec![row.locale.clone()]);
    let mut docs = [Document::from_value(row.content.clone()).map_err(AppError::Internal)?];
    let campaign = if let Sources::Campaign(c) = blocks {
        Some(c)
    } else {
        None
    };
    crate::saved::resolve(app, space_id, &mut docs, &source_locales, blocks).await?;
    // the editor keeps both variants; visitors receive what the test says
    if !signed_assets {
        crate::experiments::apply(app, space_id, &mut docs).await?;
    }
    let [doc] = docs;
    let mut references = References::default();
    let mut visited: HashSet<Uuid> = HashSet::from([row.item_id]);
    let mut asset_ids: HashSet<Uuid> = HashSet::new();
    let mut frontier: Vec<Document> = vec![doc.clone()];
    let mut level = 0u8;
    loop {
        let mut content_ids: Vec<Uuid> = Vec::new();
        for d in &frontier {
            let (assets, contents) = scan_references(d);
            asset_ids.extend(assets);
            for id in contents {
                if visited.insert(id) && visited.len() <= MAX_RESOLVED + 1 {
                    content_ids.push(id);
                }
            }
        }
        if content_ids.is_empty() {
            break;
        }
        let rows = match campaign {
            Some(c) => {
                repo::site_rows(&app.db, space_id, c, Some(&content_ids), None, None).await?
            }
            None => repo::published_many(&app.db, space_id, &content_ids, candidates).await?,
        };
        let mut next = Vec::new();
        for id in content_ids {
            // best locale according to candidate order
            let best = candidates
                .iter()
                .find_map(|l| rows.iter().find(|r| r.item_id == id && &r.locale == l));
            if let Some(r) = best {
                let fields = if level < depth {
                    let mut docs =
                        [Document::from_value(r.content.clone()).map_err(AppError::Internal)?];
                    crate::saved::resolve(app, space_id, &mut docs, &source_locales, blocks)
                        .await?;
                    if !signed_assets {
                        crate::experiments::apply(app, space_id, &mut docs).await?;
                    }
                    let [d] = docs;
                    let f = d.fields.clone();
                    next.push(d);
                    Some(f)
                } else {
                    None
                };
                references.contents.insert(
                    id,
                    ReferencedContent {
                        id,
                        content_type: r.content_type.clone(),
                        name: r.name.clone(),
                        locale: r.locale.clone(),
                        path: r.path.clone(),
                        revision: r.revision_number,
                        content: fields,
                    },
                );
            }
            // unpublished targets are silently omitted: drafts never leak
        }
        level += 1;
        if level > depth || next.is_empty() {
            break;
        }
        frontier = next;
    }
    if !asset_ids.is_empty() {
        let ids: Vec<Uuid> = asset_ids.into_iter().collect();
        for a in asset_repo::find_many(&app.db, space_id, &ids).await? {
            if a.status != "ready" {
                continue;
            }
            let alt_map: BTreeMap<String, String> =
                serde_json::from_value(a.alt.clone()).unwrap_or_default();
            let alt = candidates.iter().find_map(|l| alt_map.get(l).cloned());
            let url = if signed_assets {
                signed_asset_url(app, &access.space.slug, a.id, &a.filename)
            } else {
                public_asset_url(app, &access.space.slug, a.id, &a.filename)
            };
            let focus = crate::assets::focus_of(&a);
            references.assets.insert(
                a.id,
                DeliveryAsset {
                    variants: crate::assets::variants::links(&a, &url),
                    id: a.id,
                    url,
                    filename: a.filename,
                    mime: a.mime.unwrap_or_default(),
                    size: a.size_bytes.unwrap_or(0),
                    width: a.width,
                    height: a.height,
                    alt,
                    focus,
                    attribution: a.attribution,
                },
            );
        }
    }
    let alternates = if let Some(c) = campaign {
        repo::site_rows(&app.db, space_id, c, Some(&[row.item_id]), None, None)
            .await?
            .into_iter()
            .filter(|l| l.locale != row.locale)
            .map(|l| Alternate {
                locale: l.locale,
                path: l.path,
            })
            .collect()
    } else {
        content_repo::list_locales(&app.db, space_id, row.item_id)
            .await?
            .into_iter()
            .filter(|l| l.published_revision_id.is_some() && !l.archived && l.locale != row.locale)
            .map(|l| Alternate {
                locale: l.locale,
                path: l.path,
            })
            .collect()
    };
    Ok(DeliveryContent {
        id: row.item_id,
        content_type: row.content_type,
        name: row.name,
        locale: row.locale,
        path: row.path,
        revision: row.revision_number,
        published_at: row.published_at,
        content: doc.fields,
        seo: doc.seo,
        alternates,
        references,
    })
}

pub async fn content(
    app: &App,
    actor: &Actor,
    space_ref: &str,
    lookup: Lookup,
    opts: Options,
) -> AppResult<Cached> {
    let access = delivery_access(app, actor, space_ref).await?;
    let cands = candidates(&access, opts.locale.as_deref(), opts.fallback)?;
    let depth = opts.resolve_depth.min(2);
    let (kind, key) = match &lookup {
        Lookup::Path(p) => (
            "path",
            normalize_path(p).ok_or_else(|| AppError::bad("invalid path"))?,
        ),
        Lookup::Id(id) => ("id", id.to_string()),
    };
    let parts = format!("{kind}:{key}:{}:{depth}", cands.join(","));
    let space_id = access.id();
    cached_or(app, space_id, parts, || async {
        let mut found = None;
        for l in &cands {
            let row = match &lookup {
                Lookup::Path(_) => repo::published_by_path(&app.db, space_id, l, &key).await?,
                Lookup::Id(id) => repo::published_by_id(&app.db, space_id, *id, l).await?,
            };
            if row.is_some() {
                found = row;
                break;
            }
        }
        let row = found.ok_or_else(|| AppError::not_found("content"))?;
        let dto = build_content(app, &access, row, &cands, depth).await?;
        serde_json::to_vec(&serde_json::json!({ "data": dto }))
            .map_err(|e| AppError::Internal(e.to_string()))
    })
    .await
}

#[derive(Debug, Default, Clone)]
pub struct ListQuery {
    pub content_type: Option<String>,
    pub locale: Option<String>,
    pub path_prefix: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub resolve_depth: u8,
}

pub async fn list(app: &App, actor: &Actor, space_ref: &str, q: ListQuery) -> AppResult<Cached> {
    let access = delivery_access(app, actor, space_ref).await?;
    let cands = candidates(&access, q.locale.as_deref(), Fallback::None)?;
    let locale = cands[0].clone();
    let limit = page_size(q.limit, 20, 100);
    let prefix = match &q.path_prefix {
        Some(p) => Some(normalize_path(p).ok_or_else(|| AppError::bad("invalid path prefix"))?),
        None => None,
    };
    let parts = format!(
        "list:{}:{}:{}:{}:{}:{}",
        q.content_type.as_deref().unwrap_or("*"),
        locale,
        prefix.as_deref().unwrap_or(""),
        q.cursor.as_deref().unwrap_or(""),
        limit,
        q.resolve_depth.min(1)
    );
    let space_id = access.id();
    cached_or(app, space_id, parts, || async {
        let cursor = q
            .cursor
            .as_deref()
            .map(|c| Cursor::decode(c).ok_or_else(|| AppError::bad("invalid cursor")))
            .transpose()?;
        let mut rows = repo::published_list(
            &app.db,
            space_id,
            &locale,
            q.content_type.as_deref(),
            prefix.as_deref(),
            cursor,
            limit + 1,
        )
        .await?;
        let next = if rows.len() as i64 > limit {
            rows.truncate(limit as usize);
            rows.last().and_then(|r| {
                r.published_at
                    .map(|ts| Cursor { ts, id: r.item_id }.encode())
            })
        } else {
            None
        };
        let mut data = Vec::with_capacity(rows.len());
        for r in rows {
            data.push(build_content(app, &access, r, &cands, q.resolve_depth.min(1)).await?);
        }
        serde_json::to_vec(&Page {
            data,
            next_cursor: next,
        })
        .map_err(|e| AppError::Internal(e.to_string()))
    })
    .await
}

pub async fn sitemap(app: &App, actor: &Actor, space_ref: &str) -> AppResult<Cached> {
    let access = delivery_access(app, actor, space_ref).await?;
    let space_id = access.id();
    cached_or(app, space_id, "sitemap".into(), || async {
        let rows = repo::sitemap(&app.db, space_id).await?;
        serde_json::to_vec(&map_entries(rows)).map_err(|e| AppError::Internal(e.to_string()))
    })
    .await
}

pub(crate) fn map_entries(rows: Vec<repo::SitemapRow>) -> serde_json::Value {
    let mut by_item: HashMap<Uuid, Vec<Alternate>> = HashMap::new();
    for r in &rows {
        by_item.entry(r.item_id).or_default().push(Alternate {
            locale: r.locale.clone(),
            path: r.path.clone(),
        });
    }
    let data: Vec<SitemapEntry> = rows
        .iter()
        .filter(|r| !r.robots.as_deref().unwrap_or("").contains("noindex"))
        .map(|r| SitemapEntry {
            id: r.item_id,
            locale: r.locale.clone(),
            path: r.path.clone(),
            updated_at: r.published_at,
            alternates: by_item
                .get(&r.item_id)
                .map(|v| v.iter().filter(|a| a.locale != r.locale).cloned().collect())
                .unwrap_or_default(),
        })
        .collect();
    serde_json::json!({ "data": data })
}

pub async fn redirects(app: &App, actor: &Actor, space_ref: &str) -> AppResult<Cached> {
    let access = delivery_access(app, actor, space_ref).await?;
    let space_id = access.id();
    cached_or(app, space_id, "redirects".into(), || async {
        let data: Vec<RedirectDto> = spaces::list_redirects(&app.db, space_id)
            .await?
            .into_iter()
            .map(|r| RedirectDto {
                id: r.id,
                from: r.from_path,
                to: r.to_path,
                status: r.status_code,
            })
            .collect();
        serde_json::to_vec(&serde_json::json!({ "data": data }))
            .map_err(|e| AppError::Internal(e.to_string()))
    })
    .await
}

/// Public asset bytes: only when referenced by published content, or with a valid signature.
pub struct AssetBytes {
    pub bytes: bytes::Bytes,
    pub mime: String,
    pub filename: String,
    pub etag: String,
    pub public: bool,
}

pub async fn asset(
    app: &App,
    space_ref: &str,
    id: Uuid,
    signature: Option<(i64, String)>,
    format: Option<&str>,
) -> AppResult<AssetBytes> {
    let space = app.cached_space(space_ref).await?;
    epiccms_persistence::select_space(space.id);
    let a = asset_repo::find(&app.db, space.id, id)
        .await?
        .filter(|a| a.status == "ready")
        .ok_or_else(|| AppError::not_found("asset"))?;
    let signed = signature.as_ref().is_some_and(|(exp, sig)| {
        security::verify_asset_signature(&app.config.secret_key, id, *exp, sig)
    });
    let public = asset_repo::is_publicly_referenced(&app.db, space.id, id).await?;
    if !signed && !public {
        return Err(AppError::not_found("asset"));
    }
    let a = crate::assets::variants::select(a, format)?;
    let bytes = app.storage.get(&a.object_key).await?;
    Ok(AssetBytes {
        bytes,
        mime: a.mime.unwrap_or_else(|| "application/octet-stream".into()),
        filename: a.filename,
        etag: format!(
            "\"{}\"",
            a.sha256
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(32)
                .collect::<String>()
        ),
        public: public && !signed,
    })
}
