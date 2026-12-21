//! Structural diff between two documents, keyed by stable block ids.
use crate::document::Document;
use crate::ops::{block_positions, find_block};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentDiff {
    pub root_fields: Vec<FieldChange>,
    pub blocks_added: Vec<BlockRef>,
    pub blocks_removed: Vec<BlockRef>,
    pub blocks_moved: Vec<BlockMove>,
    pub blocks_changed: Vec<BlockChange>,
    pub seo_changed: bool,
    pub schema_changed: bool,
}

impl DocumentDiff {
    pub fn is_empty(&self) -> bool {
        self.root_fields.is_empty()
            && self.blocks_added.is_empty()
            && self.blocks_removed.is_empty()
            && self.blocks_moved.is_empty()
            && self.blocks_changed.is_empty()
            && !self.seo_changed
            && !self.schema_changed
    }

    /// Short human readable summary ("2 fields changed, 1 block added").
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        let changed_fields = self.root_fields.len()
            + self
                .blocks_changed
                .iter()
                .map(|b| b.fields.len())
                .sum::<usize>();
        if changed_fields > 0 {
            parts.push(format!("{changed_fields} field(s) changed"));
        }
        for (n, label) in [
            (self.blocks_added.len(), "added"),
            (self.blocks_removed.len(), "removed"),
            (self.blocks_moved.len(), "moved"),
        ] {
            if n > 0 {
                parts.push(format!("{n} block(s) {label}"));
            }
        }
        if self.seo_changed {
            parts.push("SEO changed".into());
        }
        if self.schema_changed {
            parts.push("schema version changed".into());
        }
        if parts.is_empty() {
            "no changes".into()
        } else {
            parts.join(", ")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldChange {
    pub field: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockRef {
    pub id: Uuid,
    pub component: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockMove {
    pub id: Uuid,
    pub component: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockChange {
    pub id: Uuid,
    pub component: String,
    pub fields: Vec<FieldChange>,
}

fn is_block_array(v: &Value) -> bool {
    v.as_array().is_some_and(|a| {
        !a.is_empty()
            && a.iter()
                .all(|x| x.get("id").is_some() && x.get("component").is_some())
    })
}

fn scalar_fields(fields: &Map<String, Value>) -> Map<String, Value> {
    fields
        .iter()
        .filter(|(_, v)| !is_block_array(v))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn diff_fields(a: &Map<String, Value>, b: &Map<String, Value>) -> Vec<FieldChange> {
    let a = scalar_fields(a);
    let b = scalar_fields(b);
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    keys.into_iter()
        .filter(|k| a.get(*k) != b.get(*k))
        .map(|k| FieldChange {
            field: k.clone(),
            before: a.get(k).cloned(),
            after: b.get(k).cloned(),
        })
        .collect()
}

pub fn diff_documents(before: &Document, after: &Document) -> DocumentDiff {
    let mut d = DocumentDiff {
        root_fields: diff_fields(&before.fields, &after.fields),
        seo_changed: before.seo != after.seo,
        schema_changed: before.component != after.component
            || before.schema_version != after.schema_version,
        ..Default::default()
    };
    let pa = block_positions(before);
    let pb = block_positions(after);
    let loc = |p: &crate::ops::BlockPosition| {
        format!(
            "{}/{}[{}]",
            p.parent_id
                .map(|x| x.to_string())
                .unwrap_or_else(|| "root".into()),
            p.field,
            p.index
        )
    };
    for p in &pa {
        match pb.iter().find(|q| q.id == p.id) {
            None => d.blocks_removed.push(BlockRef {
                id: p.id,
                component: p.component.clone(),
            }),
            Some(q) => {
                if p.parent_id != q.parent_id || p.field != q.field || p.index != q.index {
                    d.blocks_moved.push(BlockMove {
                        id: p.id,
                        component: p.component.clone(),
                        from: loc(p),
                        to: loc(q),
                    });
                }
                let fa = find_block(&before.fields, p.id)
                    .and_then(|v| v.get("fields"))
                    .and_then(Value::as_object);
                let fb = find_block(&after.fields, p.id)
                    .and_then(|v| v.get("fields"))
                    .and_then(Value::as_object);
                if let (Some(fa), Some(fb)) = (fa, fb) {
                    let mut fields = diff_fields(fa, fb);
                    let style = |d: &Document| {
                        find_block(&d.fields, p.id).and_then(|v| v.get("style").cloned())
                    };
                    let (sa, sb) = (style(before), style(after));
                    if sa != sb {
                        fields.push(FieldChange {
                            field: "style".into(),
                            before: sa,
                            after: sb,
                        });
                    }
                    if !fields.is_empty() {
                        d.blocks_changed.push(BlockChange {
                            id: p.id,
                            component: p.component.clone(),
                            fields,
                        });
                    }
                }
            }
        }
    }
    for q in &pb {
        if !pa.iter().any(|p| p.id == q.id) {
            d.blocks_added.push(BlockRef {
                id: q.id,
                component: q.component.clone(),
            });
        }
    }
    // Moves caused only by insertions/removals before a block are noise: keep moves
    // where the parent/field changed or the relative order among surviving blocks changed.
    let survivors_a: Vec<Uuid> = pa
        .iter()
        .filter(|p| pb.iter().any(|q| q.id == p.id))
        .map(|p| p.id)
        .collect();
    let survivors_b: Vec<Uuid> = pb
        .iter()
        .filter(|q| pa.iter().any(|p| p.id == q.id))
        .map(|q| q.id)
        .collect();
    d.blocks_moved.retain(|m| {
        let p = pa.iter().find(|p| p.id == m.id);
        let q = pb.iter().find(|q| q.id == m.id);
        match (p, q) {
            (Some(p), Some(q)) if p.parent_id == q.parent_id && p.field == q.field => {
                let ia = survivors_a
                    .iter()
                    .filter(|x| {
                        pa.iter().any(|y| {
                            y.id == **x && y.parent_id == p.parent_id && y.field == p.field
                        })
                    })
                    .position(|x| *x == m.id);
                let ib = survivors_b
                    .iter()
                    .filter(|x| {
                        pb.iter().any(|y| {
                            y.id == **x && y.parent_id == q.parent_id && y.field == q.field
                        })
                    })
                    .position(|x| *x == m.id);
                ia != ib
            }
            _ => true,
        }
    });
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::tests::sample_doc;
    use serde_json::json;

    #[test]
    fn detects_changes() {
        let a = sample_doc();
        let mut b = a.clone();
        b.fields.insert("title".into(), json!("Autre"));
        let body = b.fields.get_mut("body").unwrap().as_array_mut().unwrap();
        body[0]["fields"]["title"] = json!("Changed");
        let text = body.remove(2);
        body.insert(0, text);
        body.push(json!({"id":"0193f6c2-7a1e-7c3b-9a1e-0000000000ff","component":"text","schemaVersion":1,"fields":{}}));
        let d = diff_documents(&a, &b);
        assert_eq!(d.root_fields.len(), 1);
        assert_eq!(d.blocks_changed.len(), 1);
        assert_eq!(d.blocks_added.len(), 1);
        assert!(!d.blocks_moved.is_empty());
        assert!(d.summary().contains("1 block(s) added"));
        assert!(diff_documents(&a, &a).is_empty());
    }

    #[test]
    fn insertion_is_not_a_move() {
        let a = sample_doc();
        let mut b = a.clone();
        let body = b.fields.get_mut("body").unwrap().as_array_mut().unwrap();
        body.insert(0, json!({"id":"0193f6c2-7a1e-7c3b-9a1e-0000000000fe","component":"text","schemaVersion":1,"fields":{}}));
        let d = diff_documents(&a, &b);
        assert_eq!(d.blocks_added.len(), 1);
        assert!(d.blocks_moved.is_empty(), "{:?}", d.blocks_moved);
    }
}
