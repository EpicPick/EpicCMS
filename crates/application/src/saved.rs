//! Reusable blocks of the editor: saved copies, layouts (structure only) and
//! synchronised blocks. A synchronised block is an ordinary `shared_block` content, so
//! drafts, revisions, languages, validation and publication work as for any content.
use crate::actor::Actor;
use crate::contents::{self, resolve_locale, validate_full};
use crate::error::{AppError, AppResult};
use crate::outbox::{self, events};
use crate::schemas::{self, registry};
use crate::{App, SpaceAccess, audit, delivery};
use epiccms_domain::Document;
use epiccms_domain::auth::Scope;
use epiccms_domain::ops::{LatestSchemas, reassign_ids};
use epiccms_domain::saved::{SHARED, SYNCED, inline, shared_body, sources, to_layout};
use epiccms_domain::schema::{ComponentKind, ComponentSchema, FieldDef, FieldKind};
use epiccms_domain::text::slugify;
use epiccms_persistence::saved::{self as repo, SavedRow, SourceRow};
use epiccms_shared_contracts::*;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use uuid::Uuid;

pub const MAX_SAVED: i64 = 200;
const MAX_BLOCKS: usize = 40;
const ROOT: &str = "saved_blocks";

fn dto(r: SavedRow) -> SavedBlockDto {
    SavedBlockDto {
        id: r.id,
        name: r.name,
        mode: if r.mode == "layout" {
            SavedMode::Layout
        } else {
            SavedMode::Copy
        },
        blocks: r.blocks.as_array().cloned().unwrap_or_default(),
        locale: None,
        published: false,
        changed: false,
        pages: 0,
        updated_at: r.created_at,
    }
}

fn source_dto(r: SourceRow, pages: usize) -> SavedBlockDto {
    let block = r
        .content
        .get("fields")
        .and_then(Value::as_object)
        .and_then(shared_body)
        .cloned();
    SavedBlockDto {
        id: r.item_id,
        name: r.name,
        mode: SavedMode::Synced,
        blocks: block.into_iter().collect(),
        locale: Some(r.locale),
        published: r.published,
        changed: r.changed,
        pages,
        updated_at: r.updated_at,
    }
}

/// Copies and layouts, then synchronised blocks in the best language for `locale`.
pub async fn list(
    app: &App,
    access: &SpaceAccess,
    locale: Option<&str>,
) -> AppResult<Vec<SavedBlockDto>> {
    access.require(Scope::ContentRead)?;
    let locale = resolve_locale(access, locale)?;
    let locales = delivery::candidates(access, Some(&locale), delivery::Fallback::Chain)?;
    let mut out: Vec<SavedBlockDto> = repo::list(&app.db, access.id())
        .await?
        .into_iter()
        .map(dto)
        .collect();
    let mut pages: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for u in repo::usages(&app.db, access.id(), None).await? {
        let p = pages.entry(u.source_id).or_default();
        if !p.contains(&u.item_id) {
            p.push(u.item_id);
        }
    }
    let mut synced: Vec<SavedBlockDto> = repo::sources(&app.db, access.id(), None, &locales, true)
        .await?
        .into_iter()
        .map(|r| {
            let n = pages.get(&r.item_id).map(Vec::len).unwrap_or(0);
            source_dto(r, n)
        })
        .collect();
    synced.sort_by_key(|s| s.name.to_lowercase());
    out.extend(synced);
    Ok(out)
}

pub async fn usages(app: &App, access: &SpaceAccess, id: Uuid) -> AppResult<Vec<SavedBlockUsage>> {
    access.require(Scope::ContentRead)?;
    Ok(repo::usages(&app.db, access.id(), Some(id))
        .await?
        .into_iter()
        .map(|u| SavedBlockUsage {
            content_id: u.item_id,
            name: u.name,
            locale: u.locale,
            path: u.path,
            published: u.published,
        })
        .collect())
}

/// Validates blocks on their own, as the body of a throwaway content type.
pub(crate) async fn check(
    app: &App,
    access: &SpaceAccess,
    reg: &schemas::Registry,
    blocks: &[Value],
) -> AppResult<()> {
    let mut reg = reg.clone();
    reg.all.insert(
        (ROOT.into(), 1),
        ComponentSchema {
            key: ROOT.into(),
            version: 1,
            kind: ComponentKind::Root,
            name: ROOT.into(),
            description: None,
            preview_field: None,
            fields: vec![FieldDef {
                key: "blocks".into(),
                label: None,
                description: None,
                required: false,
                translatable: true,
                default: None,
                kind: FieldKind::Blocks {
                    allow: vec![],
                    min_items: None,
                    max_items: None,
                },
            }],
        },
    );
    let doc = Document {
        component: ROOT.into(),
        schema_version: 1,
        fields: Map::from_iter([("blocks".to_string(), json!(blocks))]),
        seo: None,
    };
    let (blocking, _, _) = validate_full(app, access.id(), &reg, &doc).await?;
    if blocking.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(blocking))
    }
}

