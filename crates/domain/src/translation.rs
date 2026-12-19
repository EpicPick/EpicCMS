//! Structure-preserving translation (F2).
//!
//! A document is cut into text segments (translatable text fields, richtext text nodes,
//! link labels, image alternative texts, SEO title and description), each addressed by
//! its JSON pointer. A model only returns one string per segment; the domain writes it
//! back at the same place. Blocks, block ids, media, link targets and every other value
//! therefore stay identical by construction.
//!
//! Existing translations are protected: when the target locale already exists, only the
//! segments whose text is still identical to the source (untranslated copies) are offered.
use crate::assistant::{AssistantError, FieldRewrite};
use crate::document::{Document, SchemaLookup};
use crate::ops::Operation;
use crate::schema::{FieldDef, FieldKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Total length of the segments sent to a model, in characters.
pub const MAX_TRANSLATION_CHARS: usize = 20_000;

/// One text to translate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    /// Short identifier given to the model (`s1`, `s2`…).
    pub id: String,
    /// JSON pointer of the text in the document value.
    pub pointer: String,
    /// Human label (`Hero › Titre`).
    pub label: String,
    pub multiline: bool,
    pub text: String,
}

impl Segment {
    /// Longest accepted translation: generous for languages that expand.
    pub fn max_length(&self) -> usize {
        self.text.chars().count() * 3 + 40
    }
}

/// All segments of a document, in reading order.
pub fn segments(doc: &Document, schemas: &dyn SchemaLookup) -> Vec<Segment> {
    let mut out = vec![];
    let value = doc.to_value();
    if let Some(schema) = schemas.get(&doc.component, doc.schema_version) {
        walk_fields(
            &schema.fields,
            &value["fields"],
            "/fields",
            &schema.name,
            schemas,
            &mut out,
            0,
        );
    }
    if let Some(seo) = &doc.seo {
        for (key, label, text) in [
            ("title", "Titre SEO", &seo.title),
            ("description", "Métadescription", &seo.description),
        ] {
            if let Some(t) = text.as_ref().filter(|t| !t.trim().is_empty()) {
                push(
                    &mut out,
                    format!("/seo/{key}"),
                    format!("SEO › {label}"),
                    false,
                    t,
                );
            }
        }
    }
    out
}

/// Segments still to translate in `target`: those whose text equals the text at the same
/// place in `source` (an untranslated copy). Others are kept as translated by a person.
/// Returns the segments to translate and the number of protected ones.
pub fn pending_segments(
    target: &Document,
    source: &Document,
    schemas: &dyn SchemaLookup,
) -> (Vec<Segment>, usize) {
    let source = source.to_value();
    let all = segments(target, schemas);
    let total = all.len();
    let pending: Vec<Segment> = all
        .into_iter()
        .filter(|s| source.pointer(&s.pointer).and_then(Value::as_str) == Some(s.text.as_str()))
        .enumerate()
        .map(|(i, s)| Segment {
            id: format!("s{}", i + 1),
            ..s
        })
        .collect();
    let protected = total - pending.len();
    (pending, protected)
}

