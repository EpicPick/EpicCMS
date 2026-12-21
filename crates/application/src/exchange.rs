//! Versioned export (ZIP: manifest, schemas, folders, contents, redirects, optional media,
//! checksums) and idempotent import with dry-run and ID mapping. Secrets, tokens and
//! users are never exported.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::{App, SpaceAccess, audit, contents, folders, schemas};
use epiccms_domain::Document;
use epiccms_domain::auth::Scope;
use epiccms_domain::document::validate_document;
use epiccms_domain::hash::sha256_hex;
use epiccms_domain::schema::ComponentSchema;
use epiccms_persistence::{
    assets as asset_repo, components, contents as content_repo, folders as folder_repo, spaces,
};
use epiccms_shared_contracts::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor as IoCursor, Read, Write};
use uuid::Uuid;

pub const FORMAT: &str = "epiccms-export";
pub const FORMAT_VERSION: u32 = 1;
const MAX_IMPORT_BYTES: usize = 200 * 1024 * 1024;
pub mod storyblok;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    #[serde(with = "time::serde::rfc3339")]
    pub exported_at: time::OffsetDateTime,
    pub space: Value,
    pub counts: BTreeMap<String, usize>,
    pub checksums: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedComponent {
    pub key: String,
    pub kind: String,
    pub versions: Vec<ComponentSchema>,
    /// Library folder, icon and tags (absent in exports made before 0006).
    #[serde(default, flatten)]
    pub organization: Organization,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExportedLocale {
    pub locale: String,
    pub path: String,
    pub draft: Document,
    pub published_revision: Option<i32>,
    pub published: Option<Document>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExportedContent {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub content_type: String,
    pub name: String,
    pub folder: Option<String>,
    pub external_id: Option<String>,
    pub locales: Vec<ExportedLocale>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExportedAsset {
    pub id: Uuid,
    pub filename: String,
    pub mime: Option<String>,
    pub sha256: Option<String>,
    pub alt: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Value>,
    pub attribution: Option<String>,
    pub included: bool,
}

/// Full export as structured JSON (also used by the MCP `export_space` tool).
pub async fn export_json(app: &App, actor: &Actor, access: &SpaceAccess) -> AppResult<Value> {
    access.require(Scope::ExportRead)?;
    let (comps, flds, conts, assets, redirects) = collect(app, access, false, true).await?;
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "space.exported",
        Some(("space", access.id())),
        json!({"format": "json"}),
    )
    .await?;
    Ok(json!({
        "format": FORMAT, "version": FORMAT_VERSION, "space": space_meta(access),
        "components": comps, "folders": flds, "contents": conts, "assets": assets, "redirects": redirects,
    }))
}

fn space_meta(access: &SpaceAccess) -> Value {
    json!({
        "slug": access.space.slug, "name": access.space.name, "locales": access.space.locales,
        "defaultLocale": access.space.default_locale, "localeFallbacks": access.space.locale_fallbacks,
    })
}

type Collected = (
    Vec<ExportedComponent>,
    Vec<FolderDto>,
    Vec<ExportedContent>,
    Vec<ExportedAsset>,
    Vec<RedirectDto>,
);

async fn collect(
    app: &App,
    access: &SpaceAccess,
    include_assets: bool,
    include_contents: bool,
) -> AppResult<Collected> {
    let sid = access.id();
    let mut comps = Vec::new();
    for d in components::list_definitions(&app.db, sid).await? {
        let mut versions: Vec<ComponentSchema> = components::list_versions(&app.db, sid, d.id)
            .await?
            .into_iter()
            .filter_map(|v| serde_json::from_value(v.schema).ok())
            .collect();
        versions.sort_by_key(|v| v.version);
        comps.push(ExportedComponent {
            key: d.key,
            kind: d.kind,
            versions,
            organization: Organization {
                category: d.category,
                icon: d.icon,
                tags: d.tags,
            },
        });
    }
    if !include_contents {
        return Ok((comps, vec![], vec![], vec![], vec![]));
    }
    let folder_rows = folder_repo::list(&app.db, sid).await?;
    let folder_path: HashMap<Uuid, String> =
        folder_rows.iter().map(|f| (f.id, f.path.clone())).collect();
    let flds = folders::list(app, access).await?;
    let mut conts = Vec::new();
    let mut cursor = None;
    loop {
        let page = content_repo::search(
            &app.db,
            sid,
            &content_repo::SearchFilter {
                locale: access.space.default_locale.clone(),
                cursor,
                limit: 500,
                ..Default::default()
            },
        )
        .await?;
        // contents may exist only in non-default locales: gather ids from every locale
        let done = page.len() < 500;
        cursor = page.last().map(|r| epiccms_persistence::cursor::Cursor {
            ts: r.updated_at,
            id: r.id,
        });
        for r in page {
            conts.push(r.id);
        }
        if done {
            break;
        }
    }
    let extra: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT item_id FROM content_locales WHERE space_id = $1 AND NOT archived",
    )
    .bind(sid)
    .fetch_all(&app.db)
    .await?;
    for id in extra {
        if !conts.contains(&id) {
            conts.push(id);
        }
    }
    let mut exported = Vec::new();
    for id in conts {
        let Some(item) = content_repo::find_item(&app.db, sid, id).await? else {
            continue;
        };
        let mut locales = Vec::new();
        for l in content_repo::list_locales(&app.db, sid, id).await? {
            let draft = content_repo::find_revision(&app.db, sid, l.draft_revision_id)
                .await?
                .ok_or_else(|| AppError::not_found("revision"))?;
            let published = match l.published_revision_id {
                Some(p) => content_repo::find_revision(&app.db, sid, p)
                    .await?
                    .and_then(|r| Document::from_value(r.content).ok()),
                None => None,
            };
            locales.push(ExportedLocale {
                locale: l.locale,
                path: l.path,
                draft: Document::from_value(draft.content).map_err(AppError::Internal)?,
                published_revision: l.published_version,
                published,
            });
        }
        exported.push(ExportedContent {
            id,
            content_type: item.content_type,
            name: item.name,
            folder: item.folder_id.and_then(|f| folder_path.get(&f).cloned()),
            external_id: item.external_id,
            locales,
        });
    }
    let mut assets = Vec::new();
    let mut acursor = None;
    loop {
        let rows = asset_repo::list(
            &app.db,
            sid,
            &asset_repo::AssetFilter {
                cursor: acursor,
                limit: 500,
                ..Default::default()
            },
        )
        .await?;
        let done = rows.len() < 500;
        acursor = rows.last().map(|r| epiccms_persistence::cursor::Cursor {
            ts: r.created_at,
            id: r.id,
        });
        for a in rows {
            assets.push(ExportedAsset {
                id: a.id,
                filename: a.filename,
                mime: a.mime,
                sha256: a.sha256,
                alt: a.alt,
                focus: a.focus,
                attribution: a.attribution,
                included: include_assets,
            });
        }
        if done {
            break;
        }
    }
    let redirects = crate::spaces::redirects(app, access).await?;
    Ok((comps, flds, exported, assets, redirects))
}

/// ZIP export with checksums.
pub async fn export_zip(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    include_assets: bool,
) -> AppResult<Vec<u8>> {
    export_zip_with(app, actor, access, include_assets, true).await
}

/// Export archive; without contents it holds the structure only (components).
pub async fn export_zip_with(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    include_assets: bool,
    include_contents: bool,
) -> AppResult<Vec<u8>> {
    access.require(Scope::ExportRead)?;
    let (comps, flds, conts, assets, redirects) =
        collect(app, access, include_assets, include_contents).await?;
    let mut files: Vec<(String, Vec<u8>)> = vec![
        (
            "components.json".into(),
            serde_json::to_vec_pretty(&comps).unwrap_or_default(),
        ),
        (
            "folders.json".into(),
            serde_json::to_vec_pretty(&flds).unwrap_or_default(),
        ),
        (
            "contents.json".into(),
            serde_json::to_vec_pretty(&conts).unwrap_or_default(),
        ),
        (
            "assets.json".into(),
            serde_json::to_vec_pretty(&assets).unwrap_or_default(),
        ),
        (
            "redirects.json".into(),
            serde_json::to_vec_pretty(&redirects).unwrap_or_default(),
        ),
    ];
    if include_assets {
        for a in &assets {
            if let Some(row) = asset_repo::find(&app.db, access.id(), a.id).await? {
                let bytes = app.storage.get(&row.object_key).await?;
                files.push((format!("assets/{}", a.id), bytes.to_vec()));
            }
        }
    }
    let manifest = Manifest {
        format: FORMAT.into(),
        version: FORMAT_VERSION,
        exported_at: time::OffsetDateTime::now_utc(),
        space: space_meta(access),
        counts: BTreeMap::from([
            ("components".into(), comps.len()),
            ("folders".into(), flds.len()),
            ("contents".into(), conts.len()),
            ("assets".into(), assets.len()),
            ("redirects".into(), redirects.len()),
        ]),
        checksums: files
            .iter()
            .map(|(n, b)| (n.clone(), sha256_hex(b)))
            .collect(),
    };
    let mut buf = IoCursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        zip.write_all(&serde_json::to_vec_pretty(&manifest).unwrap_or_default())
            .map_err(|e| AppError::Internal(e.to_string()))?;
        for (name, bytes) in &files {
            zip.start_file(name.as_str(), opts)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            zip.write_all(bytes)
                .map_err(|e| AppError::Internal(e.to_string()))?;
        }
        zip.finish()
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "space.exported",
        Some(("space", access.id())),
        json!({"format": "zip", "assets": include_assets}),
    )
    .await?;
    Ok(buf.into_inner())
}

