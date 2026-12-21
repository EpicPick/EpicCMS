//! Project creation from an existing space. Only copy explicitly allowed settings.
use crate::error::{AppError, AppResult};
use crate::{App, SpaceAccess, actor::Actor, audit, editorial, exchange, spaces, templates};
use epiccms_domain::{
    Document,
    auth::{Role, Scope},
};
use epiccms_persistence as db;
use epiccms_shared_contracts::*;
use serde_json::json;

const STARTERS: &[(&str, &str, &[&str])] = &[
    (
        "vitrine",
        "Site vitrine",
        &["accueil", "services", "a-propos", "contact"],
    ),
    (
        "offre",
        "Offre commerciale",
        &["campagne", "tarifs", "contact"],
    ),
    ("blog", "Blog", &["article-blog", "a-propos", "contact"]),
];

fn require_admin(actor: &Actor) -> AppResult<()> {
    if !actor.is_instance_admin || actor.token.is_some() {
        return Err(AppError::forbidden(
            "only instance administrators can start projects",
        ));
    }
    Ok(())
}

fn starter() -> AppResult<&'static crate::kits::Kit> {
    crate::kits::all()
        .iter()
        .find(|k| k.key == "starter")
        .ok_or_else(|| AppError::not_found("kit"))
}

pub fn catalog(actor: &Actor) -> AppResult<Vec<ProjectTemplate>> {
    require_admin(actor)?;
    let kit = starter()?;
    STARTERS
        .iter()
        .map(|&(key, name, keys)| {
            let pages = keys
                .iter()
                .map(|key| {
                    let t = kit
                        .templates
                        .iter()
                        .find(|t| t.key == *key)
                        .ok_or_else(|| AppError::not_found("kit template"))?;
                    Ok(PageSample {
                        key: t.key.clone(),
                        name: t.name.clone(),
                        fields: json!(t.fields),
                    })
                })
                .collect::<AppResult<Vec<_>>>()?;
            Ok(ProjectTemplate {
                key: key.into(),
                name: name.into(),
                pages,
            })
        })
        .collect()
}

pub async fn start(
    app: &App,
    actor: &Actor,
    key: &str,
    req: CreateSpaceRequest,
) -> AppResult<SpaceDto> {
    require_admin(actor)?;
    let (_, _, keys) = STARTERS
        .iter()
        .find(|(k, _, _)| *k == key)
        .ok_or_else(|| AppError::not_found("project template"))?;
    let kit = starter()?;
    let space = spaces::create(app, actor, req).await?;
    let dest = app.access(actor, &space.slug).await?;
    crate::kits::install(app, actor, &dest, &kit.key).await?;
    for (i, key) in keys.iter().enumerate() {
        let t = kit
            .templates
            .iter()
            .find(|t| t.key == *key)
            .ok_or_else(|| AppError::not_found("kit template"))?;
        crate::contents::create(
            app,
            actor,
            &dest,
            CreateContentRequest {
                name: t.name.clone(),
                content_type: t.content_type.clone(),
                template: Some(t.key.clone()),
                path: Some(if i == 0 && t.content_type == "page" {
                    "/".into()
                } else {
                    format!("/{key}")
                }),
                ..Default::default()
            },
        )
        .await?;
    }
    audit::record(
        &app.db,
        actor,
        Some(space.id),
        "space.started",
        Some(("space", space.id)),
        json!({"starter":key,"pages":keys}),
    )
    .await?;
    Ok(space)
}

pub async fn mark(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    enabled: bool,
) -> AppResult<SpaceDto> {
    access.require(Scope::SettingsWrite)?;
    if actor.token.is_some() || !matches!(access.role, Some(Role::Owner | Role::Admin)) {
        return Err(AppError::forbidden(
            "only owners and administrators can mark space templates",
        ));
    }
    let mut tx = app.db.begin().await?;
    db::templates::set_space_template(&mut *tx, access.id(), enabled).await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "space.template",
        Some(("space", access.id())),
        json!({"isTemplate":enabled}),
    )
    .await?;
    tx.commit().await?;
    app.spaces_cache.invalidate();
    let mut result = spaces::to_dto(access);
    result.is_template = enabled;
    Ok(result)
}