/// Installs the two components used by synchronised blocks when they are missing.
async fn ensure_components(app: &App, actor: &Actor, access: &SpaceAccess) -> AppResult<()> {
    let reg = registry(&app.db, access.id()).await?;
    let missing: Vec<&str> = [SHARED, SYNCED]
        .into_iter()
        .filter(|k| reg.latest(k).is_none())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    if access.require(Scope::SchemasWrite).is_err() {
        return Err(AppError::conflict(
            "Les blocs synchronisés ne sont pas encore activés : une personne autorisée à modifier les composants doit créer le premier.",
        ));
    }
    for key in missing {
        let c = crate::kits::all()
            .iter()
            .flat_map(|k| &k.components)
            .find(|c| c.schema.key == key)
            .ok_or_else(|| AppError::not_found("component"))?;
        schemas::create(
            app,
            actor,
            access,
            CreateComponentRequest {
                schema: c.schema.clone(),
                organization: c.organization.clone(),
            },
        )
        .await?;
    }
    Ok(())
}

pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateSavedBlockRequest,
) -> AppResult<SavedBlockDto> {
    create_with_id(app, actor, access, req, Uuid::now_v7()).await
}

/// `id` becomes the content of a synchronised block (plans refer to it in advance).
pub(crate) async fn create_with_id(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateSavedBlockRequest,
    id: Uuid,
) -> AppResult<SavedBlockDto> {
    access.require(Scope::ContentWrite)?;
    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-120 characters",
        ));
    }
    if req.blocks.is_empty() || req.blocks.len() > MAX_BLOCKS {
        return Err(AppError::invalid(
            "/blocks",
            "invalid_count",
            format!("1-{MAX_BLOCKS} blocks expected"),
        ));
    }
    let reg = registry(&app.db, access.id()).await?;
    let mut blocks = req.blocks;
    blocks.iter_mut().for_each(reassign_ids);
    check(app, access, &reg, &blocks).await?;
    if req.mode == SavedMode::Synced {
        return create_synced(app, actor, access, id, name, blocks, req.locale).await;
    }
    if req.mode == SavedMode::Layout {
        blocks.iter_mut().for_each(|b| to_layout(b, &reg));
    }
    let mode = if req.mode == SavedMode::Layout {
        "layout"
    } else {
        "copy"
    };
    let mut tx = app.db.begin().await?;
    if repo::count_for_insert(&mut tx, access.id()).await? >= MAX_SAVED {
        return Err(AppError::invalid(
            "/",
            "too_many_saved_blocks",
            format!("at most {MAX_SAVED} saved blocks per space"),
        ));
    }
    let row = repo::insert(
        &mut *tx,
        access.id(),
        &name,
        mode,
        &json!(blocks),
        actor.user_id,
    )
    .await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "saved_block.created",
        Some(("saved_block", row.id)),
        json!({"mode": mode, "blocks": blocks.len()}),
    )
    .await?;
    tx.commit().await?;
    Ok(dto(row))
}

async fn create_synced(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content_id: Uuid,
    name: String,
    blocks: Vec<Value>,
    locale: Option<String>,
) -> AppResult<SavedBlockDto> {
    if blocks.len() != 1 {
        return Err(AppError::invalid(
            "/blocks",
            "invalid_count",
            "a synchronised block is made of one block",
        ));
    }
    ensure_components(app, actor, access).await?;
    let id = Uuid::now_v7().simple().to_string();
    let content = contents::create_with_id(
        app,
        actor,
        access,
        CreateContentRequest {
            content_type: SHARED.into(),
            path: Some(format!(
                "/globals/blocks/{}-{}",
                slugify(&name),
                &id[id.len() - 6..]
            )),
            fields: Some(Map::from_iter([
                ("title".to_string(), json!(name)),
                ("body".to_string(), json!(blocks)),
            ])),
            name,
            locale,
            ..Default::default()
        },
        content_id,
    )
    .await?;
    list(app, access, Some(&content.locale))
        .await?
        .into_iter()
        .find(|b| b.id == content.id)
        .ok_or_else(|| AppError::not_found("content"))
}