fn unpack(data: &[u8]) -> AppResult<HashMap<String, Vec<u8>>> {
    if data.len() > MAX_IMPORT_BYTES {
        return Err(AppError::PayloadTooLarge(
            "import archive is too large".into(),
        ));
    }
    let mut archive = zip::ZipArchive::new(IoCursor::new(data))
        .map_err(|_| AppError::bad("not a valid ZIP archive"))?;
    let mut files = HashMap::new();
    if archive.len() > 10_000 {
        return Err(AppError::bad("too many entries in archive"));
    }
    let mut total = 0usize;
    for i in 0..archive.len() {
        let mut f = archive
            .by_index(i)
            .map_err(|_| AppError::bad("corrupted archive"))?;
        let name = f
            .name()
            .map_err(|_| AppError::bad("invalid file name in archive"))?
            .to_string();
        if name.contains("..") || name.starts_with('/') || name.contains('\\') {
            return Err(AppError::bad("archive contains unsafe paths"));
        }
        let mut buf = Vec::new();
        (&mut f)
            .take((MAX_IMPORT_BYTES - total) as u64 + 1)
            .read_to_end(&mut buf)
            .map_err(|_| AppError::bad("corrupted archive"))?;
        total += buf.len();
        if total > MAX_IMPORT_BYTES {
            return Err(AppError::PayloadTooLarge(
                "uncompressed archive is too large".into(),
            ));
        }
        if files.insert(name, buf).is_some() {
            return Err(AppError::bad("duplicate archive entry"));
        }
    }
    Ok(files)
}