pub async fn duplicate(
    app: &App,
    actor: &Actor,
    source: &SpaceAccess,
    req: DuplicateSpaceRequest,
) -> AppResult<DuplicateSpaceResult> {
    require_admin(actor)?;
    let s = &source.space;
    let org = db::spaces::find_org(&app.db, s.organization_id)
        .await?
        .ok_or_else(|| AppError::not_found("organization"))?;
    let zip = exchange::export_zip_with(
        app,
        actor,
        source,
        req.include_contents,
        req.include_contents,
    )
    .await?;
    let originals = templates::list(app, source).await?;
    let saved = crate::saved::list(app, source, None).await?;
    let mut workflow = editorial::get(app, source).await?;
    let created = spaces::create(
        app,
        actor,
        CreateSpaceRequest {
            organization: org.slug,
            name: req.name,
            slug: req.slug,
            locales: s.locales.clone(),
            default_locale: Some(s.default_locale.clone()),
            preview_url: None,
        },
    )
    .await?;
    let space = spaces::update(
        app,
        actor,
        &created.slug,
        UpdateSpaceRequest {
            guidelines: Some(s.guidelines.clone()),
            agent_publish_policy: Some(s.agent_publish_policy.clone()),
            locale_fallbacks: Some(spaces::to_dto(source).locale_fallbacks),
            ..Default::default()
        },
    )
    .await?;
    let dest = app.access(actor, &space.slug).await?;
    if !workflow.steps.is_empty() {
        workflow.version = editorial::get(app, &dest).await?.version;
        editorial::configure(app, actor, &dest, workflow).await?;
    }
    let report = exchange::import_archive(app, actor, &dest, &zip, false, true).await?;
    if let Some(reason) = report.errors.first().or(report.conflicts.first()) {
        return Err(AppError::conflict(format!(
            "Copie partielle dans {} : {reason}",
            space.slug
        )));
    }
    let mut copied = 0;
    let mut skipped = Vec::new();
    for t in originals {
        let mut value = t.document.to_value();
        exchange::rewrite_ids(&mut value, &report.id_map);
        let document = Document::from_value(value).map_err(AppError::Internal)?;
        match templates::create(
            app,
            actor,
            &dest,
            CreateTemplateRequest {
                key: Some(t.key.clone()),
                name: t.name,
                description: t.description,
                category: t.category,
                document: Some(document),
                from: None,
            },
        )
        .await
        {
            Ok(_) => copied += 1,
            Err(AppError::Validation(_)) => skipped.push(t.key),
            Err(e) => return Err(e),
        }
    }
    // synchronised blocks are contents: copied with them, or not at all
    let mut saved_blocks = 0;
    for b in saved.into_iter().filter(|b| b.mode != SavedMode::Synced) {
        let mut blocks = json!(b.blocks);
        exchange::rewrite_ids(&mut blocks, &report.id_map);
        let req = CreateSavedBlockRequest {
            name: b.name.clone(),
            mode: b.mode,
            blocks: blocks.as_array().cloned().unwrap_or_default(),
            locale: None,
        };
        match crate::saved::create(app, actor, &dest, req).await {
            Ok(_) => saved_blocks += 1,
            Err(AppError::Validation(_)) => skipped.push(b.name),
            Err(e) => return Err(e),
        }
    }
    audit::record(
        &app.db,
        actor,
        Some(space.id),
        "space.duplicated",
        Some(("space", space.id)),
        json!({"source":s.id,"includeContents":req.include_contents,"skippedTemplates":skipped}),
    )
    .await?;
    Ok(DuplicateSpaceResult {
        space,
        components: report.components_created.len(),
        templates: copied,
        saved_blocks,
        contents: report.contents_created,
        assets: report.id_map.len().saturating_sub(report.contents_created),
    })
}
