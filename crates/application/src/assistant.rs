//! Editor assistant (F1): rewrite the plain-text fields of one block on demand.
//!
//! The assistant only *proposes*. A proposal is computed as a dry-run of
//! [`contents::save_revision`] (same rights, schema validation and optimistic
//! concurrency) and is never written. Accepting it is an ordinary revision save of the
//! returned operations, so audit, workflow reset and publication rules stay unchanged.
//!
//! No provider is configured by default and no external call is ever made unless the
//! operator explicitly enables one (ADR-001 §7). Editorial content sent to a provider is
//! untrusted data; its answer is checked by the domain before anything else happens.
use crate::actor::Actor;
use crate::contents::{self, resolve_locale};
use crate::error::{AppError, AppResult};
use crate::schemas::registry;
use crate::{App, SpaceAccess, audit};
use epiccms_domain::assistant::{
    AssistantError, ContextField, FieldRewrite, MAX_INSTRUCTION_CHARS, page_text,
    proposal_operation, rewritable_context, seo_context, seo_operation,
};
use epiccms_domain::auth::{ActorKind, Scope};
use epiccms_domain::document::SchemaLookup;
use epiccms_domain::ops::{Operation, find_block};
use epiccms_domain::translation;
use epiccms_domain::{Document, ValidationIssue};
use epiccms_persistence::contents as repo;
use epiccms_shared_contracts::*;
use serde_json::{Map, Value, json};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;
use uuid::Uuid;

/// Longest time a provider may take before the request fails.
const PROVIDER_TIMEOUT: Duration = Duration::from_secs(45);

/// What a provider receives: the instruction and the selected block only.
#[derive(Debug, Clone, PartialEq)]
pub struct RewriteInput {
    pub instruction: String,
    pub locale: String,
    /// Display name of the component (e.g. "Hero").
    pub component: String,
    /// Editorial guidelines of the space (tone, vocabulary); may be empty.
    pub guidelines: String,
    pub fields: Vec<ContextField>,
    /// Read-only page text (SEO suggestions); empty for block rewrites.
    pub source: String,
}

/// What a provider answers.
#[derive(Debug, Clone, PartialEq)]
pub enum RewriteOutput {
    /// New text for some of the offered fields (`field key -> string`).
    Proposal(Map<String, Value>),
    /// The provider declines the request.
    Refused(String),
}

/// Boxed future returned by providers (keeps the trait object-safe without extra crates).
pub type ProviderFuture<'a> =
    Pin<Box<dyn Future<Output = Result<RewriteOutput, String>> + Send + 'a>>;

/// Port to a language model. Implementations must not log editorial content.
pub trait AssistantProvider: Send + Sync {
    fn name(&self) -> &str;
    fn rewrite<'a>(&'a self, input: &'a RewriteInput) -> ProviderFuture<'a>;
}

/// Deterministic local provider for demos and tests: makes no network call and marks its
/// output so a simulated text is never mistaken for a model answer.
pub struct SimulatedProvider;

impl AssistantProvider for SimulatedProvider {
    fn name(&self) -> &str {
        "simulated"
    }

    fn rewrite<'a>(&'a self, input: &'a RewriteInput) -> ProviderFuture<'a> {
        Box::pin(async move {
            let mut out = Map::new();
            if input.component == "Traduction" {
                // Marks each text with the target locale: never mistaken for a translation.
                for f in &input.fields {
                    let (lead, rest) = f.value.split_at(f.value.len() - f.value.trim_start().len());
                    out.insert(
                        f.key.clone(),
                        Value::String(format!("{lead}[{}] {rest}", input.locale)),
                    );
                }
                return Ok(RewriteOutput::Proposal(out));
            }
            if !input.source.trim().is_empty() {
                // SEO: first line as title, the rest as description.
                let lines: Vec<&str> = input
                    .source
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect();
                let rest = lines[1..].join(" ");
                for f in &input.fields {
                    let text = if f.key == "title" || rest.is_empty() {
                        lines[0].to_string()
                    } else {
                        rest.clone()
                    };
                    out.insert(f.key.clone(), Value::String(shorten(&text, f.max_length)));
                }
                return Ok(RewriteOutput::Proposal(out));
            }
            for f in input.fields.iter().filter(|f| !f.value.trim().is_empty()) {
                let suffix = format!(" — {}", input.instruction.replace(['\n', '\r'], " "));
                let mut text = format!("{}{suffix}", f.value.trim());
                if let Some(max) = f.max_length
                    && text.chars().count() > max
                {
                    text = text
                        .chars()
                        .take(max)
                        .collect::<String>()
                        .trim()
                        .to_string();
                }
                out.insert(f.key.clone(), Value::String(text));
            }
            if out.is_empty() {
                return Ok(RewriteOutput::Refused(
                    "le bloc ne contient aucun texte à réécrire".into(),
                ));
            }
            Ok(RewriteOutput::Proposal(out))
        })
    }
}

