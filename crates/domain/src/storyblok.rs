//! Pure conversion of Storyblok component definitions and story payloads.
//! Story and asset identifiers are local placeholders until the import is applied.
use crate::{ComponentKind, ComponentSchema, Document, FieldKind, limits, text::slugify};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub fn key(name: &str) -> String {
    slugify(name).replace('-', "_")
}

pub fn schema(
    source: &Value,
    target: &str,
    warnings: &mut BTreeSet<String>,
) -> Result<ComponentSchema, String> {
    let name = source["name"].as_str().ok_or("Composant sans nom")?;
    let raw = source["schema"]
        .as_object()
        .ok_or_else(|| format!("{name} : schéma manquant"))?;
    let mut fields = Vec::new();
    let mut ordered: Vec<_> = raw.iter().collect();
    ordered.sort_by_key(|(_, f)| f["pos"].as_i64().unwrap_or(i64::MAX));
    for (field, f) in ordered {
        let kind = match f["type"].as_str().unwrap_or_default() {
            "text" => "text",
            "textarea" => "textarea",
            "richtext" => "richtext",
            "boolean" => "boolean",
            "number" => "decimal",
            "bloks" => "blocks",
            "asset" => "asset",
            "multiasset" => "assets",
            "multilink" => "link",
            "datetime" if f["disable_time"] == true => "date",
            "datetime" => "datetime",
            "option" if f["source"] == "internal_stories" => "relation",
            "options" if f["source"] == "internal_stories" => "relations",
            "option" | "options" if f["options"].is_array() => {
                if f["type"] == "option" {
                    "select"
                } else {
                    "multiselect"
                }
            }
            "section" | "tab" => continue,
            other => {
                warnings.insert(format!(
                    "{name}.{field} : type « {other} » non pris en charge, champ ignoré."
                ));
                continue;
            }
        };
        let mut def = json!({"key":key(field),"label":f["display_name"].as_str().unwrap_or(field),
            "type":kind,"required":f["required"]==true,"translatable":f["translatable"]!=false});
        if matches!(kind, "select" | "multiselect") {
            def["options"] = Value::Array(
                f["options"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|o| o["value"].clone())
                    .collect(),
            );
        }
        if kind == "blocks" && f["restrict_components"] == true {
            warnings.insert(format!(
                "{name}.{field} : vérifier les restrictions de blocs après import."
            ));
        }
        fields.push(def);
    }
    let kind = if source["is_root"] == true {
        ComponentKind::Root
    } else {
        ComponentKind::Nested
    };
    serde_json::from_value(json!({"key":target,"name":source["display_name"].as_str().filter(|s|!s.is_empty()).unwrap_or(name),
        "kind":kind,"version":1,"fields":fields})).map_err(|_|format!("{name} : définition invalide"))
}

#[derive(Default)]
pub struct Converter {
    pub generated_ids: BTreeSet<Uuid>,
    pub schemas: BTreeMap<String, ComponentSchema>,
    pub assets: BTreeMap<String, Uuid>,
    pub links: BTreeSet<Uuid>,
    pub warnings: BTreeSet<String>,
}

fn reference(value: &Value) -> Result<Uuid, String> {
    value
        .as_str()
        .or_else(|| value["uuid"].as_str())
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "Référence sans UUID valide".into())
}

impl Converter {
    pub fn document(&mut self, source: &Value) -> Result<Document, String> {
        self.convert(source, 0)
    }

