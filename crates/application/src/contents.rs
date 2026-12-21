//! Contents: creation, immutable revisions with optimistic concurrency, structured
//! operations, publication of an exact revision, restore, translations and validation.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::outbox::{self, events};
use crate::schemas::{Registry, registry};
use crate::{App, SpaceAccess, audit, idempotency, mappers};
use epiccms_domain::auth::{AgentPublishPolicy, Scope};
use epiccms_domain::diff::diff_documents;
use epiccms_domain::document::{References, accepts_mime, default_fields, validate_document};
use epiccms_domain::hash::json_sha256;
use epiccms_domain::ops::{self, LatestSchemas};
use epiccms_domain::schema::{ComponentKind, FieldKind};
use epiccms_domain::text::{normalize_locale, normalize_path, slugify};
use epiccms_domain::{Document, ValidationIssue};
use epiccms_persistence::contents::{
    self as repo, LocaleRow, NewRelation, NewRevision, SearchFilter,
};
use epiccms_persistence::cursor::{Cursor, page_size};
use epiccms_persistence::{Tx, assets as asset_repo, components, folders, spaces, workflow};
use epiccms_shared_contracts::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

/// Issue codes that only block publication (drafts may be incomplete).
const COMPLETENESS_CODES: [&str; 2] = ["required", "too_few_items"];

pub fn resolve_locale(access: &SpaceAccess, requested: Option<&str>) -> AppResult<String> {
    match requested {
        None => Ok(access.space.default_locale.clone()),
        Some(l) => {
            let n = normalize_locale(l).ok_or_else(|| {
                AppError::invalid(
                    "/locale",
                    "invalid_locale",
                    format!("`{l}` is not a valid locale"),
                )
            })?;
            if access.space.locales.contains(&n) {
                Ok(n)
            } else {
                Err(AppError::invalid(
                    "/locale",
                    "unknown_locale",
                    format!("locale `{n}` is not enabled for this space"),
                ))
            }
        }
    }
}

/// Full validation: schema structure + references inside the same space.
/// Returns (blocking issues, completeness issues, references).
pub async fn validate_full(
    app: &App,
    space_id: Uuid,
    reg: &Registry,
    doc: &Document,
) -> AppResult<(Vec<ValidationIssue>, Vec<ValidationIssue>, References)> {
    let (issues, refs) = validate_document(doc, reg);
    let (mut completeness, mut blocking): (Vec<_>, Vec<_>) = issues
        .into_iter()
        .partition(|i| COMPLETENESS_CODES.contains(&i.code.as_str()));
    if !refs.assets.is_empty() {
        let ids: Vec<Uuid> = refs.assets.iter().map(|a| a.asset_id).collect();
        let found = asset_repo::find_many(&app.db, space_id, &ids).await?;
        for a in &refs.assets {
            match found.iter().find(|f| f.id == a.asset_id) {
                Some(f) if f.status == "ready" => {
                    if !accepts_mime(&a.accept, f.mime.as_deref().unwrap_or("")) {
                        blocking.push(ValidationIssue::new(
                            &a.path,
                            "asset_type_not_accepted",
                            format!(
                                "asset type {} is not accepted here",
                                f.mime.as_deref().unwrap_or("?")
                            ),
                        ));
                    }
                }
                Some(_) => blocking.push(ValidationIssue::new(
                    &a.path,
                    "asset_not_ready",
                    "asset is not available",
                )),
                None => blocking.push(ValidationIssue::new(
                    &a.path,
                    "unknown_asset",
                    "asset does not exist in this space",
                )),
            }
        }
    }
    if !refs.contents.is_empty() {
        let ids: Vec<Uuid> = refs.contents.iter().map(|c| c.content_id).collect();
        let found = repo::find_items(&app.db, space_id, &ids).await?;
        for c in &refs.contents {
            match found.iter().find(|f| f.id == c.content_id) {
                Some(f) => {
                    if !c.allowed_types.is_empty() && !c.allowed_types.contains(&f.content_type) {
                        blocking.push(ValidationIssue::new(
                            &c.path,
                            "relation_type_not_allowed",
                            format!("content type `{}` is not allowed here", f.content_type),
                        ));
                    }
                }
                None => blocking.push(ValidationIssue::new(
                    &c.path,
                    "unknown_content",
                    "referenced content does not exist in this space",
                )),
            }
        }
    }
    completeness.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((blocking, completeness, refs))
}

fn schema_versions_json(refs: &References) -> Value {
    let mut m: BTreeMap<String, Vec<i32>> = BTreeMap::new();
    for (k, v) in &refs.schema_versions {
        m.entry(k.clone()).or_default().push(*v);
    }
    for v in m.values_mut() {
        v.sort();
    }
    serde_json::to_value(m).unwrap_or_default()
}

/// Result of a written revision.
pub struct Written {
    pub revision_id: Uuid,
    pub revision_number: i32,
    pub content_hash: String,
}

