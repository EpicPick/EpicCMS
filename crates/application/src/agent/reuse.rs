//! Reusable blocks and campaigns proposed by Epic. Like every proposal they are only
//! staged. A campaign is prepared, never scheduled: putting it online is a person's act.
use super::*;
use crate::saved;
use epiccms_domain::saved::{SHARED, SYNCED};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedBlockInput {
    pub name: String,
    pub mode: SavedMode,
    /// Described blocks, as in a page.
    pub blocks: Vec<Value>,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignInput {
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    pub starts_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub ends_at: Option<OffsetDateTime>,
    pub contents: Vec<CampaignContent>,
}

/// An existing content, or a page proposed in the same plan (by path).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignContent {
    #[serde(default)]
    pub content_id: Option<Uuid>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub locale: Option<String>,
}

/// A content of a staged campaign, found again when the plan is applied.
#[derive(Debug, Clone)]
pub(super) struct Target {
    pub content: Result<Uuid, String>,
    pub locale: String,
    pub label: String,
}

/// Synchronised blocks staged in this session: id -> document of their source.
pub(super) fn staged_sources(app: &App, session: Uuid) -> HashMap<Uuid, Value> {
    app.agent
        .staged(session)
        .into_iter()
        .filter_map(|a| match a {
            Staged::SavedBlock {
                id,
                mode: SavedMode::Synced,
                blocks,
                ..
            } => Some((id, json!({"fields":{"body":blocks}}))),
            _ => None,
        })
        .collect()
}

/// Adds the two components of synchronised blocks when a staged one will install them.
pub(super) fn with_synced_components(reg: &mut Registry) {
    for key in [SHARED, SYNCED] {
        if reg.latest.contains_key(key) {
            continue;
        }
        if let Some(c) = crate::kits::all()
            .iter()
            .flat_map(|k| &k.components)
            .find(|c| c.schema.key == key)
        {
            let mut schema = c.schema.clone();
            schema.version = 1;
            reg.latest.insert(key.into(), 1);
            reg.all.insert((key.into(), 1), schema);
        }
    }
}

pub async fn stage_saved_block(
    app: &App,
    session: Uuid,
    input: SavedBlockInput,
) -> AppResult<Value> {
    let (_, access) = session_access(app, session).await?;
    access.require(Scope::ContentWrite)?;
    let locale = resolve_locale(&access, input.locale.as_deref())?;
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(issues(
            "invalid_name",
            "/name",
            "name must be 1-120 characters",
        ));
    }
    let synced = input.mode == SavedMode::Synced;
    if input.blocks.is_empty() || synced && input.blocks.len() != 1 {
        return Err(issues(
            "invalid_count",
            "/blocks",
            "give at least one block, and exactly one for a synced block",
        ));
    }
    let reg = staged_registry(app, session, &access).await?;
    if synced && !reg.latest.contains_key(SYNCED) && !access.can(Scope::SchemasWrite) {
        return Err(AppError::conflict(
            "synchronised blocks are not enabled yet: someone allowed to change components must create the first one",
        ));
    }
    let (mut operations, mut names) = (vec![], vec![]);
    block_ops(
        &reg,
        None,
        "blocks",
        &Value::Array(input.blocks),
        "/blocks",
        &mut operations,
        &mut names,
    )?;
    let holder = Document {
        component: "saved_blocks".into(),
        schema_version: 1,
        fields: Map::new(),
        seo: None,
    };
    let (holder, _) = ops::apply(&holder, &operations, &reg).map_err(op_error)?;
    let blocks = holder.fields["blocks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    saved::check(app, &access, &reg, &blocks).await?;
    let id = Uuid::now_v7();
    let index = app.agent.push(
        session,
        Staged::SavedBlock {
            id,
            name: name.clone(),
            mode: input.mode,
            blocks,
            names,
            locale,
        },
        None,
    )?;
    let mut out = json!({
        "staged": true, "action": index + 1, "name": name,
        "note": "Staged only: the user must apply the plan. Nothing is saved yet.",
    });
    if synced {
        out["use"] = json!({"component": SYNCED, "fields": {"source": {"contentId": id}}});
    }
    Ok(out)
}

