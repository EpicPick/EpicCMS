//! Reusable blocks. A *synchronised* block is a `synced_block` that points to a
//! `shared_block` content: readers receive the source block in its place, so sites
//! never see the reference. A *layout* keeps the structure of blocks without content.
use crate::document::SchemaLookup;
use crate::hash::sha256_hex;
use crate::schema::{ComponentSchema, FieldDef, FieldKind};
use serde_json::{Map, Value, json};
use uuid::Uuid;

/// Nested component placed in a page.
pub const SYNCED: &str = "synced_block";
/// Content type holding the single source block, in its `body`.
pub const SHARED: &str = "shared_block";

fn component(v: &Value) -> Option<&str> {
    v.get("component").and_then(Value::as_str)
}

/// Content targeted by a synchronised block.
pub fn source_of(block: &Value) -> Option<Uuid> {
    (component(block) == Some(SYNCED))
        .then(|| block.pointer("/fields/source/contentId")?.as_str())
        .flatten()
        .and_then(|s| Uuid::parse_str(s).ok())
}

/// A synchronised block pointing to `content`.
pub fn reference(content: Uuid) -> Map<String, Value> {
    Map::from_iter([("source".to_string(), json!({ "contentId": content }))])
}

/// Contents targeted by the synchronised blocks found anywhere in `fields`.
pub fn sources(fields: &Map<String, Value>) -> Vec<Uuid> {
    fn walk(v: &Value, out: &mut Vec<Uuid>) {
        if let Some(id) = source_of(v) {
            if !out.contains(&id) {
                out.push(id);
            }
            return;
        }
        match v {
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    fields.values().for_each(|v| walk(v, &mut out));
    out
}

/// Source block of a `shared_block` document.
pub fn shared_body(fields: &Map<String, Value>) -> Option<&Value> {
    fields.get("body")?.as_array()?.first()
}

/// Replaces every synchronised block by its source block. The result carries the id of
/// the page's block; nested blocks get ids derived from both, stable across calls and
/// unique when a source is used twice. Blocks without an available source are removed.
pub fn inline(fields: &mut Map<String, Value>, lookup: &dyn Fn(Uuid) -> Option<Value>) {
    fn walk(v: &mut Value, lookup: &dyn Fn(Uuid) -> Option<Value>) {
        match v {
            Value::Array(items) => {
                items.retain_mut(|item| {
                    if component(item) != Some(SYNCED) {
                        walk(item, lookup);
                        return true;
                    }
                    let id = item
                        .get("id")
                        .and_then(Value::as_str)
                        .and_then(|s| Uuid::parse_str(s).ok());
                    let source = source_of(item)
                        .and_then(lookup)
                        .filter(|b| component(b).is_some_and(|c| c != SYNCED));
                    match (id, source) {
                        (Some(id), Some(mut block)) => {
                            strip_synced(&mut block);
                            mark_experiments(&mut block);
                            derive_ids(&mut block, id);
                            block["id"] = json!(id);
                            *item = block;
                            true
                        }
                        _ => false,
                    }
                });
            }
            Value::Object(o) => o.values_mut().for_each(|x| walk(x, lookup)),
            _ => {}
        }
    }
    fields.values_mut().for_each(|v| walk(v, lookup));
}

/// One level only: a source never contains another synchronised block.
fn strip_synced(v: &mut Value) {
    match v {
        Value::Array(a) => {
            a.retain(|x| component(x) != Some(SYNCED));
            a.iter_mut().for_each(strip_synced);
        }
        Value::Object(o) => o.values_mut().for_each(strip_synced),
        _ => {}
    }
}

/// A test inside a shared block is the same test on every page.
fn mark_experiments(v: &mut Value) {
    crate::experiment::mark(v);
    match v {
        Value::Array(a) => a.iter_mut().for_each(mark_experiments),
        Value::Object(o) => o.values_mut().for_each(mark_experiments),
        _ => {}
    }
}

fn derive_ids(v: &mut Value, instance: Uuid) {
    if component(v).is_some()
        && let Some(id) = v.get("id").and_then(Value::as_str)
    {
        let hash = sha256_hex(format!("{instance}/{id}").as_bytes());
        let n = u128::from_str_radix(&hash[..32], 16).unwrap_or_default();
        v["id"] = json!(uuid::Builder::from_custom_bytes(n.to_be_bytes()).into_uuid());
    }
    match v {
        Value::Array(a) => a.iter_mut().for_each(|x| derive_ids(x, instance)),
        Value::Object(o) => o.values_mut().for_each(|x| derive_ids(x, instance)),
        _ => {}
    }
}

fn schema_of<'a>(block: &Value, schemas: &'a dyn SchemaLookup) -> Option<&'a ComponentSchema> {
    let version = block.get("schemaVersion")?.as_i64()? as i32;
    schemas.get(component(block)?, version)
}

