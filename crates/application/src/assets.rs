//! Media: controlled upload (prepare -> upload -> complete), verification of the real MIME
//! type, size, dimensions and hash, references and deletion control.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::outbox::{self, events};
use crate::{App, SpaceAccess, audit, security};
use bytes::Bytes;
use epiccms_domain::auth::Scope;
use epiccms_domain::hash::sha256_hex;
use epiccms_persistence::assets::{self as repo, AssetFilter, AssetRow};
use epiccms_persistence::contents as content_repo;
use epiccms_persistence::cursor::{Cursor, page_size};
use epiccms_shared_contracts::*;
use serde_json::json;
use std::collections::BTreeMap;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

pub mod variants;

/// Accepted types, detected from magic bytes (never from the name or extension).
/// SVG, HTML and executables are refused in the MVP.
pub const ALLOWED_MIME: [&str; 6] = [
    "image/jpeg",
    "image/png",
    "image/gif",
    "image/webp",
    "image/avif",
    "application/pdf",
];
const MAX_SIDE: usize = 16_384;
const MAX_PIXELS: usize = 80_000_000;

fn object_key(space_id: Uuid, id: Uuid) -> String {
    format!("spaces/{space_id}/assets/{id}")
}

pub fn sanitize_filename(name: &str) -> AppResult<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let cleaned: String = base.chars().filter(|c| !c.is_control()).take(200).collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return Err(AppError::invalid(
            "/filename",
            "invalid_filename",
            "invalid file name",
        ));
    }
    Ok(cleaned)
}

pub(crate) fn focus_of(a: &AssetRow) -> Option<FocusPoint> {
    a.focus
        .as_ref()
        .and_then(|f| serde_json::from_value(f.clone()).ok())
}

pub fn to_dto(app: &App, space_ref: &str, a: AssetRow) -> AssetDto {
    let alt: BTreeMap<String, String> = serde_json::from_value(a.alt.clone()).unwrap_or_default();
    let focus = focus_of(&a);
    let url = app.url(&format!(
        "/api/v1/spaces/{space_ref}/assets/{}/content",
        a.id
    ));
    AssetDto {
        variants: variants::links(&a, &url),
        variants_pending: a.status == "ready"
            && matches!(a.mime.as_deref(), Some("image/jpeg" | "image/png"))
            && a.variants.is_none(),
        url,
        id: a.id,
        filename: a.filename,
        mime: a.mime,
        size: a.size_bytes,
        sha256: a.sha256,
        width: a.width,
        height: a.height,
        alt,
        focus,
        attribution: a.attribution,
        folder_id: a.folder_id,
        status: a.status,
        rejection_reason: a.rejection_reason,
        created_at: a.created_at,
    }
}

pub async fn prepare(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: PrepareUploadRequest,
) -> AppResult<UploadTicket> {
    access.require(Scope::AssetsWrite)?;
    let filename = sanitize_filename(&req.filename)?;
    let max = app.config.max_upload_bytes;
    if let Some(size) = req.size
        && (size <= 0 || size > max)
    {
        return Err(AppError::PayloadTooLarge(format!(
            "files are limited to {max} bytes"
        )));
    }
    if let Some(m) = &req.mime
        && !ALLOWED_MIME.contains(&m.as_str())
    {
        return Err(AppError::UnsupportedMedia(format!(
            "type `{m}` is not accepted (allowed: {})",
            ALLOWED_MIME.join(", ")
        )));
    }
    if let Some(f) = req.folder_id
        && !repo::list_folders(&app.db, access.id())
            .await?
            .iter()
            .any(|x| x.id == f)
    {
        return Err(AppError::invalid(
            "/folderId",
            "unknown_folder",
            "asset folder does not exist",
        ));
    }
    let id = Uuid::now_v7();
    let token = security::random_secret();
    let expires_at = OffsetDateTime::now_utc() + Duration::minutes(app.config.upload_ttl_minutes);
    let row = repo::insert_pending(
        &app.db,
        id,
        access.id(),
        req.folder_id,
        &object_key(access.id(), id),
        &filename,
        req.mime.as_deref(),
        max,
        &security::token_hash(&token),
        expires_at,
        actor.user_id,
    )
    .await?;
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "asset.upload_prepared",
        Some(("asset", id)),
        json!({"filename": filename}),
    )
    .await?;
    let slug = access.space.slug.clone();
    Ok(UploadTicket {
        upload_url: app.url(&format!("/api/v1/spaces/{slug}/assets/{id}/content")),
        complete_url: app.url(&format!("/api/v1/spaces/{slug}/assets/{id}/complete")),
        upload_token: token,
        max_bytes: max,
        expires_at,
        asset: to_dto(app, &slug, row),
    })
}