/// Cuts `text` at the last whole word that fits in `max` characters (ellipsis included).
fn shorten(text: &str, max: Option<usize>) -> String {
    let text = text.trim();
    let Some(max) = max.filter(|m| text.chars().count() > *m) else {
        return text.to_string();
    };
    let cut: String = text.chars().take(max.saturating_sub(1)).collect();
    let cut = cut.rfind(' ').map(|i| &cut[..i]).unwrap_or(&cut);
    format!("{}…", cut.trim_end_matches([',', ';', ':', ' ']))
}

/// Only interactive users may call the assistant: tokens and MCP agents already drive
/// their own models, and this keeps provider costs tied to people.
fn usable(app: &App, actor: &Actor, access: &SpaceAccess) -> bool {
    app.assistant.is_some() && actor.kind == ActorKind::User && access.can(Scope::ContentWrite)
}

pub fn status(app: &App, actor: &Actor, access: &SpaceAccess) -> AppResult<AssistantStatusDto> {
    access.require(Scope::ContentRead)?;
    let consent = access.space.assistant_consent_at.is_some();
    // the editor's suggestions need the agreement; Epic shows how to give it
    let enabled = usable(app, actor, access) && consent;
    Ok(AssistantStatusDto {
        consent,
        can_consent: access.can(Scope::SettingsWrite),
        enabled,
        provider: enabled
            .then(|| app.assistant.as_ref().map(|p| p.name().to_string()))
            .flatten(),
        max_instruction_chars: MAX_INSTRUCTION_CHARS,
        chat: crate::agent::chat_enabled(app, actor, access),
    })
}

fn invalid(path: &str, e: &AssistantError) -> AppError {
    AppError::Validation(vec![ValidationIssue::new(path, e.code(), e.to_string())])
}

/// Content is sent to the model only once the space has agreed to it (ADR-004).
pub(crate) fn require_consent(access: &SpaceAccess) -> AppResult<()> {
    if access.space.assistant_consent_at.is_none() {
        return Err(AppError::forbidden(
            "assistant_consent_required: enable the assistant for this space first \
             (its content is sent to the configured model)",
        ));
    }
    Ok(())
}

/// Daily quota per person over chat turns and editor suggestions.
pub(crate) async fn check_quota(app: &App, actor: &Actor) -> AppResult<()> {
    let limit = app.config.assistant_daily_limit;
    if limit <= 0 {
        return Ok(());
    }
    let Some(id) = actor.id else {
        return Ok(());
    };
    let since = time::OffsetDateTime::now_utc() - time::Duration::hours(24);
    let used = epiccms_persistence::audit::count_assistant_requests(&app.db, id, since).await?;
    if used >= limit {
        return Err(AppError::QuotaExceeded(format!(
            "Quota d’assistant atteint : {limit} demandes par 24 heures. Réessayez plus tard."
        )));
    }
    Ok(())
}

/// Gives (or withdraws) the space's agreement to send content to the model.
pub async fn set_consent(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    give: bool,
) -> AppResult<AssistantStatusDto> {
    access.require(Scope::SettingsWrite)?;
    if actor.kind != ActorKind::User {
        return Err(AppError::forbidden("only a person can agree to this"));
    }
    let user = actor
        .user_id
        .ok_or_else(|| AppError::forbidden("only a person can agree to this"))?;
    let consent = give.then(|| (time::OffsetDateTime::now_utc(), user));
    epiccms_persistence::spaces::set_assistant_consent(&app.db, access.id(), consent).await?;
    crate::audit::record(
        &app.db,
        actor,
        Some(access.id()),
        if give {
            "assistant.consent_given"
        } else {
            "assistant.consent_withdrawn"
        },
        None,
        serde_json::json!({}),
    )
    .await?;
    app.spaces_cache.invalidate();
    let mut access = access.clone();
    access.space.assistant_consent_at = consent.map(|c| c.0);
    access.space.assistant_consent_by = consent.map(|c| c.1);
    status(app, actor, &access)
}