fn push(out: &mut Vec<Segment>, pointer: String, label: String, multiline: bool, text: &str) {
    out.push(Segment {
        id: format!("s{}", out.len() + 1),
        pointer,
        label,
        multiline,
        text: text.to_string(),
    });
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn walk_fields(
    defs: &[FieldDef],
    fields: &Value,
    pointer: &str,
    owner: &str,
    schemas: &dyn SchemaLookup,
    out: &mut Vec<Segment>,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    for def in defs {
        let Some(v) = fields.get(&def.key) else {
            continue;
        };
        let p = format!("{pointer}/{}", escape(&def.key));
        let label = format!(
            "{owner} › {}",
            def.label.clone().unwrap_or_else(|| def.key.clone())
        );
        match &def.kind {
            FieldKind::Blocks { .. } => {
                for (i, b) in v.as_array().into_iter().flatten().enumerate() {
                    let (Some(key), Some(version)) = (
                        b.get("component").and_then(Value::as_str),
                        b.get("schemaVersion").and_then(Value::as_i64),
                    ) else {
                        continue;
                    };
                    if let Some(schema) = schemas.get(key, version as i32) {
                        walk_fields(
                            &schema.fields,
                            &b["fields"],
                            &format!("{p}/{i}/fields"),
                            &schema.name,
                            schemas,
                            out,
                            depth + 1,
                        );
                    }
                }
            }
            FieldKind::Object { fields: inner } if def.translatable => {
                walk_fields(inner, v, &p, &label, schemas, out, depth + 1);
            }
            _ if !def.translatable => {}
            FieldKind::Text { .. } | FieldKind::Textarea { .. } => {
                if let Some(t) = v.as_str().filter(|t| !t.trim().is_empty()) {
                    push(
                        out,
                        p,
                        label,
                        matches!(def.kind, FieldKind::Textarea { .. }),
                        t,
                    );
                }
            }
            FieldKind::Richtext { .. } => richtext(v, &p, &label, out, 0),
            FieldKind::Link {} => {
                if let Some(t) = v
                    .get("label")
                    .and_then(Value::as_str)
                    .filter(|t| !t.trim().is_empty())
                {
                    push(
                        out,
                        format!("{p}/label"),
                        format!("{label} (libellé)"),
                        false,
                        t,
                    );
                }
            }
            FieldKind::Asset { .. } => alt(v, &p, &label, out),
            FieldKind::Assets { .. } => {
                for (i, a) in v.as_array().into_iter().flatten().enumerate() {
                    alt(a, &format!("{p}/{i}"), &label, out);
                }
            }
            _ => {}
        }
    }
}

fn alt(v: &Value, pointer: &str, label: &str, out: &mut Vec<Segment>) {
    if let Some(t) = v
        .get("alt")
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
    {
        push(
            out,
            format!("{pointer}/alt"),
            format!("{label} (texte alternatif)"),
            false,
            t,
        );
    }
}

fn richtext(node: &Value, pointer: &str, label: &str, out: &mut Vec<Segment>, depth: usize) {
    if depth > 32 {
        return;
    }
    if node.get("type").and_then(Value::as_str) == Some("text") {
        if let Some(t) = node
            .get("text")
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty())
        {
            push(out, format!("{pointer}/text"), label.to_string(), false, t);
        }
        return;
    }
    for (i, child) in node
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        richtext(
            child,
            &format!("{pointer}/content/{i}"),
            label,
            out,
            depth + 1,
        );
    }
}

/// Checks a model answer (`segment id -> translation`) and returns the translated
/// document and the changed segments. Segments missing from the answer keep their text.
pub fn apply(
    doc: &Document,
    segments: &[Segment],
    answer: &Map<String, Value>,
) -> Result<(Document, Vec<FieldRewrite>), AssistantError> {
    let mut value = doc.to_value();
    let mut changes = vec![];
    for (id, v) in answer {
        let seg = segments
            .iter()
            .find(|s| &s.id == id)
            .ok_or_else(|| AssistantError::FieldNotAllowed(id.clone()))?;
        let text = v
            .as_str()
            .ok_or_else(|| AssistantError::NotText(id.clone()))?;
        // Single-line texts are kept as returned: a richtext text node may end with a
        // space before the next marked node.
        let text = if seg.multiline { text.trim() } else { text };
        if text
            .chars()
            .any(|c| c.is_control() && !(seg.multiline && (c == '\n' || c == '\t')))
        {
            return Err(AssistantError::ControlCharacters(seg.label.clone()));
        }
        if text.chars().count() > seg.max_length() {
            return Err(AssistantError::TooLong {
                field: seg.label.clone(),
                max: seg.max_length(),
            });
        }
        if text.trim().is_empty() {
            return Err(AssistantError::EmptyValue(seg.label.clone()));
        }
        if text == seg.text {
            continue;
        }
        let slot = value
            .pointer_mut(&seg.pointer)
            .ok_or_else(|| AssistantError::FieldNotAllowed(id.clone()))?;
        *slot = Value::String(text.to_string());
        changes.push(FieldRewrite {
            field: seg.id.clone(),
            before: seg.text.clone(),
            after: text.to_string(),
        });
    }
    if changes.is_empty() {
        return Err(AssistantError::NoChange);
    }
    changes.sort_by_key(|c| segments.iter().position(|s| s.id == c.field));
    let translated = Document::from_value(value).map_err(|_| AssistantError::NoChange)?;
    Ok((translated, changes))
}

