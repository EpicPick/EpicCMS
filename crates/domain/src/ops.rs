//! Structured mutations of a document, addressed by stable block ids.
//! Shared by the visual editor (via REST), the MCP tools and tests.
use crate::document::{Document, Seo, default_fields};
use crate::schema::ComponentSchema;
use crate::style::BlockStyle;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    /// Sets a field on a block (or on the root when `block_id` is absent). `null` clears it.
    SetField {
        #[serde(default)]
        block_id: Option<Uuid>,
        field: String,
        value: Value,
    },
    /// Merges several fields into a block (or the root).
    UpdateBlock {
        #[serde(default)]
        block_id: Option<Uuid>,
        fields: Map<String, Value>,
    },
    /// Inserts a new block into a `blocks` field of the root or of a parent block.
    AddBlock {
        #[serde(default)]
        parent_id: Option<Uuid>,
        field: String,
        #[serde(default)]
        index: Option<usize>,
        block: NewBlock,
    },
    MoveBlock {
        block_id: Uuid,
        #[serde(default)]
        parent_id: Option<Uuid>,
        field: String,
        #[serde(default)]
        index: Option<usize>,
    },
    RemoveBlock {
        block_id: Uuid,
    },
    DuplicateBlock {
        block_id: Uuid,
    },
    /// Sets the presentation of a block. An absent or empty style removes it.
    SetStyle {
        block_id: Uuid,
        #[serde(default)]
        style: Option<BlockStyle>,
    },
    SetSeo {
        seo: Seo,
    },
}