/// Checks shared by every assistant task and returns the provider, the locale and the
/// draft document at the expected version.
async fn load_draft(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content_id: Uuid,
    locale: Option<&str>,
    expected: Option<i32>,
) -> AppResult<(std::sync::Arc<dyn AssistantProvider>, String, i32, Document)> {
    access.require(Scope::ContentWrite)?;
    if actor.kind != ActorKind::User {
        return Err(AppError::forbidden(
            "the editor assistant is reserved to signed-in users",
        ));
    }
    let provider = app
        .assistant
        .clone()
        .ok_or_else(|| AppError::Unavailable("the editor assistant is not enabled".into()))?;
    require_consent(access)?;
    check_quota(app, actor).await?;
    let expected =
        expected.ok_or_else(|| AppError::bad("expectedVersion (or If-Match) is required"))?;
    let locale = resolve_locale(access, locale)?;
    let item = repo::find_item(&app.db, access.id(), content_id)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    if item.archived_at.is_some() {
        return Err(AppError::conflict("archived contents cannot be edited"));
    }
    let loc = repo::list_locales(&app.db, access.id(), content_id)
        .await?
        .into_iter()
        .find(|l| l.locale == locale)
        .ok_or_else(|| AppError::NotFound(format!("content has no `{locale}` translation")))?;
    if loc.version != expected {
        return Err(AppError::Conflict {
            message: format!(
                "version conflict: expected {expected}, current is {}",
                loc.version
            ),
            current_version: Some(loc.version),
        });
    }
    let rev = repo::find_revision(&app.db, access.id(), loc.draft_revision_id)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    let doc = Document::from_value(rev.content).map_err(AppError::Internal)?;
    Ok((provider, locale, expected, doc))
}

fn check_instruction(text: &str, required: bool) -> AppResult<String> {
    let instruction = text.trim().to_string();
    if required && instruction.is_empty() {
        return Err(AppError::invalid(
            "/instruction",
            "required",
            "an instruction is required",
        ));
    }
    if instruction.chars().count() > MAX_INSTRUCTION_CHARS {
        return Err(AppError::invalid(
            "/instruction",
            "too_long",
            format!("the instruction is limited to {MAX_INSTRUCTION_CHARS} characters"),
        ));
    }
    Ok(instruction)
}

/// Computes a rewrite proposal for one block of the draft in the active locale.
pub async fn propose_rewrite(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content_id: Uuid,
    req: AssistantRewriteRequest,
) -> AppResult<AssistantProposalDto> {
    let instruction = check_instruction(&req.instruction, true)?;
    let (provider, locale, expected, doc) = load_draft(
        app,
        actor,
        access,
        content_id,
        req.locale.as_deref(),
        req.expected_version,
    )
    .await?;
    let (component, version, fields) = match req.block_id {
        None => (
            doc.component.clone(),
            doc.schema_version,
            doc.fields.clone(),
        ),
        Some(id) => {
            let b = find_block(&doc.fields, id).ok_or_else(|| AppError::not_found("block"))?;
            (
                b.get("component")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                b.get("schemaVersion").and_then(Value::as_i64).unwrap_or(1) as i32,
                b.get("fields")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default(),
            )
        }
    };
    let reg = registry(&app.db, access.id()).await?;
    let schema = reg
        .get(&component, version)
        .ok_or_else(|| AppError::conflict(format!("schema `{component}` v{version} not found")))?;
    let context = rewritable_context(schema, &fields).map_err(|e| invalid("/blockId", &e))?;
    let input = RewriteInput {
        instruction: instruction.clone(),
        locale: locale.clone(),
        component: schema.name.clone(),
        guidelines: access.space.guidelines.clone(),
        fields: context.clone(),
        source: String::new(),
    };
    let block_id = req.block_id;
    run(
        app,
        actor,
        access,
        provider,
        Task {
            content_id,
            locale,
            expected,
            dry: None,
            block_id,
            instruction,
            kind: "rewrite",
        },
        input,
        |p| proposal_operation(block_id, &context, p).map(|(op, c)| (vec![op], c)),
    )
    .await
}