/// Stores the raw bytes of a prepared upload. Authorised by the one-time upload ticket.
pub async fn upload(
    app: &App,
    space_ref: &str,
    id: Uuid,
    token: &str,
    data: Bytes,
) -> AppResult<()> {
    let space = app
        .resolve_space(space_ref)
        .await?
        .ok_or_else(|| AppError::not_found("space"))?;
    epiccms_persistence::select_space(space.id);
    let a = repo::find_by_upload_token(&app.db, space.id, id, &security::token_hash(token))
        .await?
        .ok_or_else(|| AppError::Unauthorized("invalid or expired upload ticket".into()))?;
    if data.is_empty() {
        return Err(AppError::bad("empty upload"));
    }
    if data.len() as i64 > a.max_bytes {
        return Err(AppError::PayloadTooLarge(format!(
            "files are limited to {} bytes",
            a.max_bytes
        )));
    }
    let len = data.len() as i64;
    app.storage.put(&a.object_key, data).await?;
    repo::mark_uploaded(&app.db, space.id, id, len).await?;
    Ok(())
}

/// Verifies the uploaded object and finalises the asset (or rejects and deletes it).
pub async fn complete(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
) -> AppResult<AssetDto> {
    access.require(Scope::AssetsWrite)?;
    let a = repo::find(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("asset"))?;
    match a.status.as_str() {
        "ready" => return Ok(to_dto(app, &access.space.slug, a)),
        "uploaded" => {}
        "pending" => return Err(AppError::conflict("nothing has been uploaded yet")),
        other => return Err(AppError::conflict(format!("asset is {other}"))),
    }
    let data = app.storage.get(&a.object_key).await?;
    let verdict = inspect(&data, a.max_bytes, a.declared_mime.as_deref());
    match verdict {
        Err(reason) => {
            app.storage.delete(&a.object_key).await?;
            repo::mark_rejected(&app.db, access.id(), id, &reason).await?;
            audit::record(
                &app.db,
                actor,
                Some(access.id()),
                "asset.rejected",
                Some(("asset", id)),
                json!({"reason": reason}),
            )
            .await?;
            Err(AppError::UnsupportedMedia(reason))
        }
        Ok(info) => {
            let mut tx = app.db.begin().await?;
            let row = repo::mark_ready(
                &mut *tx,
                access.id(),
                id,
                &info.mime,
                data.len() as i64,
                &info.sha256,
                info.width,
                info.height,
            )
            .await?;
            audit::record(
                &mut *tx,
                actor,
                Some(access.id()),
                "asset.ready",
                Some(("asset", id)),
                json!({"mime": info.mime, "size": data.len(), "sha256": info.sha256}),
            )
            .await?;
            outbox::emit(
                &mut *tx,
                access.id(),
                events::ASSET_READY,
                json!({"assetId": id, "mime": info.mime}),
            )
            .await?;
            tx.commit().await?;
            Ok(to_dto(app, &access.space.slug, row))
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Inspection {
    pub mime: String,
    pub sha256: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

/// Pure verification of uploaded bytes.
pub fn inspect(data: &[u8], max_bytes: i64, declared: Option<&str>) -> Result<Inspection, String> {
    if data.is_empty() {
        return Err("empty file".into());
    }
    if data.len() as i64 > max_bytes {
        return Err(format!("file exceeds {max_bytes} bytes"));
    }
    let mime = infer::get(data)
        .map(|t| t.mime_type().to_string())
        .ok_or_else(|| "unrecognised file type".to_string())?;
    if !ALLOWED_MIME.contains(&mime.as_str()) {
        return Err(format!("file type {mime} is not accepted"));
    }
    if let Some(d) = declared
        && d != mime
    {
        return Err(format!(
            "declared type {d} does not match detected type {mime}"
        ));
    }
    let (width, height) = if mime.starts_with("image/") {
        let size =
            imagesize::blob_size(data).map_err(|e| format!("cannot read image dimensions: {e}"))?;
        if size.width == 0
            || size.height == 0
            || size.width > MAX_SIDE
            || size.height > MAX_SIDE
            || size.width * size.height > MAX_PIXELS
        {
            return Err(format!(
                "image dimensions {}x{} exceed the limits",
                size.width, size.height
            ));
        }
        (Some(size.width as i32), Some(size.height as i32))
    } else {
        (None, None)
    };
    Ok(Inspection {
        mime,
        sha256: sha256_hex(data),
        width,
        height,
    })
}

#[derive(Debug, Default, Clone)]
pub struct AssetQuery {
    pub folder_id: Option<Uuid>,
    pub query: Option<String>,
    pub mime_prefix: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

pub async fn list(app: &App, access: &SpaceAccess, q: AssetQuery) -> AppResult<Page<AssetDto>> {
    access.require(Scope::AssetsRead)?;
    let limit = page_size(q.limit, 50, 200);
    let rows = repo::list(
        &app.db,
        access.id(),
        &AssetFilter {
            folder_id: q.folder_id,
            query: q.query.filter(|s| !s.trim().is_empty()),
            mime_prefix: q.mime_prefix,
            cursor: q.cursor.as_deref().and_then(Cursor::decode),
            limit: limit + 1,
        },
    )
    .await?;
    let slug = access.space.slug.clone();
    Ok(crate::mappers::page(
        rows,
        limit,
        |r| Cursor {
            ts: r.created_at,
            id: r.id,
        },
        |r| to_dto(app, &slug, r),
    ))
}

pub async fn get(app: &App, access: &SpaceAccess, id: Uuid) -> AppResult<AssetDto> {
    access.require(Scope::AssetsRead)?;
    let a = repo::find(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("asset"))?;
    Ok(to_dto(app, &access.space.slug, a))
}

pub async fn usage(app: &App, access: &SpaceAccess, id: Uuid) -> AppResult<Vec<AssetUsage>> {
    access.require(Scope::AssetsRead)?;
    Ok(
        content_repo::referencing_items(&app.db, access.id(), "asset", id)
            .await?
            .into_iter()
            .map(|(content_id, locale, published)| AssetUsage {
                content_id,
                locale,
                published,
            })
            .collect(),
    )
}

pub async fn bytes(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
    format: Option<&str>,
) -> AppResult<(Bytes, String, String)> {
    access.require(Scope::AssetsRead)?;
    let a = repo::find(&app.db, access.id(), id)
        .await?
        .filter(|a| a.status == "ready")
        .ok_or_else(|| AppError::not_found("asset"))?;
    let a = variants::select(a, format)?;
    let data = app.storage.get(&a.object_key).await?;
    Ok((
        data,
        a.mime.unwrap_or_else(|| "application/octet-stream".into()),
        a.filename,
    ))
}

pub async fn update(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: UpdateAssetRequest,
) -> AppResult<AssetDto> {
    access.require(Scope::AssetsWrite)?;
    let a = repo::find(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("asset"))?;
    let mut alt: BTreeMap<String, String> =
        serde_json::from_value(a.alt.clone()).unwrap_or_default();
    if let Some(new_alt) = req.alt {
        for (k, v) in &new_alt {
            if !access.space.locales.contains(k) {
                return Err(AppError::invalid(
                    "/alt",
                    "unknown_locale",
                    format!("locale `{k}` is not enabled"),
                ));
            }
            if v.chars().count() > 500 {
                return Err(AppError::invalid(
                    "/alt",
                    "too_long",
                    "alt text is limited to 500 characters",
                ));
            }
        }
        alt = new_alt
            .into_iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .collect();
    }
    let focus = match req.focus {
        Some(Some(f)) if !f.is_valid() => {
            return Err(AppError::invalid(
                "/focus",
                "invalid_focus",
                "focus x and y must be between 0 and 1",
            ));
        }
        Some(f) => f.map(|f| json!(f)),
        None => a.focus.clone(),
    };
    let attribution = match req.attribution {
        Some(v) => v,
        None => a.attribution.clone(),
    };
    let folder = match req.folder_id {
        Some(v) => v,
        None => a.folder_id,
    };
    let filename = match &req.filename {
        Some(f) => sanitize_filename(f)?,
        None => a.filename.clone(),
    };
    let mut tx = app.db.begin().await?;
    let row = repo::update_meta(
        &mut *tx,
        access.id(),
        id,
        &serde_json::to_value(&alt).unwrap_or_default(),
        focus.as_ref(),
        attribution.as_deref(),
        folder,
        &filename,
    )
    .await?;
    epiccms_persistence::spaces::bump_generation(&mut *tx, access.id()).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "asset.updated",
        Some(("asset", id)),
        json!({"alt": alt, "focus": focus, "filename": filename}),
    )
    .await?;
    tx.commit().await?;
    Ok(to_dto(app, &access.space.slug, row))
}

/// Archives an asset unless a current draft or published revision references it.
pub async fn delete(app: &App, actor: &Actor, access: &SpaceAccess, id: Uuid) -> AppResult<()> {
    access.require(Scope::AssetsWrite)?;
    let refs = content_repo::referencing_items(&app.db, access.id(), "asset", id).await?;
    if !refs.is_empty() {
        return Err(AppError::conflict(format!(
            "asset is referenced by {} content(s)",
            refs.len()
        )));
    }
    let a = repo::find(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("asset"))?;
    let mut tx = app.db.begin().await?;
    repo::archive(&mut *tx, access.id(), id).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "asset.archived",
        Some(("asset", id)),
        json!({"filename": a.filename}),
    )
    .await?;
    outbox::emit(
        &mut *tx,
        access.id(),
        events::ASSET_ARCHIVED,
        json!({"assetId": id}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn folders(app: &App, access: &SpaceAccess) -> AppResult<Vec<AssetFolderDto>> {
    access.require(Scope::AssetsRead)?;
    Ok(repo::list_folders(&app.db, access.id())
        .await?
        .into_iter()
        .map(|f| AssetFolderDto {
            id: f.id,
            parent_id: f.parent_id,
            name: f.name,
        })
        .collect())
}

pub async fn create_folder(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    name: &str,
    parent_id: Option<Uuid>,
) -> AppResult<AssetFolderDto> {
    access.require(Scope::AssetsWrite)?;
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 120 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-120 characters",
        ));
    }
    let f = repo::insert_folder(&app.db, access.id(), parent_id, n)
        .await
        .map_err(|e| {
            if epiccms_persistence::is_fk_violation(&e) {
                AppError::invalid(
                    "/parentId",
                    "unknown_folder",
                    "parent folder does not exist",
                )
            } else {
                e.into()
            }
        })?;
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "asset_folder.created",
        Some(("asset_folder", f.id)),
        json!({"name": n}),
    )
    .await?;
    Ok(AssetFolderDto {
        id: f.id,
        parent_id: f.parent_id,
        name: f.name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1x1 transparent PNG
    pub const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn inspection() {
        let i = inspect(PNG, 1000, Some("image/png")).unwrap();
        assert_eq!(i.mime, "image/png");
        assert_eq!((i.width, i.height), (Some(1), Some(1)));
        assert!(inspect(PNG, 10, None).is_err(), "size limit");
        assert!(
            inspect(PNG, 1000, Some("image/jpeg"))
                .unwrap_err()
                .contains("does not match")
        );
        assert!(
            inspect(
                b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>",
                1000,
                None
            )
            .is_err()
        );
        assert!(inspect(b"<!doctype html><html><script>x</script>", 1000, None).is_err());
        assert!(
            inspect(
                b"MZ\x90\x00\x03\x00\x00\x00\x04\x00\x00\x00\xff\xff",
                1000,
                None
            )
            .is_err(),
            "executables refused"
        );
    }

    #[test]
    fn filenames() {
        assert_eq!(sanitize_filename("../../etc/passwd").unwrap(), "passwd");
        assert_eq!(sanitize_filename("C:\\x\\photo.jpg").unwrap(), "photo.jpg");
        assert!(sanitize_filename("..").is_err());
    }
}
