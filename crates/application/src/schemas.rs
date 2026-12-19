//! Component schemas: creation, immutable versions, compatibility and explicit migration.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::outbox::{self, events};
use crate::{App, SpaceAccess, audit};
use epiccms_domain::Document;
use epiccms_domain::auth::Scope;
use epiccms_domain::document::{SchemaLookup, default_fields};
use epiccms_domain::ops::LatestSchemas;
use epiccms_domain::schema::{ComponentKind, ComponentSchema, FieldKind, compare_schemas};
use epiccms_persistence::components as repo;
use epiccms_persistence::{contents, spaces};
use epiccms_shared_contracts::*;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use uuid::Uuid;

/// All schema versions of a space, loaded once per use case.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    pub all: HashMap<(String, i32), ComponentSchema>,
    pub latest: HashMap<String, i32>,
}

impl SchemaLookup for Registry {
    fn get(&self, key: &str, version: i32) -> Option<&ComponentSchema> {
        self.all.get(&(key.to_string(), version))
    }
}

impl LatestSchemas for Registry {
    fn latest(&self, key: &str) -> Option<&ComponentSchema> {
        let v = self.latest.get(key)?;
        self.all.get(&(key.to_string(), *v))
    }
}

pub async fn registry<'e>(db: impl sqlx::PgExecutor<'e>, space_id: Uuid) -> AppResult<Registry> {
    let mut reg = Registry::default();
    for (key, version, schema) in repo::all_schemas(db, space_id).await? {
        match serde_json::from_value::<ComponentSchema>(schema) {
            Ok(s) => {
                let e = reg.latest.entry(key.clone()).or_insert(version);
                if version > *e {
                    *e = version;
                }
                reg.all.insert((key, version), s);
            }
            Err(e) => tracing::error!(%key, version, error = %e, "stored schema cannot be parsed"),
        }
    }
    Ok(reg)
}

fn to_dto(d: repo::DefinitionRow, schema: ComponentSchema) -> ComponentDto {
    ComponentDto {
        id: d.id,
        key: d.key,
        name: d.name,
        description: d.description,
        kind: d.kind,
        latest_version: d.latest_version,
        schema,
        updated_at: d.updated_at,
        category: d.category,
        icon: d.icon,
        tags: d.tags,
    }
}

pub async fn list(app: &App, access: &SpaceAccess) -> AppResult<Vec<ComponentDto>> {
    access.require(Scope::SchemasRead)?;
    let reg = registry(&app.db, access.id()).await?;
    let defs = repo::list_definitions(&app.db, access.id()).await?;
    Ok(defs
        .into_iter()
        .filter_map(|d| {
            let s = reg.all.get(&(d.key.clone(), d.latest_version))?.clone();
            Some(to_dto(d, s))
        })
        .collect())
}

/// TypeScript declarations for the latest version of every component of the space.
pub async fn typescript(app: &App, access: &SpaceAccess) -> AppResult<String> {
    access.require(Scope::SchemasRead)?;
    let reg = registry(&app.db, access.id()).await?;
    let latest: Vec<ComponentSchema> = reg
        .latest
        .iter()
        .filter_map(|(key, version)| reg.all.get(&(key.clone(), *version)).cloned())
        .collect();
    Ok(epiccms_domain::typescript::generate(
        &access.space.slug,
        &latest,
    ))
}

async fn find_def(
    app: &App,
    access: &SpaceAccess,
    key_or_id: &str,
) -> AppResult<repo::DefinitionRow> {
    let def = match Uuid::parse_str(key_or_id) {
        Ok(id) => repo::find_definition(&app.db, access.id(), id).await?,
        Err(_) => repo::find_definition_by_key(&app.db, access.id(), key_or_id).await?,
    };
    def.ok_or_else(|| AppError::not_found("component"))
}

pub async fn get(app: &App, access: &SpaceAccess, key_or_id: &str) -> AppResult<ComponentDto> {
    access.require(Scope::SchemasRead)?;
    let def = find_def(app, access, key_or_id).await?;
    let versions = repo::list_versions(&app.db, access.id(), def.id).await?;
    let latest = versions
        .iter()
        .find(|v| v.version == def.latest_version)
        .ok_or_else(|| AppError::not_found("component version"))?;
    let schema: ComponentSchema = serde_json::from_value(latest.schema.clone())
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(to_dto(def, schema))
}

pub async fn versions(
    app: &App,
    access: &SpaceAccess,
    key_or_id: &str,
) -> AppResult<Vec<ComponentVersionDto>> {
    access.require(Scope::SchemasRead)?;
    let def = find_def(app, access, key_or_id).await?;
    Ok(repo::list_versions(&app.db, access.id(), def.id)
        .await?
        .into_iter()
        .filter_map(|v| {
            Some(ComponentVersionDto {
                version: v.version,
                schema: serde_json::from_value(v.schema).ok()?,
                created_at: v.created_at,
            })
        })
        .collect())
}

