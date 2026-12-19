//! Editor assistant rules (F1): which fields of a block may be rewritten, the bounded
//! context sent to a language model, and the strict conversion of its answer into a
//! single block operation. A model answer is untrusted data: it can only replace the
//! plain-text fields that were offered to it, never add fields, blocks or structure.
use crate::document::{Document, SchemaLookup, Seo};
use crate::ops::Operation;
use crate::richtext;
use crate::schema::{ComponentSchema, FieldDef, FieldKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

/// Maximum length of an editor instruction, in characters.
pub const MAX_INSTRUCTION_CHARS: usize = 500;
/// Maximum total length of the field values sent as context, in characters.
pub const MAX_CONTEXT_CHARS: usize = 20_000;
/// SEO suggestions (F4): lengths displayed without truncation by search engines.
pub const SEO_TITLE_MAX: usize = 60;
pub const SEO_DESCRIPTION_MAX: usize = 160;
/// Page text sent as read-only context for SEO suggestions, in characters.
pub const MAX_SOURCE_CHARS: usize = 8_000;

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
    #[error("the page has no text to summarize")]
    NoSourceText,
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
            AssistantError::NoSourceText => "no_source_text",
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
    // Same order as the fields offered to the model (schema order).
    changes.sort_by_key(|c| context.iter().position(|f| f.key == c.field));
    Ok((Operation::UpdateBlock { block_id, fields }, changes))
}

/// The two SEO fields offered to the model, with their current values.
pub fn seo_context(seo: Option<&Seo>) -> Vec<ContextField> {
    let value = |v: Option<&String>| v.cloned().unwrap_or_default();
    vec![
        ContextField {
            key: "title".into(),
            label: "Titre SEO".into(),
            kind: "text".into(),
            max_length: Some(SEO_TITLE_MAX),
            value: value(seo.and_then(|s| s.title.as_ref())),
        },
        ContextField {
            key: "description".into(),
            label: "Métadescription".into(),
            kind: "text".into(),
            max_length: Some(SEO_DESCRIPTION_MAX),
            value: value(seo.and_then(|s| s.description.as_ref())),
        },
    ]
}

/// Visible text of a document (text, textarea and richtext fields of the root and of
/// every nested block, in order), bounded to [`MAX_SOURCE_CHARS`].
pub fn page_text(doc: &Document, schemas: &dyn SchemaLookup) -> Result<String, AssistantError> {
    let mut parts = vec![];
    if let Some(schema) = schemas.get(&doc.component, doc.schema_version) {
        collect(&schema.fields, &doc.fields, schemas, &mut parts, 0);
    }
    let mut text = parts.join("\n");
    if text.trim().is_empty() {
        return Err(AssistantError::NoSourceText);
    }
    if text.chars().count() > MAX_SOURCE_CHARS {
        text = text.chars().take(MAX_SOURCE_CHARS).collect();
    }
    Ok(text)
}