impl Operation {
    pub fn is_destructive(&self) -> bool {
        matches!(self, Operation::RemoveBlock { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewBlock {
    pub component: String,
    #[serde(default)]
    pub schema_version: Option<i32>,
    #[serde(default)]
    pub fields: Map<String, Value>,
    /// Optional client-generated id (the editor creates ids locally).
    #[serde(default)]
    pub id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<BlockStyle>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[error("operation {index} ({op}): {message}")]
pub struct OpError {
    pub index: usize,
    pub op: String,
    pub code: String,
    pub message: String,
}

/// Provides the latest schema of a component (used for new blocks).
pub trait LatestSchemas {
    fn latest(&self, key: &str) -> Option<&ComponentSchema>;
}

/// Summary of the effect of applied operations.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct OpsOutcome {
    /// Ids of blocks created (add/duplicate), in order.
    pub created_blocks: Vec<Uuid>,
}

/// Applies `ops` in order on a copy of `doc`. Either all succeed or an error is returned.
/// The resulting document must still be validated by the caller.
pub fn apply(
    doc: &Document,
    ops: &[Operation],
    schemas: &dyn LatestSchemas,
) -> Result<(Document, OpsOutcome), OpError> {
    let mut d = doc.clone();
    let mut outcome = OpsOutcome::default();
    for (index, op) in ops.iter().enumerate() {
        let name = op_name(op);
        let err = |code: &str, message: String| OpError {
            index,
            op: name.to_string(),
            code: code.to_string(),
            message,
        };
        match op {
            Operation::SetField {
                block_id,
                field,
                value,
            } => {
                let fields = target_fields(&mut d, *block_id)
                    .ok_or_else(|| err("block_not_found", not_found(block_id)))?;
                if value.is_null() {
                    fields.remove(field);
                } else {
                    fields.insert(field.clone(), value.clone());
                }
            }
            Operation::UpdateBlock {
                block_id,
                fields: patch,
            } => {
                let fields = target_fields(&mut d, *block_id)
                    .ok_or_else(|| err("block_not_found", not_found(block_id)))?;
                for (k, v) in patch {
                    if v.is_null() {
                        fields.remove(k);
                    } else {
                        fields.insert(k.clone(), v.clone());
                    }
                }
            }
            Operation::AddBlock {
                parent_id,
                field,
                index: at,
                block,
            } => {
                let schema = schemas.latest(&block.component).ok_or_else(|| {
                    err(
                        "unknown_component",
                        format!("component `{}` does not exist", block.component),
                    )
                })?;
                let version = block.schema_version.unwrap_or(schema.version);
                let mut fields = if version == schema.version {
                    default_fields(schema)
                } else {
                    Map::new()
                };
                for (k, v) in &block.fields {
                    fields.insert(k.clone(), v.clone());
                }
                let id = block.id.unwrap_or_else(Uuid::now_v7);
                if contains_block(&d, id) {
                    return Err(err(
                        "duplicate_block_id",
                        format!("block id {id} already exists"),
                    ));
                }
                let mut value = serde_json::json!({
                    "id": id, "component": block.component, "schemaVersion": version, "fields": fields
                });
                if let Some(style) = block.style.filter(|s| !s.is_empty()) {
                    value["style"] = serde_json::json!(style);
                }
                let arr = target_array(&mut d, *parent_id, field)
                    .map_err(|m| err("invalid_target", m))?;
                let pos = at.unwrap_or(arr.len()).min(arr.len());
                arr.insert(pos, value);
                outcome.created_blocks.push(id);
            }
            Operation::MoveBlock {
                block_id,
                parent_id,
                field,
                index: at,
            } => {
                if Some(*block_id) == *parent_id {
                    return Err(err(
                        "invalid_target",
                        "a block cannot be moved into itself".into(),
                    ));
                }
                let mut snapshot = d.clone();
                let removed = remove_block(&mut snapshot.fields, *block_id)
                    .ok_or_else(|| err("block_not_found", not_found(&Some(*block_id))))?;
                let arr = target_array(&mut snapshot, *parent_id, field).map_err(|_| {
                    err(
                        "invalid_target",
                        "target parent not found (or inside the moved block)".into(),
                    )
                })?;
                let pos = at.unwrap_or(arr.len()).min(arr.len());
                arr.insert(pos, removed);
                d = snapshot;
            }
            Operation::RemoveBlock { block_id } => {
                remove_block(&mut d.fields, *block_id)
                    .ok_or_else(|| err("block_not_found", not_found(&Some(*block_id))))?;
            }
            Operation::DuplicateBlock { block_id } => {
                let new_id = duplicate_block(&mut d.fields, *block_id)
                    .ok_or_else(|| err("block_not_found", not_found(&Some(*block_id))))?;
                outcome.created_blocks.push(new_id);
            }
            Operation::SetStyle { block_id, style } => {
                let block = find_block_mut(&mut d.fields, *block_id)
                    .ok_or_else(|| err("block_not_found", not_found(&Some(*block_id))))?;
                match style.filter(|s| !s.is_empty()) {
                    Some(s) => {
                        block.insert("style".into(), serde_json::json!(s));
                    }
                    None => {
                        block.remove("style");
                    }
                }
            }
            Operation::SetSeo { seo } => d.seo = Some(seo.clone()),
        }
    }
    Ok((d, outcome))
}

fn op_name(op: &Operation) -> &'static str {
    match op {
        Operation::SetField { .. } => "set_field",
        Operation::UpdateBlock { .. } => "update_block",
        Operation::AddBlock { .. } => "add_block",
        Operation::MoveBlock { .. } => "move_block",
        Operation::RemoveBlock { .. } => "remove_block",
        Operation::DuplicateBlock { .. } => "duplicate_block",
        Operation::SetStyle { .. } => "set_style",
        Operation::SetSeo { .. } => "set_seo",
    }
}

fn find_block_mut(fields: &mut Map<String, Value>, id: Uuid) -> Option<&mut Map<String, Value>> {
    fn walk(v: &mut Value, id: Uuid) -> Option<&mut Map<String, Value>> {
        if is_block(v) && block_id_of(v) == Some(id) {
            return v.as_object_mut();
        }
        match v {
            Value::Array(a) => a.iter_mut().find_map(|x| walk(x, id)),
            Value::Object(o) => o.values_mut().find_map(|x| walk(x, id)),
            _ => None,
        }
    }
    fields.values_mut().find_map(|v| walk(v, id))
}

fn not_found(id: &Option<Uuid>) -> String {
    match id {
        Some(id) => format!("block {id} not found"),
        None => "root not found".into(),
    }
}

fn is_block(v: &Value) -> bool {
    v.as_object().is_some_and(|o| {
        o.contains_key("id") && o.contains_key("component") && o.contains_key("fields")
    })
}

fn block_id_of(v: &Value) -> Option<Uuid> {
    v.get("id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
}

/// Finds a block anywhere in a field map (blocks may live in object fields too).
pub fn find_block(fields: &Map<String, Value>, id: Uuid) -> Option<&Value> {
    for v in fields.values() {
        if let Some(found) = find_in_value(v, id) {
            return Some(found);
        }
    }
    None
}

fn find_in_value(v: &Value, id: Uuid) -> Option<&Value> {
    match v {
        Value::Array(arr) => {
            for item in arr {
                if is_block(item) && block_id_of(item) == Some(id) {
                    return Some(item);
                }
                if let Some(f) = find_in_value(item, id) {
                    return Some(f);
                }
            }
            None
        }
        Value::Object(o) => {
            let inner = if is_block(v) { o.get("fields") } else { None };
            match inner {
                Some(Value::Object(f)) => find_block(f, id),
                _ => o.values().find_map(|x| find_in_value(x, id)),
            }
        }
        _ => None,
    }
}

fn find_block_fields_mut(
    fields: &mut Map<String, Value>,
    id: Uuid,
) -> Option<&mut Map<String, Value>> {
    for v in fields.values_mut() {
        if let Some(f) = find_fields_in_value_mut(v, id) {
            return Some(f);
        }
    }
    None
}

fn find_fields_in_value_mut(v: &mut Value, id: Uuid) -> Option<&mut Map<String, Value>> {
    if is_block(v) && block_id_of(v) == Some(id) {
        return v.get_mut("fields").and_then(Value::as_object_mut);
    }
    match v {
        Value::Array(arr) => arr.iter_mut().find_map(|x| find_fields_in_value_mut(x, id)),
        Value::Object(o) => o.values_mut().find_map(|x| find_fields_in_value_mut(x, id)),
        _ => None,
    }
}

fn contains_block(d: &Document, id: Uuid) -> bool {
    find_block(&d.fields, id).is_some()
}

fn target_fields(d: &mut Document, block_id: Option<Uuid>) -> Option<&mut Map<String, Value>> {
    match block_id {
        None => Some(&mut d.fields),
        Some(id) => find_block_fields_mut(&mut d.fields, id),
    }
}

fn target_array<'a>(
    d: &'a mut Document,
    parent: Option<Uuid>,
    field: &str,
) -> Result<&'a mut Vec<Value>, String> {
    let fields = target_fields(d, parent).ok_or_else(|| "parent block not found".to_string())?;
    let entry = fields
        .entry(field.to_string())
        .or_insert_with(|| Value::Array(vec![]));
    if entry.is_null() {
        *entry = Value::Array(vec![]);
    }
    entry
        .as_array_mut()
        .ok_or_else(|| format!("field `{field}` is not a blocks field"))
}

fn remove_block(fields: &mut Map<String, Value>, id: Uuid) -> Option<Value> {
    for v in fields.values_mut() {
        if let Some(r) = remove_in_value(v, id) {
            return Some(r);
        }
    }
    None
}

fn remove_in_value(v: &mut Value, id: Uuid) -> Option<Value> {
    match v {
        Value::Array(arr) => {
            if let Some(pos) = arr
                .iter()
                .position(|x| is_block(x) && block_id_of(x) == Some(id))
            {
                return Some(arr.remove(pos));
            }
            arr.iter_mut().find_map(|x| remove_in_value(x, id))
        }
        Value::Object(o) => o.values_mut().find_map(|x| remove_in_value(x, id)),
        _ => None,
    }
}

fn duplicate_block(fields: &mut Map<String, Value>, id: Uuid) -> Option<Uuid> {
    for v in fields.values_mut() {
        if let Some(r) = duplicate_in_value(v, id) {
            return Some(r);
        }
    }
    None
}

fn duplicate_in_value(v: &mut Value, id: Uuid) -> Option<Uuid> {
    match v {
        Value::Array(arr) => {
            if let Some(pos) = arr
                .iter()
                .position(|x| is_block(x) && block_id_of(x) == Some(id))
            {
                let mut copy = arr[pos].clone();
                reassign_ids(&mut copy);
                let new_id = block_id_of(&copy)?;
                arr.insert(pos + 1, copy);
                return Some(new_id);
            }
            arr.iter_mut().find_map(|x| duplicate_in_value(x, id))
        }
        Value::Object(o) => o.values_mut().find_map(|x| duplicate_in_value(x, id)),
        _ => None,
    }
}

/// Gives fresh ids to a block and all its descendants.
pub fn reassign_ids(v: &mut Value) {
    if is_block(v)
        && let Some(o) = v.as_object_mut()
    {
        o.insert("id".into(), Value::String(Uuid::now_v7().to_string()));
    }
    match v {
        Value::Array(arr) => arr.iter_mut().for_each(reassign_ids),
        Value::Object(o) => o.values_mut().for_each(reassign_ids),
        _ => {}
    }
}

/// Flattened view of the block tree (for editors and diff).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BlockPosition {
    pub id: Uuid,
    pub component: String,
    pub parent_id: Option<Uuid>,
    pub field: String,
    pub index: usize,
    pub depth: usize,
}

pub fn block_positions(doc: &Document) -> Vec<BlockPosition> {
    let mut out = Vec::new();
    walk_fields(&doc.fields, None, 0, &mut out);
    out
}

fn walk_fields(
    fields: &Map<String, Value>,
    parent: Option<Uuid>,
    depth: usize,
    out: &mut Vec<BlockPosition>,
) {
    for (key, v) in fields {
        walk_value(v, key, parent, depth, out);
    }
}

fn walk_value(
    v: &Value,
    field: &str,
    parent: Option<Uuid>,
    depth: usize,
    out: &mut Vec<BlockPosition>,
) {
    match v {
        Value::Array(arr) => {
            for (i, item) in arr.iter().enumerate() {
                if is_block(item) {
                    if let Some(id) = block_id_of(item) {
                        out.push(BlockPosition {
                            id,
                            component: item
                                .get("component")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            parent_id: parent,
                            field: field.to_string(),
                            index: i,
                            depth,
                        });
                        if let Some(Value::Object(f)) = item.get("fields") {
                            walk_fields(f, Some(id), depth + 1, out);
                        }
                    }
                } else {
                    walk_value(item, field, parent, depth, out);
                }
            }
        }
        Value::Object(o) => {
            for x in o.values() {
                walk_value(x, field, parent, depth, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::tests::{registry, sample_doc};
    use crate::document::validate_document;
    use std::collections::HashMap;

    struct Latest(HashMap<(String, i32), ComponentSchema>);
    impl LatestSchemas for Latest {
        fn latest(&self, key: &str) -> Option<&ComponentSchema> {
            self.0
                .values()
                .filter(|s| s.key == key)
                .max_by_key(|s| s.version)
        }
    }

    fn id(n: u8) -> Uuid {
        Uuid::parse_str(&format!("0193f6c2-7a1e-7c3b-9a1e-0000000000{n:02}")).unwrap()
    }

    #[test]
    fn set_add_move_remove_duplicate() {
        let reg = registry();
        let latest = Latest(reg.clone());
        let doc = sample_doc();
        let ops: Vec<Operation> = serde_json::from_value(serde_json::json!([
            {"op":"set_field","block_id": id(1), "field":"title","value":"Nouveau titre"},
            {"op":"set_field","field":"title","value":"Racine"},
            {"op":"add_block","field":"body","index":0,"block":{"component":"text","fields":{}}},
            {"op":"move_block","block_id": id(4),"field":"body","index":0},
            {"op":"duplicate_block","block_id": id(3)},
            {"op":"remove_block","block_id": id(1)}
        ]))
        .unwrap();
        let (d, outcome) = apply(&doc, &ops, &latest).unwrap();
        assert_eq!(outcome.created_blocks.len(), 2);
        assert_eq!(d.fields["title"], "Racine");
        let pos = block_positions(&d);
        let body: Vec<_> = pos
            .iter()
            .filter(|p| p.parent_id.is_none())
            .map(|p| p.component.as_str())
            .collect();
        assert_eq!(body, vec!["text", "text", "cards"]);
        assert_eq!(pos.iter().filter(|p| p.component == "card").count(), 2);
        assert!(find_block(&d.fields, id(1)).is_none());
        let (issues, _) = validate_document(&d, &reg);
        assert!(issues.is_empty(), "{issues:?}");
        // original untouched
        assert!(find_block(&doc.fields, id(1)).is_some());
    }

    #[test]
    fn errors_are_atomic() {
        let latest = Latest(registry());
        let doc = sample_doc();
        let ops = vec![
            Operation::SetField {
                block_id: None,
                field: "title".into(),
                value: "x".into(),
            },
            Operation::RemoveBlock {
                block_id: Uuid::nil(),
            },
        ];
        let e = apply(&doc, &ops, &latest).unwrap_err();
        assert_eq!(e.index, 1);
        assert_eq!(e.code, "block_not_found");
        // cannot move a block inside its own descendant
        let e = apply(
            &doc,
            &[Operation::MoveBlock {
                block_id: id(2),
                parent_id: Some(id(3)),
                field: "items".into(),
                index: None,
            }],
            &latest,
        )
        .unwrap_err();
        assert_eq!(e.code, "invalid_target");
    }
}