/// Writes a new immutable revision and advances the draft pointer (caller holds the
/// locale row lock and commits). Validates blocking issues; completeness issues allowed.
#[allow(clippy::too_many_arguments)]
pub async fn write_revision(
    tx: &mut Tx<'_>,
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    item_id: Uuid,
    loc: &LocaleRow,
    doc: &Document,
    message: Option<&str>,
    emit_event: bool,
) -> AppResult<Written> {
    write_head(
        tx, app, actor, access, item_id, loc, doc, message, emit_event, None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn write_head(
    tx: &mut Tx<'_>,
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    item_id: Uuid,
    loc: &LocaleRow,
    doc: &Document,
    message: Option<&str>,
    emit_event: bool,
    campaign: Option<Uuid>,
) -> AppResult<Written> {
    let reg = registry(&mut **tx, access.id()).await?;
    let (blocking, _completeness, refs) = validate_full(app, access.id(), &reg, doc).await?;
    if !blocking.is_empty() {
        return Err(AppError::Validation(blocking));
    }
    let value = doc.to_value();
    let hash = json_sha256(&value);
    let number = repo::max_revision_number(&mut **tx, access.id(), item_id, &loc.locale).await? + 1;
    let rev = repo::insert_revision(
        &mut **tx,
        NewRevision {
            id: Uuid::now_v7(),
            space_id: access.id(),
            item_id,
            locale: &loc.locale,
            revision_number: number,
            schema_versions: &schema_versions_json(&refs),
            content: &value,
            content_hash: &hash,
            author_kind: actor.kind.as_str(),
            author_id: actor.id,
            author_label: &actor.label,
            message,
        },
    )
    .await?;
    let rels: Vec<NewRelation> = refs
        .assets
        .iter()
        .map(|a| NewRelation {
            field: &a.path,
            target_kind: "asset",
            target_id: a.asset_id,
        })
        .chain(refs.contents.iter().map(|c| NewRelation {
            field: &c.path,
            target_kind: "content",
            target_id: c.content_id,
        }))
        .collect();
    repo::insert_relations(&mut **tx, access.id(), rev.id, item_id, &rels).await?;
    if let Some(c) = campaign {
        epiccms_persistence::campaigns::move_head(
            &mut **tx,
            access.id(),
            c,
            item_id,
            &loc.locale,
            number,
            "draft",
        )
        .await?;
        audit::record(
            &mut **tx,
            actor,
            Some(access.id()),
            "campaign.revision_created",
            Some(("campaign", c)),
            json!({"content":item_id,"locale":loc.locale,"revision":number,"hash":hash}),
        )
        .await?;
        return Ok(Written {
            revision_id: rev.id,
            revision_number: number,
            content_hash: hash,
        });
    }
    if !repo::advance_draft(
        &mut **tx,
        access.id(),
        item_id,
        &loc.locale,
        rev.id,
        number,
        loc.version,
    )
    .await?
    {
        return Err(AppError::Conflict {
            message: "the content was modified concurrently".into(),
            current_version: None,
        });
    }
    let title = doc
        .fields
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        // the internal name follows the title of the default locale only
        .filter(|_| loc.locale == access.space.default_locale);
    repo::touch_item(&mut **tx, access.id(), item_id, title).await?;
    audit::record(
        &mut **tx,
        actor,
        Some(access.id()),
        "content.revision_created",
        Some(("content", item_id)),
        json!({"locale": loc.locale, "revision": number, "hash": hash, "message": message}),
    )
    .await?;
    if emit_event {
        outbox::emit(
            &mut **tx,
            access.id(),
            events::CONTENT_SAVED,
            json!({"contentId": item_id, "locale": loc.locale, "revision": number}),
        )
        .await?;
    }
    Ok(Written {
        revision_id: rev.id,
        revision_number: number,
        content_hash: hash,
    })
}

// ---------------------------------------------------------------- queries

#[derive(Debug, Default, Clone)]
pub struct ContentQuery {
    pub locale: Option<String>,
    pub folder_id: Option<Uuid>,
    pub content_type: Option<String>,
    pub query: Option<String>,
    pub status: Option<String>,
    pub path_prefix: Option<String>,
    pub include_archived: bool,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

pub async fn search(
    app: &App,
    access: &SpaceAccess,
    q: ContentQuery,
) -> AppResult<Page<ContentSummaryDto>> {
    access.require(Scope::ContentRead)?;
    let locale = resolve_locale(access, q.locale.as_deref())?;
    let limit = page_size(q.limit, 50, 200);
    if let Some(s) = &q.status
        && !["draft", "published", "changed", "unpublished"].contains(&s.as_str())
    {
        return Err(AppError::invalid(
            "/status",
            "invalid_status",
            "status must be draft, published, changed or unpublished",
        ));
    }
    let rows = repo::search(
        &app.db,
        access.id(),
        &SearchFilter {
            locale,
            folder_id: q.folder_id,
            content_type: q.content_type,
            query: q.query.filter(|s| !s.trim().is_empty()),
            status: q.status,
            path_prefix: q.path_prefix.as_deref().and_then(normalize_path),
            include_archived: q.include_archived,
            cursor: q.cursor.as_deref().and_then(Cursor::decode),
            limit: limit + 1,
        },
    )
    .await?;
    Ok(mappers::page(
        rows,
        limit,
        |r| Cursor {
            ts: r.updated_at,
            id: r.id,
        },
        mappers::summary,
    ))
}

pub async fn get(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
    locale: Option<&str>,
) -> AppResult<ContentDto> {
    get_head(app, access, id, locale, None).await
}

pub async fn get_head(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
    locale: Option<&str>,
    campaign: Option<Uuid>,
) -> AppResult<ContentDto> {
    access.require(Scope::ContentRead)?;
    let locale = resolve_locale(access, locale)?;
    let item = repo::find_item(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    let locales = repo::list_locales(&app.db, access.id(), id).await?;
    let loc = locales
        .iter()
        .find(|l| l.locale == locale)
        .ok_or_else(|| AppError::NotFound(format!("content has no `{locale}` translation")))?;
    let (revision_id, version, workflow_state) = match campaign {
        Some(c) => epiccms_persistence::campaigns::head(&app.db, access.id(), c, id, &locale)
            .await?
            .ok_or_else(|| AppError::not_found("campaign item"))?,
        None => (
            loc.draft_revision_id,
            loc.version,
            loc.workflow_state.clone(),
        ),
    };
    let rev = repo::find_revision(&app.db, access.id(), revision_id)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    let document = Document::from_value(rev.content).map_err(AppError::Internal)?;
    Ok(ContentDto {
        id: item.id,
        space_id: access.id(),
        name: item.name,
        content_type: item.content_type,
        folder_id: item.folder_id,
        external_id: item.external_id,
        locale: loc.locale.clone(),
        path: loc.path.clone(),
        version,
        revision_id: rev.id,
        content_hash: rev.content_hash,
        document,
        state: mappers::state_of(loc.published_version, version, loc.archived),
        workflow_state,
        published_version: loc.published_version,
        published_at: loc.published_at,
        locales: locales.iter().map(mappers::locale_status).collect(),
        updated_at: item.updated_at,
        archived: item.archived_at.is_some(),
    })
}

// ---------------------------------------------------------------- create

async fn default_path(
    app: &App,
    space_id: Uuid,
    folder_id: Option<Uuid>,
    name: &str,
) -> AppResult<String> {
    let slug = slugify(name);
    let slug = if slug.is_empty() {
        "untitled".to_string()
    } else {
        slug
    };
    let base = match folder_id {
        Some(f) => {
            folders::find(&app.db, space_id, f)
                .await?
                .ok_or_else(|| {
                    AppError::invalid("/folderId", "unknown_folder", "folder does not exist")
                })?
                .path
        }
        None => String::new(),
    };
    Ok(format!("{}/{slug}", base.trim_end_matches('/')))
}

pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateContentRequest,
) -> AppResult<ContentDto> {
    create_with_id(app, actor, access, req, Uuid::now_v7()).await
}

pub(crate) async fn create_with_id(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateContentRequest,
    id: Uuid,
) -> AppResult<ContentDto> {
    access.require(Scope::ContentWrite)?;
    let locale = resolve_locale(access, req.locale.as_deref())?;
    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-200 characters",
        ));
    }
    let def = components::find_definition_by_key(&app.db, access.id(), &req.content_type)
        .await?
        .filter(|d| d.archived_at.is_none())
        .ok_or_else(|| {
            AppError::invalid(
                "/type",
                "unknown_component",
                format!("content type `{}` does not exist", req.content_type),
            )
        })?;
    let kind: ComponentKind = def.kind.parse().map_err(AppError::Internal)?;
    if !kind.is_content_type() {
        return Err(AppError::invalid(
            "/type",
            "invalid_root",
            "nested components cannot be content types",
        ));
    }
    if let Some(f) = req.folder_id
        && folders::find(&app.db, access.id(), f).await?.is_none()
    {
        return Err(AppError::invalid(
            "/folderId",
            "unknown_folder",
            "folder does not exist",
        ));
    }
    let path = match &req.path {
        Some(p) => normalize_path(p)
            .ok_or_else(|| AppError::invalid("/path", "invalid_path", "invalid path"))?,
        None => default_path(app, access.id(), req.folder_id, &name).await?,
    };
    let reg = registry(&app.db, access.id()).await?;
    let schema = reg
        .latest(&def.key)
        .ok_or_else(|| AppError::not_found("component version"))?;
    let mut fields = default_fields(schema);
    let mut seo = req.seo;
    if let Some(t) = &req.template {
        access.require(Scope::ContentRead)?;
        let row = epiccms_persistence::templates::find(&app.db, access.id(), t)
            .await?
            .ok_or_else(|| {
                AppError::invalid("/template", "unknown_template", "template does not exist")
            })?;
        if row.content_type != def.key {
            return Err(AppError::invalid(
                "/template",
                "template_type_mismatch",
                format!("template `{}` is for `{}`", row.key, row.content_type),
            ));
        }
        let doc = epiccms_domain::templates::instantiate(
            &Document::from_value(row.document).map_err(AppError::Internal)?,
        );
        fields.extend(doc.fields);
        seo = seo.or(doc.seo);
        // the new page carries its own name, not the template's
        if let Some(f) = schema.field("title")
            && matches!(f.kind, FieldKind::Text { .. } | FieldKind::Textarea { .. })
        {
            fields.insert("title".into(), json!(name));
        }
    }
    if let Some(given) = req.fields {
        fields.extend(given);
    }
    if !fields.contains_key("title")
        && let Some(f) = schema.field("title")
        && matches!(f.kind, FieldKind::Text { .. } | FieldKind::Textarea { .. })
    {
        fields.insert("title".into(), json!(name));
    }
    let doc = Document {
        component: def.key.clone(),
        schema_version: schema.version,
        fields,
        seo,
    };
    let mut tx = app.db.begin().await?;
    repo::insert_item(
        &mut *tx,
        id,
        access.id(),
        req.folder_id,
        def.id,
        &name,
        req.external_id.as_deref(),
        actor.user_id,
    )
    .await?;
    // First revision written through the common path with a virtual version 0.
    let (blocking, _c, refs) = validate_full(app, access.id(), &reg, &doc).await?;
    if !blocking.is_empty() {
        return Err(AppError::Validation(blocking));
    }
    let value = doc.to_value();
    let hash = json_sha256(&value);
    let rev = repo::insert_revision(
        &mut *tx,
        NewRevision {
            id: Uuid::now_v7(),
            space_id: access.id(),
            item_id: id,
            locale: &locale,
            revision_number: 1,
            schema_versions: &schema_versions_json(&refs),
            content: &value,
            content_hash: &hash,
            author_kind: actor.kind.as_str(),
            author_id: actor.id,
            author_label: &actor.label,
            message: Some("created"),
        },
    )
    .await?;
    let rels: Vec<NewRelation> = refs
        .assets
        .iter()
        .map(|a| NewRelation {
            field: &a.path,
            target_kind: "asset",
            target_id: a.asset_id,
        })
        .chain(refs.contents.iter().map(|c| NewRelation {
            field: &c.path,
            target_kind: "content",
            target_id: c.content_id,
        }))
        .collect();
    repo::insert_relations(&mut *tx, access.id(), rev.id, id, &rels).await?;
    repo::insert_locale(&mut *tx, access.id(), id, &locale, &path, rev.id, 1)
        .await
        .map_err(|e| {
            if epiccms_persistence::is_unique_violation(&e) {
                AppError::invalid(
                    "/path",
                    "path_taken",
                    format!("path `{path}` is already used in `{locale}`"),
                )
            } else {
                e.into()
            }
        })?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "content.created",
        Some(("content", id)),
        json!({"type": def.key, "locale": locale, "path": path}),
    )
    .await?;
    outbox::emit(
        &mut *tx,
        access.id(),
        events::CONTENT_CREATED,
        json!({"contentId": id, "locale": locale, "type": def.key}),
    )
    .await?;
    tx.commit().await?;
    get(app, access, id, Some(&locale)).await
}