/// Deletes a copy or a layout; pages made from it are independent and stay unchanged.
/// A synchronised block is a content: it is archived only when no page uses it.
pub async fn delete(app: &App, actor: &Actor, access: &SpaceAccess, id: Uuid) -> AppResult<()> {
    access.require(Scope::ContentWrite)?;
    access.require(Scope::ContentDestructive)?;
    let mut tx = app.db.begin().await?;
    if repo::delete(&mut *tx, access.id(), id).await? {
        audit::record(
            &mut *tx,
            actor,
            Some(access.id()),
            "saved_block.deleted",
            Some(("saved_block", id)),
            json!({}),
        )
        .await?;
        tx.commit().await?;
        return Ok(());
    }
    drop(tx);
    let found = repo::sources(
        &app.db,
        access.id(),
        Some(&[id]),
        &access.space.locales,
        true,
    )
    .await?;
    let Some(source) = found.into_iter().next() else {
        return Err(AppError::not_found("saved block"));
    };
    let used = repo::usages(&app.db, access.id(), Some(id)).await?;
    if !used.is_empty() {
        return Err(AppError::conflict(format!(
            "Ce bloc synchronisé est utilisé par « {} ». Détachez-le ou retirez-le des pages avant de le supprimer.",
            used[0].name
        )));
    }
    contents::update_meta(
        app,
        actor,
        access,
        id,
        UpdateContentRequest {
            locale: Some(source.locale),
            archived: Some(true),
            ..Default::default()
        },
    )
    .await?;
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum Sources<'a> {
    Public,
    Draft,
    Campaign(Uuid),
    Proposal(&'a HashMap<Uuid, Value>),
}

/// A campaign only sees its own translations and published sources.
pub(crate) async fn resolve(
    app: &App,
    space_id: Uuid,
    docs: &mut [Document],
    locales: &[String],
    mode: Sources<'_>,
) -> AppResult<()> {
    let mut ids: Vec<Uuid> = docs.iter().flat_map(|d| sources(&d.fields)).collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Ok(());
    }
    if let Sources::Campaign(c) = mode {
        let rows =
            epiccms_persistence::delivery::site_rows(&app.db, space_id, c, Some(&ids), None, None)
                .await?;
        let mut blocks = HashMap::new();
        for locale in locales {
            for row in rows
                .iter()
                .filter(|r| r.content_type == "shared_block" && &r.locale == locale)
            {
                if let Some(block) = row.content["fields"].as_object().and_then(shared_body) {
                    blocks.entry(row.item_id).or_insert_with(|| block.clone());
                }
            }
        }
        for doc in docs {
            inline(&mut doc.fields, &|id| blocks.get(&id).cloned());
        }
        return Ok(());
    }
    let rows = repo::sources(
        &app.db,
        space_id,
        Some(&ids),
        locales,
        !matches!(mode, Sources::Public),
    )
    .await?;
    let preview = match mode {
        Sources::Proposal(map) => Some(map),
        _ => None,
    };
    let mut blocks: HashMap<Uuid, Value> = rows
        .into_iter()
        .filter_map(|r| {
            let content = preview
                .and_then(|p| p.get(&r.item_id))
                .unwrap_or(&r.content);
            let block = shared_body(content.get("fields")?.as_object()?)?.clone();
            Some((r.item_id, block))
        })
        .collect();
    // sources that exist only in the preview (a plan not applied yet)
    for (id, content) in preview.into_iter().flatten() {
        if !blocks.contains_key(id)
            && let Some(block) = content["fields"].as_object().and_then(shared_body)
        {
            blocks.insert(*id, block.clone());
        }
    }
    for d in docs {
        inline(&mut d.fields, &|id| blocks.get(&id).cloned());
    }
    Ok(())
}

/// The published pages that show a source changed with it: tell webhook consumers, whose
/// caches are keyed by page.
pub(crate) async fn notify_pages(
    tx: &mut sqlx::PgConnection,
    space_id: Uuid,
    source: Uuid,
    generation: i64,
) -> AppResult<()> {
    for u in repo::usages(&mut *tx, space_id, Some(source)).await? {
        if !u.published {
            continue;
        }
        outbox::emit(
            &mut *tx,
            space_id,
            events::CONTENT_PUBLISHED,
            json!({"contentId": u.item_id, "locale": u.locale, "revision": u.published_version,
                "path": u.path, "generation": generation, "cause": {"sharedBlock": source}}),
        )
        .await?;
    }
    Ok(())
}