pub async fn stage_campaign(app: &App, session: Uuid, input: CampaignInput) -> AppResult<Value> {
    let (_, access) = session_access(app, session).await?;
    access.require(Scope::ContentWrite)?;
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(issues(
            "invalid_name",
            "/name",
            "name must be 1-120 characters",
        ));
    }
    if input.ends_at.is_some_and(|e| e <= input.starts_at) {
        return Err(issues(
            "invalid_period",
            "/ends_at",
            "the end must be after the start",
        ));
    }
    let staged = app.agent.staged(session);
    if staged.iter().any(|a| matches!(a, Staged::Campaign { .. })) {
        return Err(AppError::conflict(
            "a campaign is already staged in this plan",
        ));
    }
    let mut targets: Vec<Target> = vec![];
    // synchronised blocks of the plan go online with the pages that show them
    for a in &staged {
        if let Staged::SavedBlock {
            id,
            name,
            mode: SavedMode::Synced,
            locale,
            ..
        } = a
        {
            targets.push(Target {
                content: Ok(*id),
                locale: locale.clone(),
                label: format!("Bloc synchronisé « {name} »"),
            });
        }
    }
    for (i, c) in input.contents.into_iter().enumerate() {
        let locale = resolve_locale(&access, c.locale.as_deref())?;
        let here = format!("/contents/{i}");
        let target = match (c.content_id, c.path) {
            (Some(id), None) => {
                if targets.iter().any(|t| t.content == Ok(id)) {
                    continue;
                }
                let item = repo::find_item(&app.db, access.id(), id)
                    .await?
                    .ok_or_else(|| AppError::not_found("content"))?;
                repo::find_locale(&app.db, access.id(), id, &locale)
                    .await?
                    .filter(|l| !l.archived)
                    .ok_or_else(|| AppError::not_found("translation"))?;
                Target {
                    content: Ok(id),
                    locale,
                    label: format!("« {} »", item.name),
                }
            }
            (None, Some(path)) => {
                let path = normalize_path(&path)
                    .ok_or_else(|| issues("invalid_path", &here, "invalid path"))?;
                let page = staged.iter().find_map(|a| match a {
                    Staged::Page {
                        name,
                        path: Some(p),
                        locale: l,
                        ..
                    } if *p == path && *l == locale => Some(name.clone()),
                    _ => None,
                });
                let page = page.ok_or_else(|| {
                    issues(
                        "unknown_page",
                        &here,
                        "`path` designates a page proposed in this plan with that path; use content_id for an existing content",
                    )
                })?;
                Target {
                    content: Err(path),
                    locale,
                    label: format!("« {page} »"),
                }
            }
            _ => {
                return Err(issues(
                    "invalid_content",
                    &here,
                    "give either content_id or path",
                ));
            }
        };
        targets.push(target);
    }
    if targets.is_empty() {
        return Err(issues(
            "empty",
            "/contents",
            "a campaign needs at least one content",
        ));
    }
    let labels: Vec<String> = targets.iter().map(|t| t.label.clone()).collect();
    let index = app.agent.push(
        session,
        Staged::Campaign {
            name: name.clone(),
            starts_at: input.starts_at,
            ends_at: input.ends_at,
            targets,
        },
        None,
    )?;
    Ok(json!({
        "staged": true, "action": index + 1, "campaign": name, "contents": labels,
        "note": "Staged only. Once applied, the campaign is prepared but not scheduled: the user checks it in Campagnes and schedules it. The drafts of pages already online return to their online version: publishing them meanwhile does not reveal the campaign.",
    }))
}

/// Creates the campaign with the versions just written by the plan. The drafts of pages
/// already online go back to their online version, so that ordinary work continues.
pub(super) async fn apply_campaign(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    request: SaveCampaignRequest,
    targets: Vec<Target>,
    created: &HashMap<(String, String), Uuid>,
) -> AppResult<()> {
    let campaign = crate::campaigns::create(app, actor, access, request).await?;
    for t in targets {
        let content_id = match t.content {
            Ok(id) => id,
            Err(path) => *created
                .get(&(path, t.locale.clone()))
                .ok_or_else(|| AppError::not_found("proposed page"))?,
        };
        crate::campaigns::put_item(
            app,
            actor,
            access,
            campaign.id,
            CampaignItemRequest {
                content_id,
                locale: Some(t.locale),
                revision: None,
                reset_draft: true,
            },
        )
        .await?;
    }
    Ok(())
}