fn read_zip(data: &[u8]) -> AppResult<(Manifest, HashMap<String, Vec<u8>>)> {
    let files = unpack(data)?;
    let manifest: Manifest = serde_json::from_slice(
        files
            .get("manifest.json")
            .ok_or_else(|| AppError::bad("manifest.json missing"))?,
    )
    .map_err(|e| AppError::bad(format!("invalid manifest: {e}")))?;
    if manifest.format != FORMAT || manifest.version != FORMAT_VERSION {
        return Err(AppError::bad(format!(
            "unsupported export format {} v{}",
            manifest.format, manifest.version
        )));
    }
    for (name, sum) in &manifest.checksums {
        let file = files
            .get(name)
            .ok_or_else(|| AppError::bad(format!("{name} listed in manifest but missing")))?;
        if &sha256_hex(file) != sum {
            return Err(AppError::bad(format!("checksum mismatch for {name}")));
        }
    }
    Ok((manifest, files))
}

pub(crate) fn rewrite_ids(v: &mut Value, map: &BTreeMap<Uuid, Uuid>) {
    match v {
        Value::Object(o) => {
            for key in ["contentId", "assetId"] {
                if let Some(Value::String(s)) = o.get_mut(key)
                    && let Ok(id) = Uuid::parse_str(s)
                    && let Some(new) = map.get(&id)
                {
                    *s = new.to_string();
                }
            }
            o.values_mut().for_each(|x| rewrite_ids(x, map));
        }
        Value::Array(a) => a.iter_mut().for_each(|x| rewrite_ids(x, map)),
        _ => {}
    }
}