// ---------------------------------------------------------------- metadata

pub async fn update_meta(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: UpdateContentRequest,
) -> AppResult<ContentDto> {
    access.require(Scope::ContentWrite)?;
    let locale = resolve_locale(access, req.locale.as_deref())?;
    let item = repo::find_item(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    let mut tx = app.db.begin().await?;
    let mut changes = serde_json::Map::new();
    if req.name.is_some() || req.folder_id.is_some() {
        let name = req
            .name
            .as_deref()
            .map(str::trim)
            .unwrap_or(&item.name)
            .to_string();
        if name.is_empty() || name.chars().count() > 200 {
            return Err(AppError::invalid(
                "/name",
                "invalid_name",
                "name must be 1-200 characters",
            ));
        }
        let folder = match req.folder_id {
            Some(f) => f,
            None => item.folder_id,
        };
        if let Some(f) = folder
            && folders::find(&mut *tx, access.id(), f).await?.is_none()
        {
            return Err(AppError::invalid(
                "/folderId",
                "unknown_folder",
                "folder does not exist",
            ));
        }
        repo::update_item_meta(&mut *tx, access.id(), id, &name, folder).await?;
        changes.insert("name".into(), json!(name));
        changes.insert("folderId".into(), json!(folder));
    }
    if let Some(p) = &req.path {
        let path = normalize_path(p)
            .ok_or_else(|| AppError::invalid("/path", "invalid_path", "invalid path"))?;
        let loc = repo::lock_locale(&mut *tx, access.id(), id, &locale)
            .await?
            .ok_or_else(|| AppError::not_found("translation"))?;
        repo::set_path(&mut *tx, access.id(), id, &locale, &path)
            .await
            .map_err(|e| {
                if epiccms_persistence::is_unique_violation(&e) {
                    AppError::invalid(
                        "/path",
                        "path_taken",
                        format!("path `{path}` is already used"),
                    )
                } else {
                    e.into()
                }
            })?;
        if loc.published_revision_id.is_some() {
            spaces::bump_generation(&mut *tx, access.id()).await?;
        }
        changes.insert("path".into(), json!(path));
    }
    if let Some(ws) = &req.workflow_state {
        if crate::editorial::enabled(&mut tx, access.id()).await? {
            return Err(AppError::conflict(
                "Utilisez les transitions du circuit de validation.",
            ));
        }
        if !["draft", "ready"].contains(&ws.as_str()) {
            return Err(AppError::invalid(
                "/workflowState",
                "invalid_state",
                "workflow state must be draft or ready",
            ));
        }
        repo::set_workflow_state(&mut *tx, access.id(), id, &locale, ws).await?;
        changes.insert("workflowState".into(), json!(ws));
    }
    if let Some(archived) = req.archived {
        if archived {
            access.require(Scope::ContentDestructive)?;
            let locales = repo::list_locales(&mut *tx, access.id(), id).await?;
            if locales.iter().any(|l| l.published_revision_id.is_some()) {
                return Err(AppError::conflict(
                    "unpublish every locale before archiving this content",
                ));
            }
            let refs = repo::referencing_items(&mut *tx, access.id(), "content", id).await?;
            if let Some((other, _, _)) =
                refs.iter().find(|(o, _, published)| *o != id && *published)
            {
                return Err(AppError::conflict(format!(
                    "content is referenced by published content {other}"
                )));
            }
        }
        repo::set_archived(&mut *tx, access.id(), id, archived).await?;
        if archived {
            let cancelled = repo::remove_schedule(&mut *tx, access.id(), id, None).await?;
            changes.insert("cancelledSchedules".into(), json!(cancelled));
            outbox::emit(
                &mut *tx,
                access.id(),
                events::CONTENT_ARCHIVED,
                json!({"contentId": id}),
            )
            .await?;
        }
        changes.insert("archived".into(), json!(archived));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "content.updated",
        Some(("content", id)),
        Value::Object(changes),
    )
    .await?;
    tx.commit().await?;
    get(app, access, id, Some(&locale)).await
}

// ---------------------------------------------------------------- save revision

fn check_expected(expected: Option<i32>, loc: &LocaleRow) -> AppResult<i32> {
    let expected =
        expected.ok_or_else(|| AppError::bad("expectedVersion (or If-Match) is required"))?;
    if expected != loc.version {
        return Err(AppError::Conflict {
            message: format!(
                "version conflict: expected {expected}, current is {}",
                loc.version
            ),
            current_version: Some(loc.version),
        });
    }
    Ok(expected)
}

pub async fn save_revision(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: SaveRevisionRequest,
) -> AppResult<SaveRevisionResult> {
    save_revision_inner(app, actor, access, id, req, false, None).await
}

pub async fn save_head(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: SaveRevisionRequest,
    campaign: Option<Uuid>,
) -> AppResult<SaveRevisionResult> {
    save_revision_inner(app, actor, access, id, req, false, campaign).await
}

pub(crate) async fn locked_head(
    tx: &mut Tx<'_>,
    space: Uuid,
    item: Uuid,
    locale: &str,
    campaign: Option<Uuid>,
) -> AppResult<LocaleRow> {
    if let Some(c) = campaign {
        crate::campaigns::lock(tx, space, c, &["draft", "failed"]).await?;
    }
    let mut loc = repo::lock_locale(&mut **tx, space, item, locale)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("content has no `{locale}` translation")))?;
    if let Some(c) = campaign {
        (loc.draft_revision_id, loc.version, loc.workflow_state) =
            epiccms_persistence::campaigns::head(&mut **tx, space, c, item, locale)
                .await?
                .ok_or_else(|| AppError::not_found("campaign item"))?;
    }
    Ok(loc)
}