/// Minimal operations turning `before` into `after` for the given changed pointers:
/// one `update_block` per block (or the root) whose fields changed, and `set_seo`.
pub fn operations(before: &Document, after: &Document, pointers: &[&str]) -> Vec<Operation> {
    let value = after.to_value();
    let mut owners: BTreeMap<Option<Uuid>, Vec<(String, Value)>> = BTreeMap::new();
    let mut seo = false;
    for pointer in pointers {
        if pointer.starts_with("/seo/") {
            seo = true;
            continue;
        }
        let tokens: Vec<&str> = pointer.split('/').skip(1).collect();
        // tokens: fields, key, [index, fields, key]...
        let (mut owner, mut field, mut base, mut i) =
            (None, tokens.get(1).copied(), String::from("/fields"), 2);
        while i + 2 < tokens.len()
            && tokens[i].parse::<usize>().is_ok()
            && tokens[i + 1] == "fields"
        {
            let block = value.pointer(&format!(
                "{base}/{}/{}",
                field.unwrap_or_default(),
                tokens[i]
            ));
            let id = block
                .and_then(|b| b.get("id"))
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok());
            let Some(id) = id else { break };
            owner = Some(id);
            base = format!("{base}/{}/{}/fields", field.unwrap_or_default(), tokens[i]);
            field = tokens.get(i + 2).copied();
            i += 3;
        }
        let Some(key) = field else { continue };
        let entry = owners.entry(owner).or_default();
        if !entry.iter().any(|(k, _)| k == key) {
            let unescaped = key.replace("~1", "/").replace("~0", "~");
            if let Some(v) = value.pointer(&format!("{base}/{key}")) {
                entry.push((unescaped, v.clone()));
            }
        }
    }
    let mut ops: Vec<Operation> = owners
        .into_iter()
        .map(|(block_id, fields)| Operation::UpdateBlock {
            block_id,
            fields: fields.into_iter().collect(),
        })
        .collect();
    if seo && after.seo != before.seo {
        ops.push(Operation::SetSeo {
            seo: after.seo.clone().unwrap_or_default(),
        });
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::ComponentSchema;
    use serde_json::json;
    use std::collections::HashMap;

    fn reg() -> HashMap<(String, i32), ComponentSchema> {
        let mut reg = HashMap::new();
        for s in [
            json!({"key":"page","kind":"root","name":"Page","fields":[
                {"key":"title","type":"text","label":"Titre"},
                {"key":"slug_hint","type":"text","translatable":false},
                {"key":"body","type":"blocks"}]}),
            json!({"key":"hero","kind":"nested","name":"Hero","fields":[
                {"key":"title","type":"text","label":"Titre"},
                {"key":"description","type":"richtext"},
                {"key":"image","type":"asset"},
                {"key":"cta","type":"link"},
                {"key":"variant","type":"select","options":["dark"]},
                {"key":"items","type":"blocks"}]}),
            json!({"key":"card","kind":"nested","name":"Carte","fields":[{"key":"title","type":"text"}]}),
        ] {
            let s: ComponentSchema = serde_json::from_value(s).unwrap();
            reg.insert((s.key.clone(), 1), s);
        }
        reg
    }

    fn doc() -> Document {
        serde_json::from_value(json!({"component":"page","schemaVersion":1,"fields":{
            "title":"Accueil","slug_hint":"accueil","body":[{"id":"0193f2a0-0000-7000-8000-000000000001","component":"hero","schemaVersion":1,"fields":{
                "title":"Bonjour","variant":"dark",
                "image":{"assetId":"0193f2a0-0000-7000-8000-0000000000aa","alt":"Établi"},
                "cta":{"kind":"url","url":"/services","label":"Nos services"},
                "description":{"type":"doc","content":[{"type":"paragraph","content":[
                    {"type":"text","text":"Du "},{"type":"text","text":"sur mesure","marks":["bold"]}]}]},
                "items":[{"id":"0193f2a0-0000-7000-8000-000000000002","component":"card","schemaVersion":1,"fields":{"title":"Carte"}}]}}]},
            "seo":{"title":"Atelier","robots":"index"}})).unwrap()
    }

    #[test]
    fn segments_cover_texts_and_skip_structure() {
        let segs = segments(&doc(), &reg());
        let texts: Vec<&str> = segs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Accueil",
                "Bonjour",
                "Du ",
                "sur mesure",
                "Établi",
                "Nos services",
                "Carte",
                "Atelier"
            ]
        );
        assert_eq!(
            segs[2].pointer,
            "/fields/body/0/fields/description/content/0/content/0/text"
        );
        assert_eq!(segs[1].label, "Hero › Titre");
        assert!(
            !texts.contains(&"accueil")
                && !texts.contains(&"dark")
                && !texts.contains(&"/services")
        );
    }

    #[test]
    fn apply_keeps_structure_and_builds_minimal_operations() {
        let d = doc();
        let segs = segments(&d, &reg());
        let answer = json!({"s2":"Hello","s3":"Made ","s4":"to measure","s6":"Our services","s7":"Card","s8":"Workshop"});
        let (t, changes) = apply(&d, &segs, answer.as_object().unwrap()).unwrap();
        assert_eq!(changes.len(), 6);
        let v = t.to_value();
        assert_eq!(
            v.pointer("/fields/body/0/fields/cta/url").unwrap(),
            "/services"
        );
        assert_eq!(
            v.pointer("/fields/body/0/fields/description/content/0/content/1/marks/0")
                .unwrap(),
            "bold"
        );
        assert_eq!(
            v.pointer("/fields/body/0/fields/image/assetId"),
            d.to_value().pointer("/fields/body/0/fields/image/assetId")
        );
        let pointers: Vec<&str> = changes
            .iter()
            .map(|c| {
                segs.iter()
                    .find(|s| s.id == c.field)
                    .unwrap()
                    .pointer
                    .as_str()
            })
            .collect();
        let ops = operations(&d, &t, &pointers);
        assert_eq!(ops.len(), 3, "{ops:?}");
        let hero = Uuid::parse_str("0193f2a0-0000-7000-8000-000000000001").unwrap();
        let card = Uuid::parse_str("0193f2a0-0000-7000-8000-000000000002").unwrap();
        let keys = |id| {
            ops.iter().find_map(|o| match o {
                Operation::UpdateBlock { block_id, fields } if *block_id == Some(id) => {
                    Some(fields.keys().cloned().collect::<Vec<_>>())
                }
                _ => None,
            })
        };
        assert_eq!(keys(hero).unwrap(), ["cta", "description", "title"]);
        assert_eq!(keys(card).unwrap(), ["title"]);
        let Some(Operation::SetSeo { seo }) = ops.last() else {
            panic!("set_seo")
        };
        assert_eq!(
            (seo.title.as_deref(), seo.robots.as_deref()),
            (Some("Workshop"), Some("index"))
        );
    }

    #[test]
    fn invalid_answers_and_protected_translations() {
        let d = doc();
        let segs = segments(&d, &reg());
        let check = |v: Value| {
            apply(&d, &segs, v.as_object().unwrap())
                .map(|_| ())
                .unwrap_err()
                .code()
        };
        assert_eq!(check(json!({"s99":"x"})), "field_not_allowed");
        assert_eq!(check(json!({"s1":1})), "not_text");
        assert_eq!(check(json!({"s1":"a\nb"})), "control_characters");
        assert_eq!(check(json!({"s1":"x".repeat(100)})), "too_long");
        assert_eq!(check(json!({"s1":" "})), "empty_value");
        assert_eq!(check(json!({"s1":"Accueil"})), "no_change");
        // A target where a person already translated the hero title.
        let mut target = d.to_value();
        *target.pointer_mut("/fields/body/0/fields/title").unwrap() = json!("Hello");
        let target = Document::from_value(target).unwrap();
        let (pending, protected) = pending_segments(&target, &d, &reg());
        assert_eq!(protected, 1);
        assert!(pending.iter().all(|s| s.text != "Hello"));
        assert_eq!(pending[0].id, "s1");
    }
}