/// Checks that `blocks` fields only reference existing nested components.
pub(crate) fn check_dependencies(schema: &ComponentSchema, reg: &Registry) -> AppResult<()> {
    let mut issues = Vec::new();
    for key in schema.referenced_components() {
        if key == schema.key && schema.kind == ComponentKind::Nested {
            continue; // recursive nesting is allowed (bounded by MAX_DEPTH)
        }
        match reg.latest(&key) {
            Some(s) if s.kind == ComponentKind::Nested => {}
            Some(_) => issues.push(ValidationIssue::new(
                "/fields",
                "invalid_block",
                format!("`{key}` is not a nested component"),
            )),
            None => issues.push(ValidationIssue::new(
                "/fields",
                "unknown_component",
                format!("component `{key}` does not exist"),
            )),
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(issues))
    }
}

pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateComponentRequest,
) -> AppResult<ComponentDto> {
    access.require(Scope::SchemasWrite)?;
    let org = req
        .organization
        .normalized()
        .map_err(AppError::Validation)?;
    let mut schema = req.schema;
    schema.version = 1;
    let issues = schema.validate();
    if !issues.is_empty() {
        return Err(AppError::Validation(issues));
    }
    let reg = registry(&app.db, access.id()).await?;
    if reg.latest.contains_key(&schema.key) {
        return Err(AppError::conflict(format!(
            "component `{}` already exists",
            schema.key
        )));
    }
    check_dependencies(&schema, &reg)?;
    let value = serde_json::to_value(&schema).map_err(|e| AppError::Internal(e.to_string()))?;
    let mut tx = app.db.begin().await?;
    let def = repo::insert_definition(
        &mut *tx,
        access.id(),
        &repo::NewDefinition {
            id: Uuid::now_v7(),
            key: &schema.key,
            name: &schema.name,
            description: schema.description.as_deref(),
            kind: schema.kind.as_str(),
            org: repo::Organization {
                category: org.category.as_deref(),
                icon: org.icon.as_deref(),
                tags: &org.tags,
            },
        },
    )
    .await
    .map_err(|e| {
        if epiccms_persistence::is_unique_violation(&e) {
            AppError::conflict(format!("component `{}` already exists", schema.key))
        } else {
            e.into()
        }
    })?;
    repo::insert_version(&mut *tx, access.id(), def.id, 1, &value, actor.user_id).await?;
    repo::set_latest(
        &mut *tx,
        access.id(),
        def.id,
        1,
        &schema.name,
        schema.description.as_deref(),
    )
    .await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "component.created",
        Some(("component", def.id)),
        json!({"key": schema.key, "version": 1}),
    )
    .await?;
    outbox::emit(
        &mut *tx,
        access.id(),
        events::COMPONENT_CHANGED,
        json!({"key": schema.key, "version": 1}),
    )
    .await?;
    tx.commit().await?;
    let def = repo::find_definition(&app.db, access.id(), def.id)
        .await?
        .ok_or_else(|| AppError::not_found("component"))?;
    Ok(to_dto(def, schema))
}

/// Moves a component to a folder and sets its icon and tags. No new schema version.
pub async fn organize(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    key_or_id: &str,
    req: OrganizeComponentRequest,
) -> AppResult<ComponentDto> {
    access.require(Scope::SchemasWrite)?;
    let org = req.normalized().map_err(AppError::Validation)?;
    let def = find_def(app, access, key_or_id).await?;
    let mut tx = app.db.begin().await?;
    repo::set_organization(
        &mut *tx,
        access.id(),
        def.id,
        &repo::Organization {
            category: org.category.as_deref(),
            icon: org.icon.as_deref(),
            tags: &org.tags,
        },
    )
    .await?
    .ok_or_else(|| AppError::not_found("component"))?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "component.organized",
        Some(("component", def.id)),
        json!({"key": def.key, "category": org.category, "icon": org.icon, "tags": org.tags}),
    )
    .await?;
    tx.commit().await?;
    get(app, access, &def.id.to_string()).await
}