pub(crate) async fn save_storyblok_revision(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: SaveRevisionRequest,
) -> AppResult<SaveRevisionResult> {
    access.require(Scope::ImportWrite)?;
    save_revision_inner(app, actor, access, id, req, true, None).await
}

async fn save_revision_inner(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: SaveRevisionRequest,
    storyblok: bool,
    campaign: Option<Uuid>,
) -> AppResult<SaveRevisionResult> {
    access.require(Scope::ContentWrite)?;
    if req.operations.iter().any(|o| o.is_destructive()) {
        access.require(Scope::ContentDestructive)?;
    }
    if req.document.is_some() && !req.operations.is_empty() {
        return Err(AppError::bad(
            "provide either `document` or `operations`, not both",
        ));
    }
    if req.document.is_none() && req.operations.is_empty() {
        return Err(AppError::bad("`document` or `operations` is required"));
    }
    if req.operations.len() > 200 {
        return Err(AppError::bad("at most 200 operations per request"));
    }
    if let Some(m) = &req.message
        && m.chars().count() > 500
    {
        return Err(AppError::invalid(
            "/message",
            "too_long",
            "message is limited to 500 characters",
        ));
    }
    let locale = resolve_locale(access, req.locale.as_deref())?;
    let idem_key = req.idempotency_key.clone();
    let identity = (id, campaign, &req);
    if let Some(prev) = idempotency::lookup::<SaveRevisionResult>(
        app,
        access.id(),
        actor,
        idem_key.as_deref(),
        &identity,
    )
    .await?
    {
        return Ok(prev);
    }
    let item = repo::find_item(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    if item.archived_at.is_some() {
        return Err(AppError::conflict("archived contents cannot be edited"));
    }
    let mut tx = app.db.begin().await?;
    let loc = locked_head(&mut tx, access.id(), id, &locale, campaign).await?;
    check_expected(req.expected_version, &loc)?;
    let current_rev = repo::find_revision(&mut *tx, access.id(), loc.draft_revision_id)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    let current = Document::from_value(current_rev.content.clone()).map_err(AppError::Internal)?;
    let reg = registry(&mut *tx, access.id()).await?;
    let (next, created_blocks) = match &req.document {
        Some(d) => (d.clone(), vec![]),
        None => {
            let (d, outcome) = ops::apply(&current, &req.operations, &reg).map_err(|e| {
                AppError::Validation(vec![ValidationIssue::new(
                    format!("/operations/{}", e.index),
                    e.code.clone(),
                    e.message.clone(),
                )])
            })?;
            (d, outcome.created_blocks)
        }
    };
    if next.component != item.content_type {
        return Err(AppError::invalid(
            "/document/component",
            "immutable_type",
            "the content type cannot be changed",
        ));
    }
    let (blocking, completeness, _refs) = validate_full(app, access.id(), &reg, &next).await?;
    if !blocking.is_empty() {
        return Err(AppError::Validation(blocking));
    }
    let warnings: Vec<String> = completeness
        .iter()
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect();
    let diff = diff_documents(&current, &next);
    // A replacement document or a nested field update can also remove blocks.
    if !diff.blocks_removed.is_empty() {
        access.require(Scope::ContentDestructive)?;
    }
    let hash = json_sha256(&next.to_value());
    let changed = hash != current_rev.content_hash;
    let mut result = SaveRevisionResult {
        dry_run: req.dry_run,
        content_id: id,
        locale: locale.clone(),
        version: loc.version,
        revision_id: None,
        content_hash: hash.clone(),
        changed,
        summary: diff.summary(),
        diff,
        warnings,
        created_blocks,
        document: next.clone(),
    };
    if req.dry_run || (!changed && !storyblok) {
        tx.rollback().await?;
        return Ok(result);
    }
    if changed {
        let written = write_head(
            &mut tx,
            app,
            actor,
            access,
            id,
            &loc,
            &next,
            req.message.as_deref(),
            true,
            campaign,
        )
        .await?;
        result.version = written.revision_number;
        result.revision_id = Some(written.revision_id);
    }
    if storyblok {
        sqlx::query("UPDATE content_locales SET storyblok_revision_id=draft_revision_id WHERE space_id=$1 AND item_id=$2 AND locale=$3")
            .bind(access.id()).bind(id).bind(&locale).execute(&mut *tx).await?;
        audit::record(
            &mut *tx,
            actor,
            Some(access.id()),
            "storyblok.synced",
            Some(("content", id)),
            json!({"locale":locale,"version":result.version}),
        )
        .await?;
    }
    tx.commit().await?;
    idempotency::store(
        app,
        access.id(),
        actor,
        idem_key.as_deref(),
        &identity,
        &result,
    )
    .await?;
    Ok(result)
}

// ---------------------------------------------------------------- revisions

pub async fn revisions(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
    locale: Option<&str>,
) -> AppResult<Vec<RevisionSummaryDto>> {
    access.require(Scope::ContentRead)?;
    let locale = resolve_locale(access, locale)?;
    let loc = repo::find_locale(&app.db, access.id(), id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    Ok(repo::list_revisions(&app.db, access.id(), id, &locale, 200)
        .await?
        .into_iter()
        .map(|r| RevisionSummaryDto {
            is_draft: r.id == loc.draft_revision_id,
            is_published: Some(r.id) == loc.published_revision_id,
            id: r.id,
            revision: r.revision_number,
            content_hash: r.content_hash,
            author_kind: r.author_kind,
            author: r.author_label,
            message: r.message,
            created_at: r.created_at,
        })
        .collect())
}

pub async fn revision(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
    locale: Option<&str>,
    number: i32,
) -> AppResult<RevisionDto> {
    access.require(Scope::ContentRead)?;
    let locale = resolve_locale(access, locale)?;
    let r = repo::find_revision_by_number(&app.db, access.id(), id, &locale, number)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    Ok(RevisionDto {
        id: r.id,
        revision: r.revision_number,
        locale: r.locale,
        content_hash: r.content_hash,
        author_kind: r.author_kind,
        author: r.author_label,
        message: r.message,
        created_at: r.created_at,
        document: Document::from_value(r.content).map_err(AppError::Internal)?,
    })
}

pub async fn compare(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
    locale: Option<&str>,
    from: i32,
    to: i32,
) -> AppResult<CompareResult> {
    let a = revision(app, access, id, locale, from).await?;
    let b = revision(app, access, id, locale, to).await?;
    let diff = diff_documents(&a.document, &b.document);
    Ok(CompareResult {
        from,
        to,
        summary: diff.summary(),
        diff,
    })
}

pub async fn restore(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: RestoreRequest,
) -> AppResult<SaveRevisionResult> {
    access.require(Scope::ContentWrite)?;
    let locale = resolve_locale(access, req.locale.as_deref())?;
    let mut tx = app.db.begin().await?;
    let loc = repo::lock_locale(&mut *tx, access.id(), id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    check_expected(req.expected_version, &loc)?;
    let old = repo::find_revision_by_number(&mut *tx, access.id(), id, &locale, req.revision)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    let current = repo::find_revision(&mut *tx, access.id(), loc.draft_revision_id)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    let old_doc = Document::from_value(old.content).map_err(AppError::Internal)?;
    let cur_doc = Document::from_value(current.content).map_err(AppError::Internal)?;
    let diff = diff_documents(&cur_doc, &old_doc);
    if !diff.blocks_removed.is_empty() {
        access.require(Scope::ContentDestructive)?;
    }
    let written = write_revision(
        &mut tx,
        app,
        actor,
        access,
        id,
        &loc,
        &old_doc,
        Some(&format!("restored from revision {}", req.revision)),
        true,
    )
    .await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "content.restored",
        Some(("content", id)),
        json!({"locale": locale, "from": req.revision, "revision": written.revision_number}),
    )
    .await?;
    tx.commit().await?;
    Ok(SaveRevisionResult {
        dry_run: false,
        content_id: id,
        locale,
        version: written.revision_number,
        revision_id: Some(written.revision_id),
        content_hash: written.content_hash,
        changed: true,
        summary: diff.summary(),
        diff,
        warnings: vec![],
        created_blocks: vec![],
        document: old_doc,
    })
}

// ---------------------------------------------------------------- publication

pub mod schedules;

/// Publishes the exact revision `req.revision`. Agents (MCP) additionally need the space
/// policy to allow it and, with `approval_required`, a valid approval bound to the hash.
pub async fn publish(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: PublishRequest,
) -> AppResult<PublishResult> {
    access.require(Scope::ContentPublish)?;
    let locale = resolve_locale(access, req.locale.as_deref())?;
    if let Some(prev) = idempotency::lookup::<PublishResult>(
        app,
        access.id(),
        actor,
        req.idempotency_key.as_deref(),
        &req,
    )
    .await?
    {
        return Ok(prev);
    }
    let mut tx = app.db.begin().await?;
    let generation = publish_locked(
        app,
        &mut tx,
        actor,
        access,
        id,
        &locale,
        req.revision,
        Publication::Checked,
    )
    .await?;
    tx.commit().await?;
    app.cache.set_generation(access.id(), generation).await;
    let after = repo::find_locale(&app.db, access.id(), id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    let result = PublishResult {
        content_id: id,
        locale,
        published_version: after.published_version,
        published_at: after.published_at,
    };
    idempotency::store(
        app,
        access.id(),
        actor,
        req.idempotency_key.as_deref(),
        &req,
        &result,
    )
    .await?;
    Ok(result)
}

/// What has already been checked about the revision to publish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Publication {
    /// Review workflow and content are checked now.
    Checked,
    /// The review was checked when this exact revision was planned.
    Reviewed,
    /// This revision was already online: put back as it was.
    Restored,
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn publish_locked(
    app: &App,
    tx: &mut Tx<'_>,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    locale: &str,
    revision: i32,
    mode: Publication,
) -> AppResult<i64> {
    access.require(Scope::ContentPublish)?;
    let policy = access
        .space
        .agent_publish_policy
        .parse()
        .unwrap_or(AgentPublishPolicy::Forbidden);
    if actor.is_agent() && policy == AgentPublishPolicy::Forbidden {
        return Err(AppError::forbidden(
            "this space does not allow agents to publish; use request_publication",
        ));
    }
    let tx = &mut **tx;
    let loc = repo::lock_locale(&mut *tx, access.id(), id, locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    if loc.archived {
        return Err(AppError::conflict("archived contents cannot be published"));
    }
    let rev = repo::find_revision_by_number(&mut *tx, access.id(), id, locale, revision)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    if mode == Publication::Checked {
        crate::editorial::check_publish(tx, access.id(), &loc, rev.id).await?;
    }
    let mut approval: Option<Uuid> = None;
    if actor.is_agent() && policy == AgentPublishPolicy::ApprovalRequired {
        approval =
            workflow::find_valid_approval(&mut *tx, access.id(), rev.id, &rev.content_hash).await?;
        if approval.is_none() {
            return Err(AppError::forbidden(
                "publication requires a human approval of this exact revision",
            ));
        }
    }
    let shared = rev.content["component"] == epiccms_domain::saved::SHARED;
    if mode != Publication::Restored {
        validate_publication(app, tx, access.id(), locale, rev.content).await?;
    }
    let schedules = repo::remove_schedule(&mut *tx, access.id(), id, Some(locale)).await?;
    repo::set_published(
        &mut *tx,
        access.id(),
        id,
        locale,
        Some(rev.id),
        Some(rev.revision_number),
    )
    .await?;
    repo::insert_publication_event(
        &mut *tx,
        access.id(),
        id,
        locale,
        Some(rev.id),
        "publish",
        actor.kind.as_str(),
        actor.id,
    )
    .await?;
    let generation = spaces::bump_generation(&mut *tx, access.id()).await?;
    if let Some(a) = approval {
        workflow::decide_publication_request(&mut *tx, access.id(), a, "published", None).await?;
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "content.published",
        Some(("content", id)),
        json!({"locale": locale, "revision": rev.revision_number, "hash": rev.content_hash, "approval": approval, "clearedSchedules": schedules}),
    )
    .await?;
    outbox::emit(
        &mut *tx,
        access.id(),
        events::CONTENT_PUBLISHED,
        json!({"contentId": id, "locale": locale, "revision": rev.revision_number, "path": loc.path, "generation": generation}),
    )
    .await?;
    if shared {
        crate::saved::notify_pages(tx, access.id(), id, generation).await?;
    }
    Ok(generation)
}

pub(crate) async fn validate_publication(
    app: &App,
    db: &mut sqlx::PgConnection,
    space: Uuid,
    locale: &str,
    content: Value,
) -> AppResult<()> {
    validate_for_campaign(app, db, space, locale, content, None).await
}

pub(crate) async fn validate_for_campaign(
    app: &App,
    db: &mut sqlx::PgConnection,
    space: Uuid,
    locale: &str,
    content: Value,
    campaign: Option<Uuid>,
) -> AppResult<()> {
    let doc = Document::from_value(content).map_err(AppError::Internal)?;
    let reg = registry(&mut *db, space).await?;
    let (mut blocking, completeness, refs) = validate_full(app, space, &reg, &doc).await?;
    if let Some(site) = epiccms_persistence::spaces::site_blocks(&mut *db, space).await? {
        blocking.extend(epiccms_domain::compatibility::issues(
            &site,
            &doc.component,
            &refs,
        ));
    }
    let sources = epiccms_domain::saved::sources(&doc.fields);
    if !sources.is_empty() {
        for name in epiccms_persistence::saved::unpublished_sources(
            &mut *db, space, &sources, locale, campaign,
        )
        .await?
        {
            blocking.push(ValidationIssue::new(
                "/fields",
                "unpublished_synced_block",
                format!("Publiez d’abord le bloc synchronisé « {name} »."),
            ));
        }
    }
    blocking.extend(completeness);
    if !blocking.is_empty() {
        return Err(AppError::Validation(blocking));
    }
    Ok(())
}

pub async fn unpublish(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: LocaleRequest,
) -> AppResult<PublishResult> {
    access.require(Scope::ContentPublish)?;
    if actor.is_agent() {
        return Err(AppError::forbidden("agents cannot unpublish contents"));
    }
    let locale = resolve_locale(access, req.locale.as_deref())?;
    let mut tx = app.db.begin().await?;
    let loc = repo::lock_locale(&mut *tx, access.id(), id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    if loc.published_revision_id.is_none() {
        return Err(AppError::conflict("content is not published"));
    }
    let generation = unpublish_locked(&mut tx, actor, access, id, &locale, &loc.path).await?;
    tx.commit().await?;
    app.cache.set_generation(access.id(), generation).await;
    Ok(PublishResult {
        content_id: id,
        locale,
        published_version: None,
        published_at: None,
    })
}

/// Takes a locked translation offline. Returns the new delivery generation.
pub(crate) async fn unpublish_locked(
    tx: &mut Tx<'_>,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    locale: &str,
    path: &str,
) -> AppResult<i64> {
    let tx = &mut **tx;
    let cancelled = repo::remove_schedule(&mut *tx, access.id(), id, Some(locale)).await?;
    repo::set_published(&mut *tx, access.id(), id, locale, None, None).await?;
    repo::insert_publication_event(
        &mut *tx,
        access.id(),
        id,
        locale,
        None,
        "unpublish",
        actor.kind.as_str(),
        actor.id,
    )
    .await?;
    let generation = spaces::bump_generation(&mut *tx, access.id()).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "content.unpublished",
        Some(("content", id)),
        json!({"locale": locale, "cancelledSchedules": cancelled}),
    )
    .await?;
    outbox::emit(
        &mut *tx,
        access.id(),
        events::CONTENT_UNPUBLISHED,
        json!({"contentId": id, "locale": locale, "path": path, "generation": generation}),
    )
    .await?;
    crate::saved::notify_pages(tx, access.id(), id, generation).await?;
    Ok(generation)
}

// ---------------------------------------------------------------- translations & validation

pub async fn create_translation(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: CreateTranslationRequest,
) -> AppResult<ContentDto> {
    access.require(Scope::ContentWrite)?;
    let source = resolve_locale(access, Some(&req.source_locale))?;
    let target = resolve_locale(access, Some(&req.target_locale))?;
    if source == target {
        return Err(AppError::invalid(
            "/targetLocale",
            "same_locale",
            "target locale must differ from source",
        ));
    }
    let mut tx = app.db.begin().await?;
    let src = repo::find_locale(&mut *tx, access.id(), id, &source)
        .await?
        .ok_or_else(|| AppError::not_found("source translation"))?;
    if let Some(expected) = req.expected_source_version
        && expected != src.version
    {
        return Err(AppError::Conflict {
            message: format!(
                "source version conflict: expected {expected}, current is {}",
                src.version
            ),
            current_version: Some(src.version),
        });
    }
    if repo::find_locale(&mut *tx, access.id(), id, &target)
        .await?
        .is_some()
    {
        return Err(AppError::conflict(format!(
            "translation `{target}` already exists"
        )));
    }
    let rev = repo::find_revision(&mut *tx, access.id(), src.draft_revision_id)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    let path = match &req.path {
        Some(p) => normalize_path(p)
            .ok_or_else(|| AppError::invalid("/path", "invalid_path", "invalid path"))?,
        None => src.path.clone(),
    };
    let new_rev = repo::insert_revision(
        &mut *tx,
        NewRevision {
            id: Uuid::now_v7(),
            space_id: access.id(),
            item_id: id,
            locale: &target,
            revision_number: 1,
            schema_versions: &rev.schema_versions,
            content: &rev.content,
            content_hash: &rev.content_hash,
            author_kind: actor.kind.as_str(),
            author_id: actor.id,
            author_label: &actor.label,
            message: Some(&format!(
                "translation created from {source} revision {}",
                rev.revision_number
            )),
        },
    )
    .await?;
    let rels: Vec<(String, String, Uuid)> = sqlx::query_as(
        "SELECT source_field, target_kind, target_id FROM relations WHERE source_revision_id = $1",
    )
    .bind(rev.id)
    .fetch_all(&mut *tx)
    .await?;
    let rels: Vec<NewRelation> = rels
        .iter()
        .map(|(f, k, t)| NewRelation {
            field: f,
            target_kind: k,
            target_id: *t,
        })
        .collect();
    repo::insert_relations(&mut *tx, access.id(), new_rev.id, id, &rels).await?;
    repo::insert_locale(&mut *tx, access.id(), id, &target, &path, new_rev.id, 1)
        .await
        .map_err(|e| {
            if epiccms_persistence::is_unique_violation(&e) {
                AppError::invalid(
                    "/path",
                    "path_taken",
                    format!("path `{path}` is already used in `{target}`"),
                )
            } else {
                e.into()
            }
        })?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "content.translation_created",
        Some(("content", id)),
        json!({"source": source, "target": target}),
    )
    .await?;
    tx.commit().await?;
    get(app, access, id, Some(&target)).await
}

pub async fn validate(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
    locale: Option<&str>,
    doc: Option<Document>,
) -> AppResult<ValidationReport> {
    access.require(Scope::ContentRead)?;
    let doc = match doc {
        Some(d) => d,
        None => get(app, access, id, locale).await?.document,
    };
    let reg = registry(&app.db, access.id()).await?;
    let (blocking, completeness, refs) = validate_full(app, access.id(), &reg, &doc).await?;
    let issues: Vec<ValidationIssue> = blocking.into_iter().chain(completeness).collect();
    Ok(ValidationReport {
        valid: issues.is_empty(),
        issues,
        asset_references: refs
            .assets
            .iter()
            .map(|a| a.asset_id)
            .collect::<HashSet<_>>()
            .len(),
        content_references: refs
            .contents
            .iter()
            .map(|c| c.content_id)
            .collect::<HashSet<_>>()
            .len(),
        blocks: refs.block_count,
    })
}
