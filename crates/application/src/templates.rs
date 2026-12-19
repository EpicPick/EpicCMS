//! Page templates: pre-filled documents (sections and texts) to start a content from.
//! Saved from an existing page, provided by a kit, or used by Epic. Creating a content
//! from a template copies its document with fresh block ids (`contents::create`).
use crate::actor::Actor;
use crate::agent::build_document;
use crate::contents::{resolve_locale, validate_full};
use crate::error::{AppError, AppResult};
use crate::schemas::registry;
use crate::{App, SpaceAccess, audit};
use epiccms_domain::Document;
use epiccms_domain::auth::Scope;
use epiccms_domain::ops::LatestSchemas;
use epiccms_domain::schema::FieldKind;
use epiccms_domain::templates::{key_from, valid_key};
use epiccms_persistence::contents as content_repo;
use epiccms_persistence::templates::{self as repo, NewTemplate, TemplateRow};
use epiccms_shared_contracts::*;
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const MAX_TEMPLATES: usize = 200;

pub(crate) fn sections(reg: &crate::schemas::Registry, doc: &Document) -> Vec<String> {
    let Some(schema) =
        epiccms_domain::document::SchemaLookup::get(reg, &doc.component, doc.schema_version)
    else {
        return vec![];
    };
    schema
        .fields
        .iter()
        .filter(|f| matches!(f.kind, FieldKind::Blocks { .. }))
        .flat_map(|f| {
            doc.fields
                .get(&f.key)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|b| {
            let key = b.get("component")?.as_str()?.to_string();
            Some(reg.latest(&key).map(|s| s.name.clone()).unwrap_or(key))
        })
        .collect()
}

fn to_dto(reg: &crate::schemas::Registry, r: TemplateRow) -> AppResult<TemplateDto> {
    let document = Document::from_value(r.document).map_err(AppError::Internal)?;
    Ok(TemplateDto {
        id: r.id,
        sections: sections(reg, &document),
        key: r.key,
        name: r.name,
        description: r.description,
        category: r.category,
        content_type: r.content_type,
        document,
        updated_at: r.updated_at,
    })
}

pub async fn list(app: &App, access: &SpaceAccess) -> AppResult<Vec<TemplateDto>> {
    access.require(Scope::ContentRead)?;
    let reg = registry(&app.db, access.id()).await?;
    repo::list(&app.db, access.id())
        .await?
        .into_iter()
        .map(|r| to_dto(&reg, r))
        .collect()
}

/// Inserts a validated template (shared by the API and kits).
#[allow(clippy::too_many_arguments)]
async fn insert(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    key: &str,
    name: &str,
    description: Option<&str>,
    category: Option<&str>,
    doc: &Document,
) -> AppResult<TemplateDto> {
    let reg = registry(&app.db, access.id()).await?;
    reg.latest(&doc.component)
        .filter(|s| s.kind.is_content_type())
        .ok_or_else(|| {
            AppError::invalid(
                "/document/component",
                "unknown_component",
                "not a content type of this space",
            )
        })?;
    let (blocking, _, _) = validate_full(app, access.id(), &reg, doc).await?;
    if !blocking.is_empty() {
        return Err(AppError::Validation(blocking));
    }
    let mut tx = app.db.begin().await?;
    if repo::count_for_insert(&mut tx, access.id()).await? >= MAX_TEMPLATES as i64 {
        return Err(AppError::invalid(
            "/",
            "too_many_templates",
            format!("at most {MAX_TEMPLATES} templates per space"),
        ));
    }
    let value = doc.to_value();
    let row = repo::insert(
        &mut *tx,
        access.id(),
        &NewTemplate {
            id: Uuid::now_v7(),
            key,
            name,
            description,
            category,
            content_type: &doc.component,
            document: &value,
            created_by: actor.user_id,
        },
    )
    .await
    .map_err(|e| {
        if epiccms_persistence::is_unique_violation(&e) {
            AppError::conflict(format!("a template `{key}` already exists"))
        } else {
            e.into()
        }
    })?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "template.created",
        Some(("template", row.id)),
        json!({"key": key, "contentType": doc.component}),
    )
    .await?;
    tx.commit().await?;
    to_dto(&reg, row)
}

pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateTemplateRequest,
) -> AppResult<TemplateDto> {
    access.require(Scope::ContentWrite)?;
    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-120 characters",
        ));
    }
    let key = match req.key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) if valid_key(k) => k.to_string(),
        Some(_) => {
            return Err(AppError::invalid(
                "/key",
                "invalid_key",
                "key must match [a-z][a-z0-9_-]{0,63}",
            ));
        }
        None => key_from(&name),
    };
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());
    if description.is_some_and(|d| d.chars().count() > 500) {
        return Err(AppError::invalid(
            "/description",
            "too_long",
            "description is limited to 500 characters",
        ));
    }
    let category = req
        .category
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty());
    if category.is_some_and(|c| c.chars().count() > 60) {
        return Err(AppError::invalid(
            "/category",
            "too_long",
            "category is limited to 60 characters",
        ));
    }
    let doc = match (req.from, req.document) {
        (Some(src), None) => {
            access.require(Scope::ContentRead)?;
            let locale = resolve_locale(access, src.locale.as_deref())?;
            let loc = content_repo::list_locales(&app.db, access.id(), src.content_id)
                .await?
                .into_iter()
                .find(|l| l.locale == locale)
                .ok_or_else(|| AppError::not_found("content"))?;
            let rev = content_repo::find_revision(&app.db, access.id(), loc.draft_revision_id)
                .await?
                .ok_or_else(|| AppError::not_found("revision"))?;
            Document::from_value(rev.content).map_err(AppError::Internal)?
        }
        (None, Some(d)) => d,
        _ => return Err(AppError::bad("give either `from` or `document`")),
    };
    insert(app, actor, access, &key, &name, description, category, &doc).await
}

/// A template described as `{component, fields}` blocks (kits).
pub(crate) async fn insert_described(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    t: &KitTemplate,
) -> AppResult<TemplateDto> {
    let reg = registry(&app.db, access.id()).await?;
    let schema = reg
        .latest(&t.content_type)
        .ok_or_else(|| {
            AppError::invalid(
                "/templates",
                "unknown_component",
                format!("`{}` is missing", t.content_type),
            )
        })?
        .clone();
    // Older article schemas only have the rich text body.
    let mut fields = t.fields.clone();
    if schema.field("sections").is_none() {
        fields.remove("sections");
    }
    let (doc, _) = build_document(&reg, &schema, &t.name, fields, None)?;
    insert(
        app,
        actor,
        access,
        &t.key,
        &t.name,
        t.description.as_deref(),
        t.category.as_deref(),
        &doc,
    )
    .await
}

/// A page template shipped in a kit.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitTemplate {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    pub content_type: String,
    #[serde(default)]
    pub fields: Map<String, Value>,
}

pub async fn delete(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    key_or_id: &str,
) -> AppResult<()> {
    access.require(Scope::ContentWrite)?;
    let row = repo::find(&app.db, access.id(), key_or_id)
        .await?
        .ok_or_else(|| AppError::not_found("template"))?;
    let mut tx = app.db.begin().await?;
    if !repo::delete(&mut *tx, access.id(), row.id).await? {
        return Err(AppError::not_found("template"));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "template.deleted",
        Some(("template", row.id)),
        json!({"key": row.key}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