fn collect(
    defs: &[FieldDef],
    fields: &Map<String, Value>,
    schemas: &dyn SchemaLookup,
    out: &mut Vec<String>,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    for def in defs {
        let Some(v) = fields.get(&def.key) else {
            continue;
        };
        match &def.kind {
            FieldKind::Text { .. } | FieldKind::Textarea { .. } => {
                if let Some(t) = v.as_str().map(str::trim).filter(|t| !t.is_empty()) {
                    out.push(t.to_string());
                }
            }
            FieldKind::Richtext { .. } => {
                let t = richtext::plain_text(v);
                if !t.trim().is_empty() {
                    out.push(t.trim().to_string());
                }
            }
            FieldKind::Object { fields: inner } => {
                if let Some(o) = v.as_object() {
                    collect(inner, o, schemas, out, depth + 1);
                }
            }
            FieldKind::Blocks { .. } => {
                for b in v.as_array().into_iter().flatten() {
                    let (Some(key), Some(version), Some(f)) = (
                        b.get("component").and_then(Value::as_str),
                        b.get("schemaVersion").and_then(Value::as_i64),
                        b.get("fields").and_then(Value::as_object),
                    ) else {
                        continue;
                    };
                    if let Some(schema) = schemas.get(key, version as i32) {
                        collect(&schema.fields, f, schemas, out, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Turns a model proposal for the SEO fields into one `set_seo` operation that keeps
/// the other SEO settings (canonical URL, robots, social image).
pub fn seo_operation(
    current: Option<&Seo>,
    context: &[ContextField],
    proposal: &Map<String, Value>,
) -> Result<(Operation, Vec<FieldRewrite>), AssistantError> {
    let (op, changes) = proposal_operation(None, context, proposal)?;
    let Operation::UpdateBlock { fields, .. } = op else {
        unreachable!("proposal_operation returns update_block")
    };
    let mut seo = current.cloned().unwrap_or_default();
    if let Some(t) = fields.get("title").and_then(Value::as_str) {
        seo.title = Some(t.to_string());
    }
    if let Some(d) = fields.get("description").and_then(Value::as_str) {
        seo.description = Some(d.to_string());
    }
    Ok((Operation::SetSeo { seo }, changes))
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

    #[test]
    fn seo_suggestion_uses_page_text_and_keeps_other_settings() {
        use std::collections::HashMap;
        let page: ComponentSchema =
            serde_json::from_value(json!({"key":"page","kind":"root","name":"Page","fields":[
            {"key":"title","type":"text"},{"key":"body","type":"blocks"}]}))
            .unwrap();
        let mut reg: HashMap<(String, i32), ComponentSchema> = HashMap::new();
        reg.insert(("page".into(), 1), page);
        reg.insert(("hero".into(), 1), hero());
        let doc: Document = serde_json::from_value(json!({"component":"page","schemaVersion":1,
            "fields":{"title":"Accueil","body":[{"id":Uuid::now_v7(),"component":"hero","schemaVersion":1,
                "fields":{"title":"Ébéniste à Lyon","variant":"dark","description":{"type":"doc","content":[
                    {"type":"paragraph","content":[{"type":"text","text":"Mobilier sur mesure."}]}]}}}]},
            "seo":{"title":"Ancien","canonical":"https://example.org/"}})).unwrap();
        let text = page_text(&doc, &reg).unwrap();
        assert!(text.starts_with("Accueil\nÉbéniste à Lyon"));
        assert!(text.contains("Mobilier sur mesure.") && !text.contains("dark"));
        let ctx = seo_context(doc.seo.as_ref());
        assert_eq!(ctx[0].value, "Ancien");
        let p = json!({"title":"Ébéniste à Lyon — mobilier sur mesure","description":"Atelier lyonnais."});
        let (op, changes) = seo_operation(doc.seo.as_ref(), &ctx, p.as_object().unwrap()).unwrap();
        assert_eq!(changes.len(), 2);
        let Operation::SetSeo { seo } = op else {
            panic!("expected set_seo")
        };
        assert_eq!(seo.canonical.as_deref(), Some("https://example.org/"));
        assert_eq!(seo.description.as_deref(), Some("Atelier lyonnais."));
        let long = json!({"description": "x".repeat(SEO_DESCRIPTION_MAX + 1)});
        assert_eq!(
            seo_operation(None, &ctx, long.as_object().unwrap())
                .unwrap_err()
                .code(),
            "too_long"
        );
        assert_eq!(
            seo_operation(None, &ctx, json!({"robots":"noindex"}).as_object().unwrap())
                .unwrap_err()
                .code(),
            "field_not_allowed"
        );
        let empty: Document =
            serde_json::from_value(json!({"component":"page","schemaVersion":1,"fields":{}}))
                .unwrap();
        assert_eq!(
            page_text(&empty, &reg).unwrap_err().code(),
            "no_source_text"
        );
    }
}