/// Instruction sent with every SEO request; the person may add a hint.
const SEO_INSTRUCTION: &str = "Propose un titre SEO et une métadescription fidèles au \
contenu de la page (champ source), dans la langue de la locale, sans promesse absente du \
texte. Titre : 60 caractères au plus. Métadescription : une ou deux phrases, 160 caractères \
au plus.";

/// Suggests the SEO title and meta description of the draft from its visible text (F4).
pub async fn propose_seo(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content_id: Uuid,
    req: AssistantSeoRequest,
) -> AppResult<AssistantProposalDto> {
    let hint = check_instruction(req.instruction.as_deref().unwrap_or_default(), false)?;
    let (provider, locale, expected, doc) = load_draft(
        app,
        actor,
        access,
        content_id,
        req.locale.as_deref(),
        req.expected_version,
    )
    .await?;
    let reg = registry(&app.db, access.id()).await?;
    let source = page_text(&doc, &reg).map_err(|e| invalid("/fields", &e))?;
    let context = seo_context(doc.seo.as_ref());
    let instruction = if hint.is_empty() {
        SEO_INSTRUCTION.to_string()
    } else {
        format!("{SEO_INSTRUCTION} Consigne : {hint}")
    };
    let input = RewriteInput {
        instruction,
        locale: locale.clone(),
        component: "SEO".into(),
        guidelines: access.space.guidelines.clone(),
        fields: context.clone(),
        source,
    };
    let current = doc.seo.clone();
    run(
        app,
        actor,
        access,
        provider,
        Task {
            content_id,
            locale,
            expected,
            dry: None,
            block_id: None,
            instruction: hint,
            kind: "seo",
        },
        input,
        |p| seo_operation(current.as_ref(), &context, p).map(|(op, c)| (vec![op], c)),
    )
    .await
}

/// Proposes a translation of the draft into `target_locale` (F2). Only texts change:
/// blocks, media and links are kept by construction. When the target exists, texts
/// already different from the source are left untouched.
pub async fn propose_translation(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content_id: Uuid,
    req: AssistantTranslateRequest,
) -> AppResult<AssistantProposalDto> {
    let hint = check_instruction(req.instruction.as_deref().unwrap_or_default(), false)?;
    access.require(Scope::ContentWrite)?;
    if actor.kind != ActorKind::User {
        return Err(AppError::forbidden(
            "the editor assistant is reserved to signed-in users",
        ));
    }
    let provider = app
        .assistant
        .clone()
        .ok_or_else(|| AppError::Unavailable("the editor assistant is not enabled".into()))?;
    require_consent(access)?;
    check_quota(app, actor).await?;
    let source = resolve_locale(access, req.source_locale.as_deref())?;
    let target = resolve_locale(access, Some(&req.target_locale))?;
    if source == target {
        return Err(AppError::invalid(
            "/targetLocale",
            "same_locale",
            "target locale must differ from source",
        ));
    }
    let item = repo::find_item(&app.db, access.id(), content_id)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    if item.archived_at.is_some() {
        return Err(AppError::conflict("archived contents cannot be edited"));
    }
    let locales = repo::list_locales(&app.db, access.id(), content_id).await?;
    let src = locales
        .iter()
        .find(|l| l.locale == source)
        .ok_or_else(|| AppError::NotFound(format!("content has no `{source}` translation")))?;
    let load = |id| async move {
        let rev = repo::find_revision(&app.db, access.id(), id)
            .await?
            .ok_or_else(|| AppError::not_found("revision"))?;
        Document::from_value(rev.content).map_err(AppError::Internal)
    };
    let source_doc = load(src.draft_revision_id).await?;
    let reg = registry(&app.db, access.id()).await?;
    let existing = locales.iter().find(|l| l.locale == target);
    let (doc, segs, protected, expected, dry) = match existing {
        Some(t) => {
            let expected = req
                .expected_version
                .ok_or_else(|| AppError::bad("expectedVersion (or If-Match) is required"))?;
            if t.version != expected {
                return Err(AppError::Conflict {
                    message: format!(
                        "version conflict: expected {expected}, current is {}",
                        t.version
                    ),
                    current_version: Some(t.version),
                });
            }
            let doc = load(t.draft_revision_id).await?;
            let (segs, protected) = translation::pending_segments(&doc, &source_doc, &reg);
            (doc, segs, protected, expected, None)
        }
        None => {
            let segs = translation::segments(&source_doc, &reg);
            (
                source_doc.clone(),
                segs,
                0,
                0,
                Some((source.clone(), src.version)),
            )
        }
    };
    if segs.is_empty() {
        let (code, message) = if protected > 0 {
            (
                "nothing_to_translate",
                "every text of the target is already translated",
            )
        } else {
            ("no_source_text", "the page has no text to translate")
        };
        return Err(AppError::invalid("/targetLocale", code, message));
    }
    let size: usize = segs.iter().map(|s| s.text.chars().count()).sum();
    if size > translation::MAX_TRANSLATION_CHARS {
        return Err(invalid("/fields", &AssistantError::ContextTooLarge(size)));
    }
    let mut instruction = format!(
        "Traduis chaque champ de {source} vers {target}. Conserve le sens, le ton, la \
ponctuation et les espaces de début et de fin ; ne traduis ni les noms propres ni les \
marques. Réponds pour chaque champ."
    );
    if !hint.is_empty() {
        instruction.push_str(&format!(" Consigne : {hint}"));
    }
    let input = RewriteInput {
        instruction,
        locale: target.clone(),
        component: "Traduction".into(),
        guidelines: access.space.guidelines.clone(),
        fields: segs
            .iter()
            .map(|s| ContextField {
                key: s.id.clone(),
                label: s.label.clone(),
                kind: if s.multiline { "textarea" } else { "text" }.into(),
                max_length: Some(s.max_length()),
                value: s.text.clone(),
            })
            .collect(),
        source: String::new(),
    };
    let creates = existing.is_none();
    let source_version = src.version;
    let mut dto = run(
        app,
        actor,
        access,
        provider,
        Task {
            content_id,
            locale: target,
            expected,
            dry,
            block_id: None,
            instruction: hint,
            kind: "translate",
        },
        input,
        |p| {
            let (translated, changes) = translation::apply(&doc, &segs, p)?;
            let pointers: Vec<&str> = changes
                .iter()
                .filter_map(|c| segs.iter().find(|s| s.id == c.field))
                .map(|s| s.pointer.as_str())
                .collect();
            Ok((
                translation::operations(&doc, &translated, &pointers),
                changes,
            ))
        },
    )
    .await?;
    dto.source_locale = Some(source);
    dto.source_version = Some(source_version);
    dto.creates_translation = creates;
    dto.protected = protected;
    Ok(dto)
}

