//! Editor assistant rules (F1): which fields of a block may be rewritten, the bounded
//! context sent to a language model, and the strict conversion of its answer into a
//! single block operation. A model answer is untrusted data: it can only replace the
//! plain-text fields that were offered to it, never add fields, blocks or structure.
use crate::ops::Operation;
use crate::schema::{ComponentSchema, FieldKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

/// Maximum length of an editor instruction, in characters.
pub const MAX_INSTRUCTION_CHARS: usize = 500;
/// Maximum total length of the field values sent as context, in characters.
pub const MAX_CONTEXT_CHARS: usize = 20_000;

/// One rewritable field offered to the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextField {
    pub key: String,
    pub label: String,
    /// `text` (single line) or `textarea` (multi-line).
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
    pub value: String,
}

/// One field changed by a proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldRewrite {
    pub field: String,
    pub before: String,
    pub after: String,
}

/// Errors raised while building the context or checking a proposal.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AssistantError {
    #[error("this block has no text field that the assistant can rewrite")]
    NothingToRewrite,
    #[error("the selected block is too large for the assistant ({0} characters)")]
    ContextTooLarge(usize),
    #[error("field `{0}` cannot be rewritten by the assistant")]
    FieldNotAllowed(String),
    #[error("field `{0}` must be a string")]
    NotText(String),
    #[error("field `{field}` exceeds {max} characters")]
    TooLong { field: String, max: usize },
    #[error("field `{0}` contains control characters")]
    ControlCharacters(String),
    #[error("field `{0}` cannot be emptied by the assistant")]
    EmptyValue(String),
    #[error("the proposal does not change anything")]
    NoChange,
}

impl AssistantError {
    pub fn code(&self) -> &'static str {
        match self {
            AssistantError::NothingToRewrite => "nothing_to_rewrite",
            AssistantError::ContextTooLarge(_) => "context_too_large",
            AssistantError::FieldNotAllowed(_) => "field_not_allowed",
            AssistantError::NotText(_) => "not_text",
            AssistantError::TooLong { .. } => "too_long",
            AssistantError::ControlCharacters(_) => "control_characters",
            AssistantError::EmptyValue(_) => "empty_value",
            AssistantError::NoChange => "no_change",
        }
    }
}

fn text_kind(kind: &FieldKind) -> Option<(&'static str, Option<usize>)> {
    match kind {
        FieldKind::Text { max_length, .. } => Some(("text", *max_length)),
        FieldKind::Textarea { max_length, .. } => Some(("textarea", *max_length)),
        _ => None,
    }
}

