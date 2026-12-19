//! Content folders (tree, no cycles).
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::{App, SpaceAccess, audit};
use epiccms_domain::auth::Scope;
use epiccms_domain::text::slugify;
use epiccms_persistence::folders as repo;
use epiccms_shared_contracts::{CreateFolderRequest, FolderDto, UpdateFolderRequest};
use serde_json::json;
use uuid::Uuid;

fn dto(f: repo::FolderRow) -> FolderDto {
    FolderDto {
        id: f.id,
        parent_id: f.parent_id,
        name: f.name,
        slug: f.slug,
        path: f.path,
    }
}

pub async fn list(app: &App, access: &SpaceAccess) -> AppResult<Vec<FolderDto>> {
    access.require(Scope::ContentRead)?;
    Ok(repo::list(&app.db, access.id())
        .await?
        .into_iter()
        .map(dto)
        .collect())
}

fn check_name(name: &str) -> AppResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 120 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-120 characters",
        ));
    }
    Ok(n.to_string())
}

pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateFolderRequest,
) -> AppResult<FolderDto> {
    access.require(Scope::ContentWrite)?;
    let name = check_name(&req.name)?;
    let slug = slugify(req.slug.as_deref().unwrap_or(&name));
    if slug.is_empty() {
        return Err(AppError::invalid(
            "/slug",
            "invalid_slug",
            "slug must contain letters or digits",
        ));
    }
    let parent_path = match req.parent_id {
        Some(p) => {
            repo::find(&app.db, access.id(), p)
                .await?
                .ok_or_else(|| {
                    AppError::invalid(
                        "/parentId",
                        "unknown_folder",
                        "parent folder does not exist",
                    )
                })?
                .path
        }
        None => String::new(),
    };
    let path = format!("{parent_path}/{slug}");
    let mut tx = app.db.begin().await?;
    let f = repo::insert(
        &mut *tx,
        Uuid::now_v7(),
        access.id(),
        req.parent_id,
        &name,
        &slug,
        &path,
    )
    .await
    .map_err(|e| {
        if epiccms_persistence::is_unique_violation(&e) {
            AppError::conflict(format!("folder `{path}` already exists"))
        } else {
            e.into()
        }
    })?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "folder.created",
        Some(("folder", f.id)),
        json!({"path": path}),
    )
    .await?;
    tx.commit().await?;
    Ok(dto(f))
}

pub async fn update(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: UpdateFolderRequest,
) -> AppResult<FolderDto> {
    access.require(Scope::ContentWrite)?;
    let mut tx = app.db.begin().await?;
    let f = repo::find(&mut *tx, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("folder"))?;
    let name = match &req.name {
        Some(n) => check_name(n)?,
        None => f.name.clone(),
    };
    let parent_id = req.parent_id.unwrap_or(f.parent_id);
    let parent_path = match parent_id {
        Some(p) => {
            let parent = repo::find(&mut *tx, access.id(), p).await?.ok_or_else(|| {
                AppError::invalid(
                    "/parentId",
                    "unknown_folder",
                    "parent folder does not exist",
                )
            })?;
            // cycle prevention: the new parent cannot be the folder itself or a descendant
            if parent.id == f.id || parent.path.starts_with(&format!("{}/", f.path)) {
                return Err(AppError::invalid(
                    "/parentId",
                    "folder_cycle",
                    "a folder cannot be moved inside itself",
                ));
            }
            parent.path
        }
        None => String::new(),
    };
    let slug = slugify(&name);
    let new_path = format!("{parent_path}/{slug}");
    repo::update(
        &mut *tx,
        access.id(),
        id,
        parent_id,
        &name,
        &slug,
        &f.path,
        &new_path,
    )
    .await
    .map_err(|e| {
        if epiccms_persistence::is_unique_violation(&e) {
            AppError::conflict(format!("folder `{new_path}` already exists"))
        } else {
            e.into()
        }
    })?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "folder.updated",
        Some(("folder", id)),
        json!({"from": f.path, "to": new_path}),
    )
    .await?;
    tx.commit().await?;
    let f = repo::find(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("folder"))?;
    Ok(dto(f))
}

pub async fn delete(app: &App, actor: &Actor, access: &SpaceAccess, id: Uuid) -> AppResult<()> {
    access.require(Scope::ContentWrite)?;
    let mut tx = app.db.begin().await?;
    repo::find(&mut *tx, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("folder"))?;
    if !repo::is_empty(&mut *tx, access.id(), id).await? {
        return Err(AppError::conflict("folder is not empty"));
    }
    repo::delete(&mut *tx, access.id(), id).await.map_err(|e| {
        if epiccms_persistence::is_fk_violation(&e) {
            AppError::conflict("folder still contains archived contents")
        } else {
            e.into()
        }
    })?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "folder.deleted",
        Some(("folder", id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