struct Task {
    content_id: Uuid,
    locale: String,
    expected: i32,
    /// Draft used for the dry run (the source for a translation to create).
    dry: Option<(String, i32)>,
    block_id: Option<Uuid>,
    /// What the person typed (recorded in the audit log).
    instruction: String,
    kind: &'static str,
}

/// Calls the provider, checks its answer with `convert`, then dry-runs the operation
/// with the same rules as a real save. Nothing is written except the audit event.
#[allow(clippy::too_many_arguments)]
async fn run(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    provider: std::sync::Arc<dyn AssistantProvider>,
    task: Task,
    input: RewriteInput,
    convert: impl Fn(&Map<String, Value>) -> Result<(Vec<Operation>, Vec<FieldRewrite>), AssistantError>,
) -> AppResult<AssistantProposalDto> {
    let started = std::time::Instant::now();
    let answer = tokio::time::timeout(PROVIDER_TIMEOUT, provider.rewrite(&input))
        .await
        .map_err(|_| AppError::Unavailable("the assistant did not answer in time".into()))?
        .map_err(|e| {
            tracing::warn!(provider = provider.name(), error = %e, "assistant provider failed");
            AppError::Unavailable("the assistant is unavailable".into())
        })?;
    metrics::histogram!("epiccms_assistant_seconds", "provider" => provider.name().to_string())
        .record(started.elapsed().as_secs_f64());
    let mut dto = AssistantProposalDto {
        outcome: "refused".into(),
        provider: provider.name().to_string(),
        content_id: task.content_id,
        locale: task.locale.clone(),
        block_id: task.block_id,
        base_version: task.expected,
        reason: None,
        changes: vec![],
        operations: vec![],
        summary: String::new(),
        warnings: vec![],
        source_locale: None,
        source_version: None,
        creates_translation: false,
        protected: 0,
    };
    let audit_outcome = match answer {
        RewriteOutput::Refused(reason) => {
            dto.reason = Some(reason.chars().take(500).collect());
            "refused"
        }
        RewriteOutput::Proposal(p) => match convert(&p) {
            Err(e) => {
                record(app, actor, access, &task, &dto, "invalid").await?;
                return Err(invalid("/proposal", &e));
            }
            Ok((ops, changes)) => {
                // Same validation as a real save, without writing anything.
                let (dry_locale, dry_version) = task
                    .dry
                    .clone()
                    .unwrap_or_else(|| (task.locale.clone(), task.expected));
                let dry = contents::save_revision(
                    app,
                    actor,
                    access,
                    task.content_id,
                    SaveRevisionRequest {
                        locale: Some(dry_locale),
                        expected_version: Some(dry_version),
                        operations: ops.clone(),
                        dry_run: true,
                        ..Default::default()
                    },
                )
                .await;
                let dry = match dry {
                    Ok(d) => d,
                    Err(e) => {
                        record(app, actor, access, &task, &dto, "invalid").await?;
                        return Err(e);
                    }
                };
                dto.outcome = "proposal".into();
                dto.summary = dry.summary;
                dto.warnings = dry.warnings;
                dto.operations = ops;
                dto.changes = changes
                    .into_iter()
                    .map(|c| AssistantFieldChange {
                        label: input
                            .fields
                            .iter()
                            .find(|f| f.key == c.field)
                            .map(|f| f.label.clone())
                            .unwrap_or_else(|| c.field.clone()),
                        field: c.field,
                        before: c.before,
                        after: c.after,
                    })
                    .collect();
                "proposal"
            }
        },
    };
    record(app, actor, access, &task, &dto, audit_outcome).await?;
    Ok(dto)
}