/// Plain-text fields of a block (or root) that the assistant may rewrite, with their
/// current values. Empty fields are offered too so the model can fill them in.
pub fn rewritable_context(
    schema: &ComponentSchema,
    fields: &Map<String, Value>,
) -> Result<Vec<ContextField>, AssistantError> {
    let out: Vec<ContextField> = schema
        .fields
        .iter()
        .filter_map(|f| {
            let (kind, max_length) = text_kind(&f.kind)?;
            Some(ContextField {
                key: f.key.clone(),
                label: f.label.clone().unwrap_or_else(|| f.key.clone()),
                kind: kind.to_string(),
                max_length,
                value: fields
                    .get(&f.key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            })
        })
        .collect();
    if out.is_empty() {
        return Err(AssistantError::NothingToRewrite);
    }
    let size: usize = out.iter().map(|f| f.value.chars().count()).sum();
    if size > MAX_CONTEXT_CHARS {
        return Err(AssistantError::ContextTooLarge(size));
    }
    Ok(out)
}

/// Turns a model proposal (`field -> new text`) into one `update_block` operation on
/// `block_id`. Only fields from `context` are accepted; unchanged fields are dropped.
/// Returns the operation and the fields it changes.
pub fn proposal_operation(
    block_id: Option<Uuid>,
    context: &[ContextField],
    proposal: &Map<String, Value>,
) -> Result<(Operation, Vec<FieldRewrite>), AssistantError> {
    let mut fields = Map::new();
    let mut changes = Vec::new();
    for (key, value) in proposal {
        let def = context
            .iter()
            .find(|f| &f.key == key)
            .ok_or_else(|| AssistantError::FieldNotAllowed(key.clone()))?;
        let text = value
            .as_str()
            .ok_or_else(|| AssistantError::NotText(key.clone()))?;
        let text = text.trim();
        let allowed_newlines = def.kind == "textarea";
        if text
            .chars()
            .any(|c| c.is_control() && !(allowed_newlines && (c == '\n' || c == '\t')))
        {
            return Err(AssistantError::ControlCharacters(key.clone()));
        }
        if let Some(max) = def.max_length
            && text.chars().count() > max
        {
            return Err(AssistantError::TooLong {
                field: key.clone(),
                max,
            });
        }
        if text == def.value {
            continue;
        }
        if text.is_empty() {
            return Err(AssistantError::EmptyValue(key.clone()));
        }
        fields.insert(key.clone(), Value::String(text.to_string()));
        changes.push(FieldRewrite {
            field: key.clone(),
            before: def.value.clone(),
            after: text.to_string(),
        });
    }
    if fields.is_empty() {
        return Err(AssistantError::NoChange);
    }
    Ok((Operation::UpdateBlock { block_id, fields }, changes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hero() -> ComponentSchema {
        serde_json::from_value(json!({"key":"hero","kind":"nested","name":"Hero","fields":[
            {"key":"eyebrow","type":"text","label":"Sur-titre","maxLength":10},
            {"key":"title","type":"text","label":"Titre"},
            {"key":"intro","type":"textarea"},
            {"key":"description","type":"richtext"},
            {"key":"variant","type":"select","options":["light","dark"]}
        ]}))
        .unwrap()
    }

    fn fields() -> Map<String, Value> {
        json!({"title":"Bonjour","description":{"type":"doc"},"variant":"dark"})
            .as_object()
            .unwrap()
            .clone()
    }

    #[test]
    fn context_only_offers_plain_text_fields() {
        let ctx = rewritable_context(&hero(), &fields()).unwrap();
        let keys: Vec<_> = ctx.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys, ["eyebrow", "title", "intro"]);
        assert_eq!(ctx[1].value, "Bonjour");
        assert_eq!(ctx[0].max_length, Some(10));
        let none: ComponentSchema = serde_json::from_value(
            json!({"key":"m","kind":"nested","name":"M","fields":[{"key":"b","type":"boolean"}]}),
        )
        .unwrap();
        assert_eq!(
            rewritable_context(&none, &Map::new()),
            Err(AssistantError::NothingToRewrite)
        );
    }

    #[test]
    fn context_size_is_bounded() {
        let mut f = Map::new();
        f.insert(
            "title".into(),
            Value::String("x".repeat(MAX_CONTEXT_CHARS + 1)),
        );
        assert!(matches!(
            rewritable_context(&hero(), &f),
            Err(AssistantError::ContextTooLarge(_))
        ));
    }

    #[test]
    fn proposal_becomes_one_update_block() {
        let ctx = rewritable_context(&hero(), &fields()).unwrap();
        let id = Uuid::now_v7();
        let p = json!({"title":"  Salut Lyon  ","intro":"Ligne 1\nLigne 2","eyebrow":""});
        let (op, changes) = proposal_operation(Some(id), &ctx, p.as_object().unwrap()).unwrap();
        match op {
            Operation::UpdateBlock { block_id, fields } => {
                assert_eq!(block_id, Some(id));
                assert_eq!(fields["title"], "Salut Lyon");
                assert_eq!(fields["intro"], "Ligne 1\nLigne 2");
                assert!(!fields.contains_key("eyebrow"), "unchanged empty field");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(changes.len(), 2);
    }

    #[test]
    fn invalid_proposals_are_rejected() {
        let ctx = rewritable_context(&hero(), &fields()).unwrap();
        let check = |p: Value| proposal_operation(None, &ctx, p.as_object().unwrap());
        assert_eq!(
            check(json!({"variant":"light"})).unwrap_err().code(),
            "field_not_allowed"
        );
        assert_eq!(
            check(json!({"description":"x"})).unwrap_err().code(),
            "field_not_allowed"
        );
        assert_eq!(check(json!({"title":3})).unwrap_err().code(), "not_text");
        assert_eq!(
            check(json!({"eyebrow":"beaucoup trop long"}))
                .unwrap_err()
                .code(),
            "too_long"
        );
        assert_eq!(
            check(json!({"title":"a\nb"})).unwrap_err().code(),
            "control_characters"
        );
        assert_eq!(
            check(json!({"title":"Bonjour"})).unwrap_err().code(),
            "no_change"
        );
        assert_eq!(check(json!({})).unwrap_err().code(), "no_change");
        assert_eq!(
            check(json!({"title":"  "})).unwrap_err().code(),
            "empty_value"
        );
    }
}
