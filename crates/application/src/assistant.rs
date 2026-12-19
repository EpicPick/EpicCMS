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
    AssistantError, ContextField, MAX_INSTRUCTION_CHARS, proposal_operation, rewritable_context,
};
use epiccms_domain::auth::{ActorKind, Scope};
use epiccms_domain::document::SchemaLookup;
use epiccms_domain::ops::find_block;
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

/// Only interactive users may call the assistant: tokens and MCP agents already drive
/// their own models, and this keeps provider costs tied to people.
fn usable(app: &App, actor: &Actor, access: &SpaceAccess) -> bool {
    app.assistant.is_some() && actor.kind == ActorKind::User && access.can(Scope::ContentWrite)
}

pub fn status(app: &App, actor: &Actor, access: &SpaceAccess) -> AppResult<AssistantStatusDto> {
    access.require(Scope::ContentRead)?;
    let enabled = usable(app, actor, access);
    Ok(AssistantStatusDto {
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

/// Computes a rewrite proposal for one block of the draft in the active locale.
pub async fn propose_rewrite(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content_id: Uuid,
    req: AssistantRewriteRequest,
) -> AppResult<AssistantProposalDto> {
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
    let instruction = req.instruction.trim().to_string();
    if instruction.is_empty() {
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
    let expected = req
        .expected_version
        .ok_or_else(|| AppError::bad("expectedVersion (or If-Match) is required"))?;
    let locale = resolve_locale(access, req.locale.as_deref())?;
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
    };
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
        content_id,
        locale: locale.clone(),
        block_id: req.block_id,
        base_version: expected,
        reason: None,
        changes: vec![],
        operations: vec![],
        summary: String::new(),
        warnings: vec![],
    };
    let audit_outcome = match answer {
        RewriteOutput::Refused(reason) => {
            dto.reason = Some(reason.chars().take(500).collect());
            "refused"
        }
        RewriteOutput::Proposal(p) => match proposal_operation(req.block_id, &context, &p) {
            Err(e) => {
                record(
                    app,
                    actor,
                    access,
                    content_id,
                    &dto,
                    &instruction,
                    "invalid",
                )
                .await?;
                return Err(invalid("/proposal", &e));
            }
            Ok((op, changes)) => {
                // Same validation as a real save, without writing anything.
                let dry = contents::save_revision(
                    app,
                    actor,
                    access,
                    content_id,
                    SaveRevisionRequest {
                        locale: Some(locale.clone()),
                        expected_version: Some(expected),
                        operations: vec![op.clone()],
                        dry_run: true,
                        ..Default::default()
                    },
                )
                .await;
                let dry = match dry {
                    Ok(d) => d,
                    Err(e) => {
                        record(
                            app,
                            actor,
                            access,
                            content_id,
                            &dto,
                            &instruction,
                            "invalid",
                        )
                        .await?;
                        return Err(e);
                    }
                };
                dto.outcome = "proposal".into();
                dto.summary = dry.summary;
                dto.warnings = dry.warnings;
                dto.operations = vec![op];
                dto.changes = changes
                    .into_iter()
                    .map(|c| AssistantFieldChange {
                        label: context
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
    record(
        app,
        actor,
        access,
        content_id,
        &dto,
        &instruction,
        audit_outcome,
    )
    .await?;
    Ok(dto)
}

async fn record(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    content_id: Uuid,
    dto: &AssistantProposalDto,
    instruction: &str,
    outcome: &str,
) -> AppResult<()> {
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "assistant.proposed",
        Some(("content", content_id)),
        json!({
            "locale": dto.locale, "blockId": dto.block_id, "version": dto.base_version,
            "provider": dto.provider, "outcome": outcome, "instruction": instruction,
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
}