pub async fn new_version(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    key_or_id: &str,
    req: NewVersionRequest,
) -> AppResult<NewVersionResult> {
    access.require(Scope::SchemasWrite)?;
    let def = find_def(app, access, key_or_id).await?;
    let mut schema = req.schema;
    if schema.key != def.key {
        return Err(AppError::invalid(
            "/schema/key",
            "immutable_key",
            "the component key cannot be changed",
        ));
    }
    if schema.kind.as_str() != def.kind {
        return Err(AppError::invalid(
            "/schema/kind",
            "immutable_kind",
            "the component kind cannot be changed",
        ));
    }
    let issues = schema.validate();
    if !issues.is_empty() {
        return Err(AppError::Validation(issues));
    }
    let reg = registry(&app.db, access.id()).await?;
    check_dependencies(&schema, &reg)?;
    let current = reg
        .get(&def.key, def.latest_version)
        .cloned()
        .ok_or_else(|| AppError::not_found("component version"))?;
    let changes = compare_schemas(&current, &schema);
    let compatible = changes.iter().all(|c| c.compatible);
    let affected = repo::count_usage(&app.db, access.id(), &def.key).await?;
    schema.version = current.version;
    let unchanged = changes.is_empty()
        && schema.name == current.name
        && schema.description == current.description
        && schema.fields == current.fields
        && schema.preview_field == current.preview_field;
    if req.dry_run || unchanged {
        return Ok(NewVersionResult {
            dry_run: req.dry_run,
            version: None,
            compatible,
            changes,
            affected_contents: affected,
        });
    }
    let mut tx = app.db.begin().await?;
    let locked = repo::lock_definition(&mut *tx, access.id(), def.id)
        .await?
        .ok_or_else(|| AppError::not_found("component"))?;
    let next = locked.latest_version + 1;
    schema.version = next;
    let value = serde_json::to_value(&schema).map_err(|e| AppError::Internal(e.to_string()))?;
    repo::insert_version(&mut *tx, access.id(), def.id, next, &value, actor.user_id).await?;
    repo::set_latest(
        &mut *tx,
        access.id(),
        def.id,
        next,
        &schema.name,
        schema.description.as_deref(),
    )
    .await?;
    spaces::bump_generation(&mut *tx, access.id()).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "component.versioned",
        Some(("component", def.id)),
        json!({"key": def.key, "version": next, "compatible": compatible, "changes": changes.len()}),
    )
    .await?;
    outbox::emit(
        &mut *tx,
        access.id(),
        events::COMPONENT_CHANGED,
        json!({"key": def.key, "version": next}),
    )
    .await?;
    tx.commit().await?;
    Ok(NewVersionResult {
        dry_run: false,
        version: Some(next),
        compatible,
        changes,
        affected_contents: affected,
    })
}

/// Upgrades the values of one component instance from `old` to `new` schema.
/// Returns the list of dropped fields.
fn upgrade_fields(
    old: &ComponentSchema,
    new: &ComponentSchema,
    fields: &mut Map<String, Value>,
) -> Vec<String> {
    let mut dropped = Vec::new();
    let keys: Vec<String> = fields.keys().cloned().collect();
    for k in keys {
        let keep = match (old.field(&k), new.field(&k)) {
            (_, None) => false,
            (Some(o), Some(n)) => o.kind.type_name() == n.kind.type_name(),
            (None, Some(_)) => true,
        };
        if !keep {
            fields.remove(&k);
            dropped.push(k);
        }
    }
    for (k, v) in default_fields(new) {
        fields.entry(k).or_insert(v);
    }
    // values of selects whose option disappeared
    for f in &new.fields {
        if let FieldKind::Select { options } = &f.kind
            && let Some(Value::String(s)) = fields.get(&f.key)
            && !options.contains(s)
        {
            fields.remove(&f.key);
            dropped.push(f.key.clone());
        }
    }
    dropped
}

fn upgrade_value(
    v: &mut Value,
    key: &str,
    old: &ComponentSchema,
    new: &ComponentSchema,
    count: &mut usize,
    dropped: &mut Vec<String>,
) {
    match v {
        Value::Array(arr) => arr
            .iter_mut()
            .for_each(|x| upgrade_value(x, key, old, new, count, dropped)),
        Value::Object(o) => {
            let is_target = o.get("component").and_then(Value::as_str) == Some(key)
                && o.get("schemaVersion").and_then(Value::as_i64) == Some(old.version as i64)
                && o.contains_key("id");
            if is_target {
                if let Some(Value::Object(fields)) = o.get_mut("fields") {
                    dropped.extend(upgrade_fields(old, new, fields));
                }
                o.insert("schemaVersion".into(), json!(new.version));
                *count += 1;
            }
            o.values_mut()
                .for_each(|x| upgrade_value(x, key, old, new, count, dropped));
        }
        _ => {}
    }
}