async fn record(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    task: &Task,
    dto: &AssistantProposalDto,
    outcome: &str,
) -> AppResult<()> {
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "assistant.proposed",
        Some(("content", task.content_id)),
        json!({
            "task": task.kind, "locale": dto.locale, "blockId": dto.block_id,
            "version": dto.base_version, "provider": dto.provider, "outcome": outcome,
            "instruction": task.instruction,
            "fields": dto.changes.iter().map(|c| c.field.as_str()).collect::<Vec<_>>(),
        }),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn simulated_provider_is_deterministic_and_bounded() {
        let input = RewriteInput {
            instruction: "Pour Lyon".into(),
            locale: "fr-FR".into(),
            component: "Hero".into(),
            guidelines: String::new(),
            source: String::new(),
            fields: vec![
                ContextField {
                    key: "title".into(),
                    label: "Titre".into(),
                    kind: "text".into(),
                    max_length: Some(12),
                    value: "Bonjour".into(),
                },
                ContextField {
                    key: "eyebrow".into(),
                    label: "Sur-titre".into(),
                    kind: "text".into(),
                    max_length: None,
                    value: String::new(),
                },
            ],
        };
        let out = SimulatedProvider.rewrite(&input).await.unwrap();
        let RewriteOutput::Proposal(p) = out else {
            panic!("expected a proposal")
        };
        assert_eq!(p.len(), 1);
        assert_eq!(p["title"], "Bonjour — Po");
        let empty = RewriteInput {
            fields: vec![input.fields[1].clone()],
            ..input
        };
        assert!(matches!(
            SimulatedProvider.rewrite(&empty).await.unwrap(),
            RewriteOutput::Refused(_)
        ));
    }

    #[tokio::test]
    async fn simulated_seo_is_derived_from_the_page_text() {
        let input = RewriteInput {
            instruction: SEO_INSTRUCTION.into(),
            locale: "fr-FR".into(),
            component: "SEO".into(),
            guidelines: String::new(),
            fields: seo_context(None),
            source: "Des solutions sur mesure\nAgencement, mobilier et restauration : un atelier, un interlocuteur, des matériaux choisis pour durer longtemps dans votre maison, vos commerces ou vos bureaux à Lyon et alentour.".into(),
        };
        let RewriteOutput::Proposal(p) = SimulatedProvider.rewrite(&input).await.unwrap() else {
            panic!("expected a proposal")
        };
        assert_eq!(p["title"], "Des solutions sur mesure");
        let d = p["description"].as_str().unwrap();
        assert!(d.starts_with("Agencement") && d.ends_with('…') && d.chars().count() <= 160);
    }
}