/// Keeps the blocks and their display settings; removes texts, media, links and products.
/// Synchronised blocks stay linked: they belong to the structure.
pub fn to_layout(block: &mut Value, schemas: &dyn SchemaLookup) {
    if component(block) == Some(SYNCED) {
        return;
    }
    let Some(schema) = schema_of(block, schemas) else {
        return;
    };
    if let Some(fields) = block.get_mut("fields").and_then(Value::as_object_mut) {
        layout_fields(&schema.fields, fields, schemas);
    }
}

fn layout_fields(defs: &[FieldDef], fields: &mut Map<String, Value>, schemas: &dyn SchemaLookup) {
    fields.retain(|key, value| {
        let Some(def) = defs.iter().find(|d| &d.key == key) else {
            return false;
        };
        match &def.kind {
            FieldKind::Boolean {}
            | FieldKind::Select { .. }
            | FieldKind::Multiselect { .. }
            | FieldKind::Color {}
            | FieldKind::Integer { .. } => true,
            FieldKind::Blocks { .. } => {
                if let Some(items) = value.as_array_mut() {
                    items.iter_mut().for_each(|b| to_layout(b, schemas));
                }
                true
            }
            FieldKind::Object { fields: defs } => {
                if let Some(o) = value.as_object_mut() {
                    layout_fields(defs, o, schemas);
                }
                true
            }
            _ => false,
        }
    });
}

/// Fills the empty required (or label) texts of blocks with their field name, so that an
/// untouched layout stays visible in the editor preview. Never saved nor published.
pub fn placeholders(fields: &mut Map<String, Value>, schemas: &dyn SchemaLookup) {
    fn walk(v: &mut Value, schemas: &dyn SchemaLookup) {
        if let Some(schema) = schema_of(v, schemas)
            && let Some(fields) = v.get_mut("fields").and_then(Value::as_object_mut)
        {
            for def in &schema.fields {
                let empty = match fields.get(&def.key) {
                    None | Some(Value::Null) => true,
                    Some(Value::String(s)) => s.is_empty(),
                    _ => false,
                };
                if !empty || !(def.required || schema.preview_field.as_ref() == Some(&def.key)) {
                    continue;
                }
                let text = placeholder(def);
                match def.kind {
                    FieldKind::Text { .. } | FieldKind::Textarea { .. } => {
                        fields.insert(def.key.clone(), json!(text));
                    }
                    FieldKind::Richtext { .. } => {
                        fields.insert(
                            def.key.clone(),
                            json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":text}]}]}),
                        );
                    }
                    _ => {}
                }
            }
        }
        match v {
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, schemas)),
            Value::Object(o) => o.values_mut().for_each(|x| walk(x, schemas)),
            _ => {}
        }
    }
    fields.values_mut().for_each(|v| walk(v, schemas));
}