/// Imports an archive. Idempotent: contents are matched by `external_id`
/// (`epiccms:<source id>` unless the source had one), components by key.
pub async fn import_zip(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    data: &[u8],
    dry_run: bool,
) -> AppResult<ImportReport> {
    import_archive(app, actor, access, data, dry_run, false).await
}

/// A fresh space needs the original schema version numbers and a complete
/// content id map before any document (including forward links) is validated.
pub(crate) async fn import_archive(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    data: &[u8],
    dry_run: bool,
    fresh: bool,
) -> AppResult<ImportReport> {
    access.require(Scope::ImportWrite)?;
    access.require(Scope::SchemasWrite)?;
    access.require(Scope::ContentWrite)?;
    let (_manifest, files) = read_zip(data)?;
    let parse = |n: &str| -> AppResult<Value> {
        serde_json::from_slice(files.get(n).map(Vec::as_slice).unwrap_or(b"[]"))
            .map_err(|e| AppError::bad(format!("invalid {n}: {e}")))
    };
    let comps: Vec<ExportedComponent> = serde_json::from_value(parse("components.json")?)
        .map_err(|e| AppError::bad(e.to_string()))?;
    let conts: Vec<ExportedContent> = serde_json::from_value(parse("contents.json")?)
        .map_err(|e| AppError::bad(e.to_string()))?;
    let assets: Vec<ExportedAsset> =
        serde_json::from_value(parse("assets.json")?).map_err(|e| AppError::bad(e.to_string()))?;
    let flds: Vec<FolderDto> =
        serde_json::from_value(parse("folders.json")?).map_err(|e| AppError::bad(e.to_string()))?;
    let mut report = ImportReport {
        dry_run,
        components_created: vec![],
        components_versioned: vec![],
        components_unchanged: vec![],
        contents_created: 0,
        contents_updated: 0,
        id_map: BTreeMap::new(),
        conflicts: vec![],
        errors: vec![],
    };

    // 1. components, in dependency order (a component is created once every nested
    //    component it references exists)
    let mut reg = schemas::registry(&app.db, access.id()).await?;
    let mut pending: Vec<&ExportedComponent> = comps.iter().collect();
    let mut ordered: Vec<&ExportedComponent> = Vec::new();
    let mut known: std::collections::HashSet<String> = reg.latest.keys().cloned().collect();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|c| {
            let deps = (if fresh {
                c.versions.first()
            } else {
                c.versions.last()
            })
            .map(|s| s.referenced_components())
            .unwrap_or_default();
            if deps.iter().all(|d| d == &c.key || known.contains(d)) {
                known.insert(c.key.clone());
                ordered.push(c);
                false
            } else {
                true
            }
        });
        if pending.len() == before {
            for c in &pending {
                report
                    .errors
                    .push(format!("component {}: unresolved dependencies", c.key));
            }
            break;
        }
    }
    for c in &ordered {
        let Some(latest) = c.versions.last().cloned() else {
            continue;
        };
        let existing = reg
            .latest
            .get(&c.key)
            .and_then(|v| reg.all.get(&(c.key.clone(), *v)))
            .cloned();
        match existing {
            None => {
                if dry_run {
                    report.components_created.push(c.key.clone());
                    let mut s = latest.clone();
                    s.version = 1;
                    reg.latest.insert(c.key.clone(), 1);
                    reg.all.insert((c.key.clone(), 1), s);
                } else {
                    match schemas::create(
                        app,
                        actor,
                        access,
                        CreateComponentRequest {
                            schema: if fresh {
                                c.versions[0].clone()
                            } else {
                                latest.clone()
                            },
                            organization: c.organization.clone(),
                        },
                    )
                    .await
                    {
                        Ok(_) => report.components_created.push(c.key.clone()),
                        Err(e) => report.errors.push(format!("component {}: {e}", c.key)),
                    }
                }
            }
            Some(cur) if cur.fields == latest.fields && cur.name == latest.name => {
                report.components_unchanged.push(c.key.clone())
            }
            Some(_) => {
                if !dry_run
                    && let Err(e) = schemas::new_version(
                        app,
                        actor,
                        access,
                        &c.key,
                        NewVersionRequest {
                            schema: latest.clone(),
                            dry_run: false,
                        },
                    )
                    .await
                {
                    report.errors.push(format!("component {}: {e}", c.key));
                    continue;
                }
                report.components_versioned.push(c.key.clone());
            }
        }
    }
    if fresh {
        for component in &ordered {
            for schema in component.versions.iter().skip(1) {
                schemas::new_version(
                    app,
                    actor,
                    access,
                    &component.key,
                    NewVersionRequest {
                        schema: schema.clone(),
                        dry_run: false,
                    },
                )
                .await?;
            }
        }
    }
    if !dry_run {
        reg = schemas::registry(&app.db, access.id()).await?;
    }

    // 2. folders by path
    let mut folder_ids: HashMap<String, Uuid> = folder_repo::list(&app.db, access.id())
        .await?
        .into_iter()
        .map(|f| (f.path, f.id))
        .collect();
    let mut sorted_folders = flds.clone();
    sorted_folders.sort_by_key(|f| f.path.matches('/').count());
    for f in &sorted_folders {
        if folder_ids.contains_key(&f.path) || dry_run {
            continue;
        }
        let parent_path = f
            .path
            .rsplit_once('/')
            .map(|(p, _)| p.to_string())
            .unwrap_or_default();
        let parent_id = folder_ids.get(&parent_path).copied();
        match folders::create(
            app,
            actor,
            access,
            CreateFolderRequest {
                name: f.name.clone(),
                parent_id,
                slug: Some(f.slug.clone()),
            },
        )
        .await
        {
            Ok(created) => {
                folder_ids.insert(created.path, created.id);
            }
            Err(e) => report.errors.push(format!("folder {}: {e}", f.path)),
        }
    }

    // 3. assets (binary included) -> new ids
    for a in &assets {
        let existing = asset_repo::find(&app.db, access.id(), a.id).await?;
        if existing.is_some() {
            report.id_map.insert(a.id, a.id);
            continue;
        }
        let Some(bytes) = files.get(&format!("assets/{}", a.id)) else {
            report.conflicts.push(format!(
                "asset {} ({}) not included in archive",
                a.id, a.filename
            ));
            continue;
        };
        if dry_run {
            continue;
        }
        let ticket = crate::assets::prepare(
            app,
            actor,
            access,
            PrepareUploadRequest {
                filename: a.filename.clone(),
                mime: a.mime.clone(),
                size: Some(bytes.len() as i64),
                folder_id: None,
            },
        )
        .await?;
        crate::assets::upload(
            app,
            &access.space.slug,
            ticket.asset.id,
            &ticket.upload_token,
            bytes::Bytes::from(bytes.clone()),
        )
        .await?;
        match crate::assets::complete(app, actor, access, ticket.asset.id).await {
            Ok(dto) => {
                if fresh {
                    crate::assets::update(
                        app,
                        actor,
                        access,
                        dto.id,
                        UpdateAssetRequest {
                            alt: serde_json::from_value(a.alt.clone()).ok(),
                            focus: a
                                .focus
                                .as_ref()
                                .map(|f| serde_json::from_value(f.clone()).ok()),
                            attribution: Some(a.attribution.clone()),
                            folder_id: None,
                            filename: None,
                        },
                    )
                    .await?;
                }
                report.id_map.insert(a.id, dto.id);
            }
            Err(e) => report.errors.push(format!("asset {}: {e}", a.filename)),
        }
    }

    // 4. contents: map ids first (existing by external id), then write documents
    let mut targets: Vec<(ExportedContent, Option<Uuid>, String)> = Vec::new();
    for c in &conts {
        if fresh {
            let Some(first) = c.locales.first() else {
                continue;
            };
            let dto = contents::create(
                app,
                actor,
                access,
                CreateContentRequest {
                    content_type: c.content_type.clone(),
                    name: c.name.clone(),
                    locale: Some(first.locale.clone()),
                    path: Some(first.path.clone()),
                    folder_id: c.folder.as_ref().and_then(|p| folder_ids.get(p).copied()),
                    external_id: c.external_id.clone(),
                    ..Default::default()
                },
            )
            .await?;
            for other in c.locales.iter().skip(1) {
                contents::create_translation(
                    app,
                    actor,
                    access,
                    dto.id,
                    CreateTranslationRequest {
                        source_locale: first.locale.clone(),
                        target_locale: other.locale.clone(),
                        path: Some(other.path.clone()),
                        expected_source_version: None,
                    },
                )
                .await?;
            }
            report.id_map.insert(c.id, dto.id);
            report.contents_created += 1;
            targets.push((c.clone(), Some(dto.id), String::new()));
            continue;
        }
        let ext = c
            .external_id
            .clone()
            .unwrap_or_else(|| format!("epiccms:{}", c.id));
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM content_items WHERE space_id = $1 AND external_id = $2 AND archived_at IS NULL")
            .bind(access.id())
            .bind(&ext)
            .fetch_optional(&app.db)
            .await?;
        if let Some(e) = existing {
            report.id_map.insert(c.id, e);
        }
        targets.push((c.clone(), existing, ext));
    }
    for (c, existing, ext) in &targets {
        for l in &c.locales {
            let mut doc_value = l.draft.to_value();
            rewrite_ids(&mut doc_value, &report.id_map);
            let doc = match Document::from_value(doc_value) {
                Ok(d) => d,
                Err(e) => {
                    report.errors.push(format!("content {}: {e}", c.name));
                    continue;
                }
            };
            let (issues, _) = validate_document(&doc, &reg);
            let blocking: Vec<_> = issues
                .iter()
                .filter(|i| {
                    i.code != "required" && i.code != "too_few_items" && i.code != "unknown_content"
                })
                .collect();
            if !blocking.is_empty() {
                report.errors.push(format!(
                    "content {} [{}]: {}",
                    c.name,
                    l.locale,
                    blocking
                        .iter()
                        .map(|i| format!("{} {}", i.path, i.code))
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
                continue;
            }
            if dry_run {
                continue;
            }
            let target_id = existing.or_else(|| report.id_map.get(&c.id).copied());
            match target_id {
                None => {
                    let created = contents::create(
                        app,
                        actor,
                        access,
                        CreateContentRequest {
                            content_type: c.content_type.clone(),
                            name: c.name.clone(),
                            locale: Some(l.locale.clone()),
                            path: Some(l.path.clone()),
                            folder_id: c.folder.as_ref().and_then(|p| folder_ids.get(p).copied()),
                            fields: None,
                            seo: None,
                            external_id: Some(ext.clone()),
                            template: None,
                        },
                    )
                    .await;
                    match created {
                        Ok(dto) => {
                            report.id_map.insert(c.id, dto.id);
                            report.contents_created += 1;
                            if let Err(e) = contents::save_revision(
                                app,
                                actor,
                                access,
                                dto.id,
                                SaveRevisionRequest {
                                    locale: Some(l.locale.clone()),
                                    expected_version: Some(dto.version),
                                    document: Some(doc.clone()),
                                    message: Some("import".into()),
                                    ..Default::default()
                                },
                            )
                            .await
                            {
                                report
                                    .errors
                                    .push(format!("content {} [{}]: {e}", c.name, l.locale));
                            }
                        }
                        Err(e) => report
                            .errors
                            .push(format!("content {} [{}]: {e}", c.name, l.locale)),
                    }
                }
                Some(id) => {
                    let current = contents::get(app, access, id, Some(&l.locale)).await;
                    let result = match current {
                        Ok(cur) => contents::save_revision(
                            app,
                            actor,
                            access,
                            id,
                            SaveRevisionRequest {
                                locale: Some(l.locale.clone()),
                                expected_version: Some(cur.version),
                                document: Some(doc.clone()),
                                message: Some("import".into()),
                                ..Default::default()
                            },
                        )
                        .await
                        .map(|_| ()),
                        Err(AppError::NotFound(_)) => {
                            let src = c
                                .locales
                                .first()
                                .map(|x| x.locale.clone())
                                .unwrap_or_default();
                            contents::create_translation(
                                app,
                                actor,
                                access,
                                id,
                                CreateTranslationRequest {
                                    source_locale: src,
                                    target_locale: l.locale.clone(),
                                    path: Some(l.path.clone()),
                                    expected_source_version: None,
                                },
                            )
                            .await
                            .map(|_| ())
                        }
                        Err(e) => Err(e),
                    };
                    match result {
                        Ok(()) => report.contents_updated += 1,
                        Err(e) => report
                            .errors
                            .push(format!("content {} [{}]: {e}", c.name, l.locale)),
                    }
                }
            }
        }
    }
    if !dry_run {
        spaces::bump_generation(&app.db, access.id()).await?;
        audit::record(&app.db, actor, Some(access.id()), "space.imported", Some(("space", access.id())), json!({"created": report.contents_created, "updated": report.contents_updated, "errors": report.errors.len()})).await?;
    }
    Ok(report)
}