    fn convert(&mut self, source: &Value, depth: usize) -> Result<Document, String> {
        if depth > limits::MAX_DEPTH {
            return Err("Trop de niveaux de blocs".into());
        }
        let name = source["component"]
            .as_str()
            .ok_or("Nom du composant absent")?;
        let schema = self
            .schemas
            .get(name)
            .ok_or_else(|| format!("Composant inconnu : {name}"))?
            .clone();
        if schema.kind.is_content_type() != (depth == 0) {
            return Err(format!("{name} : type racine ou bloc incompatible"));
        }
        let mut fields = serde_json::Map::new();
        for (k, v) in source.as_object().unwrap() {
            if k.starts_with('_') || k == "component" || v.is_null() || v == "" {
                continue;
            }
            let field = key(k);
            let Some(def) = schema.field(&field) else {
                self.warnings.insert(format!(
                    "{name}.{k} : valeur sans champ compatible, ignorée."
                ));
                continue;
            };
            if fields.contains_key(&field) {
                return Err(format!("{name}.{k} : clé en double"));
            }
            let value = match &def.kind {
                FieldKind::Blocks { .. } => {
                    let mut blocks = Vec::new();
                    for child in v.as_array().ok_or("Liste de blocs attendue")? {
                        let doc = self.convert(child, depth + 1)?;
                        let id = child["_uid"]
                            .as_str()
                            .and_then(|s| s.parse::<Uuid>().ok())
                            .unwrap_or_else(|| {
                                let id = Uuid::now_v7();
                                self.generated_ids.insert(id);
                                id
                            });
                        let mut block = doc.to_value();
                        block["id"] = json!(id);
                        blocks.push(block);
                    }
                    Value::Array(blocks)
                }
                FieldKind::Asset { .. } => {
                    if v["filename"].as_str().unwrap_or_default().is_empty() {
                        continue;
                    }
                    self.asset(v)?
                }
                FieldKind::Assets { .. } => Value::Array(
                    v.as_array()
                        .ok_or("Liste de médias attendue")?
                        .iter()
                        .map(|a| self.asset(a))
                        .collect::<Result<_, _>>()?,
                ),
                FieldKind::Link {} => {
                    let url = v["url"].as_str().unwrap_or_default();
                    let mut link = match v["linktype"].as_str() {
                        Some("story") if v["id"].as_str().is_some_and(|id| !id.is_empty()) => {
                            let id = self.link(&v["id"])?;
                            json!({"kind":"content","contentId":id})
                        }
                        Some("email") => {
                            json!({"kind":"url","url":format!("mailto:{}",v["email"].as_str().unwrap_or(url))})
                        }
                        _ if url.is_empty() => continue,
                        _ => json!({"kind":"url","url":url}),
                    };
                    if v["target"] == "_blank" {
                        link["newTab"] = json!(true)
                    }
                    if let Some(anchor) = v["anchor"].as_str() {
                        link["anchor"] = json!(anchor)
                    }
                    link
                }
                FieldKind::Relation { .. } => json!({"contentId":self.link(v)?}),
                FieldKind::Relations { .. } => {
                    let mut items = Vec::new();
                    for item in v.as_array().ok_or("Liste de relations attendue")? {
                        items.push(json!({"contentId":self.link(item)?}));
                    }
                    Value::Array(items)
                }
                FieldKind::Richtext { .. } => self.richtext(v)?,
                FieldKind::Decimal { .. } | FieldKind::Integer { .. } if v.is_string() => {
                    Value::Number(
                        v.as_str()
                            .unwrap()
                            .parse()
                            .map_err(|_| format!("{name}.{k} : nombre invalide"))?,
                    )
                }
                FieldKind::Date {} if v.is_string() => {
                    json!(v.as_str().unwrap().split([' ', 'T']).next())
                }
                FieldKind::Datetime {} if v.is_string() => {
                    let s = v.as_str().unwrap();
                    if let Ok(date) = time::PrimitiveDateTime::parse(
                        s,
                        time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]"),
                    ) {
                        self.warnings.insert(format!(
                            "{name}.{k} : heure sans fuseau interprétée en UTC."
                        ));
                        json!(
                            date.assume_utc()
                                .format(&time::format_description::well_known::Rfc3339)
                                .map_err(|e| e.to_string())?
                        )
                    } else {
                        v.clone()
                    }
                }
                _ => v.clone(),
            };
            fields.insert(field, value);
        }
        Ok(Document {
            component: schema.key,
            schema_version: schema.version,
            fields,
            seo: None,
        })
    }

    fn link(&mut self, v: &Value) -> Result<Uuid, String> {
        let id = reference(v)?;
        self.links.insert(id);
        Ok(id)
    }

    fn asset(&mut self, v: &Value) -> Result<Value, String> {
        let filename = v["filename"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("Nom de média absent")?;
        let id = self
            .assets
            .entry(filename.to_owned())
            .or_insert_with(Uuid::now_v7);
        let mut asset = json!({"assetId":id});
        if let Some(alt) = v["alt"].as_str() {
            asset["alt"] = json!(alt)
        }
        Ok(asset)
    }

    fn richtext(&mut self, v: &Value) -> Result<Value, String> {
        if v["type"] != "doc" {
            return Err("Document de texte riche attendu".into());
        }
        let mut blocks = Vec::new();
        for block in children(v)? {
            let kind = block["type"].as_str().unwrap_or_default();
            let node = match kind {
                "paragraph" => json!({"type":kind,"content":self.inlines(block)?}),
                "heading" => {
                    let level = block["attrs"]["level"].as_u64().unwrap_or(2);
                    if !(2..=4).contains(&level) {
                        self.warnings
                            .insert("Titre ramené à un niveau entre 2 et 4.".into());
                    }
                    json!({"type":kind,"level":level.clamp(2,4),"content":self.inlines(block)?})
                }
                "blockquote" => json!({"type":"quote","content":self.inlines(block)?}),
                "bullet_list" | "ordered_list" => {
                    let mut items = Vec::new();
                    for item in children(block)? {
                        if item["type"] != "list_item" {
                            return Err("Élément de liste invalide".into());
                        }
                        items.push(json!({"type":"list_item","content":self.inlines(item)?}));
                    }
                    json!({"type":kind,"content":items})
                }
                _ => return Err(format!("Bloc de texte riche non pris en charge : {kind}")),
            };
            blocks.push(node);
        }
        Ok(json!({"type":"doc","content":blocks}))
    }

    fn inlines(&mut self, node: &Value) -> Result<Vec<Value>, String> {
        let mut result = Vec::new();
        for item in children(node)? {
            match item["type"].as_str() {
                Some("paragraph") if node["type"] != "paragraph" => {
                    if !result.is_empty() {
                        result.push(json!({"type":"hard_break"}))
                    }
                    result.extend(self.inlines(item)?);
                }
                Some("hard_break") => result.push(json!({"type":"hard_break"})),
                Some("text") => {
                    let mut text = json!({"type":"text","text":item["text"]});
                    let mut marks = Vec::new();
                    let mut link = None;
                    for m in item["marks"].as_array().into_iter().flatten() {
                        match m["type"].as_str() {
                            Some("bold" | "italic" | "code") => marks.push(m["type"].clone()),
                            Some("link") => {
                                let attrs = &m["attrs"];
                                link = Some(if attrs["linktype"] == "story" {
                                    json!({"type":"link","contentId":self.link(&attrs["uuid"])?})
                                } else {
                                    json!({"type":"link","href":attrs["href"]})
                                });
                            }
                            _ => {
                                self.warnings.insert(
                                    "Mise en forme de texte non prise en charge, ignorée.".into(),
                                );
                            }
                        }
                    }
                    if !marks.is_empty() {
                        text["marks"] = Value::Array(marks)
                    }
                    if let Some(mut wrapper) = link {
                        wrapper["content"] = Value::Array(vec![text]);
                        text = wrapper;
                    }
                    result.push(text);
                }
                _ => return Err("Élément de texte riche non pris en charge".into()),
            }
        }
        Ok(result)
    }
}