/// Explicit, idempotent content migration from one schema version to another.
pub async fn migrate(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    key_or_id: &str,
    req: MigrateComponentRequest,
) -> AppResult<MigrationReport> {
    access.require(Scope::SchemasWrite)?;
    access.require(Scope::ContentWrite)?;
    let def = find_def(app, access, key_or_id).await?;
    let reg = registry(&app.db, access.id()).await?;
    let old = reg
        .get(&def.key, req.from_version)
        .cloned()
        .ok_or_else(|| AppError::not_found("source version"))?;
    let new = reg
        .get(&def.key, req.to_version)
        .cloned()
        .ok_or_else(|| AppError::not_found("target version"))?;
    if req.from_version >= req.to_version {
        return Err(AppError::invalid(
            "/toVersion",
            "invalid_range",
            "target version must be greater than source version",
        ));
    }
    let changes = compare_schemas(&old, &new);
    if !req.accept_data_loss && changes.iter().any(|c| !c.compatible) {
        return Err(AppError::conflict(
            "the migration contains incompatible changes; set acceptDataLoss after reviewing the dry-run",
        ));
    }
    let candidates: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT cl.item_id, cl.locale FROM content_locales cl JOIN content_revisions r ON r.id = cl.draft_revision_id
         WHERE cl.space_id = $1 AND NOT cl.archived AND r.schema_versions -> $2 @> to_jsonb($3::int)",
    )
    .bind(access.id())
    .bind(&def.key)
    .bind(req.from_version)
    .fetch_all(&app.db)
    .await?;
    let mut report = MigrationReport {
        dry_run: req.dry_run,
        from_version: req.from_version,
        to_version: req.to_version,
        changes,
        migrated: vec![],
        skipped: vec![],
        failed: vec![],
    };
    let migration_id = if req.dry_run {
        None
    } else {
        Some(
            repo::insert_migration(
                &app.db,
                access.id(),
                def.id,
                req.from_version,
                req.to_version,
                actor.user_id,
            )
            .await?,
        )
    };
    for (item_id, locale) in candidates {
        let mut tx = app.db.begin().await?;
        let Some(loc) = contents::lock_locale(&mut *tx, access.id(), item_id, &locale).await?
        else {
            continue;
        };
        let rev = contents::find_revision(&mut *tx, access.id(), loc.draft_revision_id)
            .await?
            .ok_or_else(|| AppError::not_found("revision"))?;
        let mut value = rev.content.clone();
        let mut count = 0;
        let mut dropped = Vec::new();
        if value.get("component").and_then(Value::as_str) == Some(def.key.as_str())
            && value.get("schemaVersion").and_then(Value::as_i64) == Some(req.from_version as i64)
        {
            if let Some(Value::Object(fields)) = value.get_mut("fields") {
                dropped.extend(upgrade_fields(&old, &new, fields));
            }
            value["schemaVersion"] = json!(req.to_version);
            count += 1;
        }
        if let Some(fields) = value.get_mut("fields") {
            upgrade_value(fields, &def.key, &old, &new, &mut count, &mut dropped);
        }
        let entry = |rev: Option<i32>, msg: Option<String>| MigratedContent {
            content_id: item_id,
            locale: locale.clone(),
            blocks: count,
            new_revision: rev,
            message: msg,
        };
        if count == 0 {
            report
                .skipped
                .push(entry(None, Some("already migrated".into())));
            continue;
        }
        let doc = match Document::from_value(value) {
            Ok(d) => d,
            Err(e) => {
                report.failed.push(entry(None, Some(e)));
                continue;
            }
        };
        let msg = if dropped.is_empty() {
            None
        } else {
            Some(format!("dropped: {}", dropped.join(", ")))
        };
        if req.dry_run {
            report.migrated.push(entry(None, msg));
            continue;
        }
        match crate::contents::write_revision(
            &mut tx,
            app,
            actor,
            access,
            item_id,
            &loc,
            &doc,
            Some(&format!(
                "schema migration {} v{} -> v{}",
                def.key, req.from_version, req.to_version
            )),
            false,
        )
        .await
        {
            Ok(written) => {
                tx.commit().await?;
                report
                    .migrated
                    .push(entry(Some(written.revision_number), msg));
            }
            Err(e) => report.failed.push(entry(None, Some(e.to_string()))),
        }
    }
    if let Some(id) = migration_id {
        let status = if report.failed.is_empty() {
            "completed"
        } else {
            "failed"
        };
        repo::finish_migration(
            &app.db,
            id,
            status,
            &serde_json::to_value(&report).unwrap_or_default(),
        )
        .await?;
        audit::record(
            &app.db,
            actor,
            Some(access.id()),
            "component.migrated",
            Some(("component", def.id)),
            json!({"from": req.from_version, "to": req.to_version, "migrated": report.migrated.len(), "failed": report.failed.len()}),
        )
        .await?;
    }
    Ok(report)
}