pub fn placeholder(def: &FieldDef) -> String {
    format!("[{}]", def.label.as_deref().unwrap_or(&def.key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn schemas() -> HashMap<(String, i32), ComponentSchema> {
        let list = json!([
            {"key":"cards","version":1,"kind":"nested","name":"Cartes","previewField":"heading","fields":[
                {"key":"heading","type":"text","label":"Titre"},
                {"key":"columns","type":"select","options":["2","3"]},
                {"key":"items","type":"blocks","allow":["card"]}]},
            {"key":"card","version":1,"kind":"nested","name":"Carte","fields":[
                {"key":"title","type":"text","label":"Titre","required":true},
                {"key":"body","type":"richtext","label":"Texte","required":true},
                {"key":"image","type":"asset"}]}
        ]);
        serde_json::from_value::<Vec<ComponentSchema>>(list)
            .unwrap()
            .into_iter()
            .map(|s| ((s.key.clone(), s.version), s))
            .collect()
    }

    fn cards() -> Value {
        json!({"id":Uuid::now_v7(),"component":"cards","schemaVersion":1,"fields":{
            "heading":"Nos offres","columns":"2","items":[
                {"id":Uuid::now_v7(),"component":"card","schemaVersion":1,
                 "fields":{"title":"A","image":{"assetId":Uuid::now_v7()}}}]}})
    }

    fn synced(id: Uuid, source: Uuid) -> Value {
        json!({"id":id,"component":SYNCED,"schemaVersion":1,"fields":reference(source)})
    }

    #[test]
    fn inline_replaces_references_with_unique_stable_ids() {
        let (a, b, source) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let block = cards();
        let page = Map::from_iter([(
            "body".to_string(),
            json!([
                synced(a, source),
                synced(b, source),
                synced(Uuid::now_v7(), Uuid::now_v7())
            ]),
        )]);
        assert_eq!(sources(&page).len(), 2);
        let run = || {
            let mut p = page.clone();
            inline(&mut p, &|id| (id == source).then(|| block.clone()));
            p
        };
        let out = run();
        assert_eq!(out, run());
        let body = out["body"].as_array().unwrap();
        assert_eq!(body.len(), 2, "missing sources are removed");
        assert_eq!(body[0]["id"], json!(a));
        assert_eq!(body[0]["fields"]["heading"], "Nos offres");
        assert_ne!(
            body[0]["fields"]["items"][0]["id"],
            body[1]["fields"]["items"][0]["id"]
        );
        assert!(sources(&out).is_empty());
    }

    #[test]
    fn a_source_cannot_bring_another_reference() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let mut nested = cards();
        nested["fields"]["items"] = json!([synced(Uuid::now_v7(), a)]);
        let mut page = Map::from_iter([("body".to_string(), json!([synced(b, a), synced(b, b)]))]);
        inline(&mut page, &|id| {
            Some(if id == a {
                nested.clone()
            } else {
                synced(Uuid::now_v7(), a)
            })
        });
        assert_eq!(page["body"].as_array().unwrap().len(), 1);
        assert_eq!(page["body"][0]["fields"]["items"], json!([]));
    }

    #[test]
    fn layouts_keep_structure_only_and_show_placeholders() {
        let reg = schemas();
        let mut block = cards();
        to_layout(&mut block, &reg);
        assert_eq!(block["fields"]["columns"], "2");
        assert!(block["fields"].get("heading").is_none());
        assert_eq!(block["fields"]["items"][0]["fields"], json!({}));
        let mut fields = Map::from_iter([("body".to_string(), json!([block]))]);
        placeholders(&mut fields, &reg);
        assert_eq!(fields["body"][0]["fields"]["heading"], "[Titre]");
        let card = &fields["body"][0]["fields"]["items"][0]["fields"];
        assert_eq!(card["title"], "[Titre]");
        assert_eq!(card["body"]["content"][0]["content"][0]["text"], "[Texte]");
        let mut link = synced(Uuid::now_v7(), Uuid::now_v7());
        let before = link.clone();
        to_layout(&mut link, &reg);
        assert_eq!(link, before);
    }
}