fn children(v: &Value) -> Result<&[Value], String> {
    match &v["content"] {
        Value::Array(a) => Ok(a),
        Value::Null => Ok(&[]),
        _ => Err("Contenu de texte riche invalide".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn richtext_and_unsupported_fields_are_explicit() {
        let mut converter = Converter::default();
        let source = json!({"name":"story-page","is_root":true,"schema":{"body":{"type":"richtext"},"legacy":{"type":"custom"}}});
        let root = schema(&source, "page", &mut converter.warnings).unwrap();
        assert_eq!(converter.warnings.len(), 1);
        converter.schemas.insert("story-page".into(), root);
        let mut content = json!({"component":"story-page","body":{"type":"doc","content":[
            {"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Titre"}]},
            {"type":"bullet_list","content":[{"type":"list_item","content":[{"type":"paragraph","content":[{"type":"text","text":"Lien","marks":[{"type":"italic"},{"type":"link","attrs":{"href":"https://example.org"}}]}]}]}]}
        ]}});
        let doc = converter.document(&content).unwrap();
        let body = &doc.fields["body"];
        assert_eq!(body["content"][0]["level"], 2);
        assert_eq!(
            body["content"][1]["content"][0]["content"][0]["content"][0]["marks"][0],
            "italic"
        );
        let mut issues = vec![];
        crate::richtext::validate(body, "/body", None, &mut issues);
        assert!(issues.is_empty());
        content["body"]["content"][1]["type"] = json!("blok");
        assert!(converter.document(&content).is_err());
    }
}
