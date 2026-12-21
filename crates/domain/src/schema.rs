//! Dynamic component schemas.
//!
//! A component associates an immutable technical key, a readable name, a version and a
//! list of typed fields. Schemas contain no executable code.
use crate::document::ValidationIssue;
use crate::limits;
use crate::text::is_valid_key;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

/// Root components are content types (page, article), nested components are blocks,
/// global components are reusable contents referenced from several pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentKind {
    Root,
    Nested,
    Global,
}

impl ComponentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ComponentKind::Root => "root",
            ComponentKind::Nested => "nested",
            ComponentKind::Global => "global",
        }
    }
    /// Whether a content item can be created with this component as its type.
    pub fn is_content_type(self) -> bool {
        matches!(self, ComponentKind::Root | ComponentKind::Global)
    }
}

impl std::str::FromStr for ComponentKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "root" => Ok(Self::Root),
            "nested" => Ok(Self::Nested),
            "global" => Ok(Self::Global),
            _ => Err(format!("unknown component kind `{s}`")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentSchema {
    pub key: String,
    /// Assigned by the server when a version is created.
    #[serde(default)]
    pub version: i32,
    pub kind: ComponentKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Field used as the label of a block in the editor tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_field: Option<String>,
    #[serde(default)]
    pub fields: Vec<FieldDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldDef {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default = "default_true")]
    pub translatable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(flatten)]
    pub kind: FieldKind,
}

fn default_true() -> bool {
    true
}

/// Field types and their type-specific constraints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum FieldKind {
    Text {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_length: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_length: Option<usize>,
    },
    Textarea {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_length: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_length: Option<usize>,
    },
    Richtext {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_length: Option<usize>,
    },
    Integer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<i64>,
    },
    Decimal {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    Boolean {},
    Date {},
    Datetime {},
    Select {
        options: Vec<String>,
    },
    Multiselect {
        options: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_items: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_items: Option<usize>,
    },
    Color {},
    Asset {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        accept: Vec<String>,
    },
    Assets {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        accept: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_items: Option<usize>,
    },
    Link {},
    /// A product of the connected shop (ADR-010): only its reference is stored.
    Product {},
    /// A category of the connected shop (ADR-010): only its reference is stored.
    Category {},
    Relation {
        /// Allowed content types (root/global component keys). Empty = any.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        to: Vec<String>,
    },
    Relations {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        to: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_items: Option<usize>,
    },
    Blocks {
        /// Allowed nested component keys. Empty = any nested component.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        allow: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_items: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_items: Option<usize>,
    },
    Object {
        fields: Vec<FieldDef>,
    },
    /// Any JSON value, edited by a page of the site shown in the inspector (ADR-016).
    Custom {
        /// Absolute http(s) URL, or a path on the origin of the space's preview URL.
        url: String,
        /// Free settings handed to that page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settings: Option<Value>,
    },
}

/// Address of a custom field editor. Its origin must also be allowed by the space.
pub fn valid_editor_url(url: &str) -> bool {
    let clean = url.len() <= 500
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '\\' | '@' | '#'));
    let absolute = ["https://", "http://"].iter().any(|s| url.starts_with(s))
        && crate::text::url_origin(url).is_some();
    clean && (absolute || (url.starts_with('/') && !url.starts_with("//")))
}

impl FieldKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            FieldKind::Text { .. } => "text",
            FieldKind::Textarea { .. } => "textarea",
            FieldKind::Richtext { .. } => "richtext",
            FieldKind::Integer { .. } => "integer",
            FieldKind::Decimal { .. } => "decimal",
            FieldKind::Boolean {} => "boolean",
            FieldKind::Date {} => "date",
            FieldKind::Datetime {} => "datetime",
            FieldKind::Select { .. } => "select",
            FieldKind::Multiselect { .. } => "multiselect",
            FieldKind::Color {} => "color",
            FieldKind::Asset { .. } => "asset",
            FieldKind::Assets { .. } => "assets",
            FieldKind::Link {} => "link",
            FieldKind::Product {} => "product",
            FieldKind::Category {} => "category",
            FieldKind::Relation { .. } => "relation",
            FieldKind::Relations { .. } => "relations",
            FieldKind::Blocks { .. } => "blocks",
            FieldKind::Object { .. } => "object",
            FieldKind::Custom { .. } => "custom",
        }
    }

    /// All field type names supported by the MVP.
    pub const TYPE_NAMES: [&'static str; 21] = [
        "text",
        "textarea",
        "richtext",
        "integer",
        "decimal",
        "boolean",
        "date",
        "datetime",
        "select",
        "multiselect",
        "color",
        "asset",
        "assets",
        "link",
        "product",
        "category",
        "relation",
        "relations",
        "blocks",
        "object",
        "custom",
    ];
}

impl ComponentSchema {
    pub fn field(&self, key: &str) -> Option<&FieldDef> {
        self.fields.iter().find(|f| f.key == key)
    }

    /// Structural validation of a schema definition (independent of other components).
    pub fn validate(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_valid_key(&self.key) {
            issues.push(ValidationIssue::new(
                "/key",
                "invalid_key",
                "component key must match [a-z][a-z0-9_]{0,63}",
            ));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 120 {
            issues.push(ValidationIssue::new(
                "/name",
                "invalid_name",
                "name must be 1-120 characters",
            ));
        }
        if let Some(pf) = &self.preview_field
            && self.field(pf).is_none()
        {
            issues.push(ValidationIssue::new(
                "/previewField",
                "unknown_field",
                format!("preview field `{pf}` does not exist"),
            ));
        }
        validate_fields(&self.fields, "/fields", 0, &mut issues);
        issues
    }

    /// Nested component keys referenced by `blocks` fields (for dependency checks).
    pub fn referenced_components(&self) -> HashSet<String> {
        let mut set = HashSet::new();
        collect_refs(&self.fields, &mut set);
        set
    }
}

fn collect_refs(fields: &[FieldDef], set: &mut HashSet<String>) {
    for f in fields {
        match &f.kind {
            FieldKind::Blocks { allow, .. } => set.extend(allow.iter().cloned()),
            FieldKind::Object { fields } => collect_refs(fields, set),
            _ => {}
        }
    }
}

fn validate_fields(
    fields: &[FieldDef],
    base: &str,
    depth: usize,
    issues: &mut Vec<ValidationIssue>,
) {
    if depth > limits::MAX_DEPTH {
        issues.push(ValidationIssue::new(
            base,
            "too_deep",
            "object fields are nested too deeply",
        ));
        return;
    }
    if fields.len() > limits::MAX_FIELDS {
        issues.push(ValidationIssue::new(
            base,
            "too_many_fields",
            format!("at most {} fields", limits::MAX_FIELDS),
        ));
    }
    let mut seen = HashSet::new();
    for (i, f) in fields.iter().enumerate() {
        let path = format!("{base}/{i}");
        if !is_valid_key(&f.key) {
            issues.push(ValidationIssue::new(
                format!("{path}/key"),
                "invalid_key",
                format!("field key `{}` must match [a-z][a-z0-9_]{{0,63}}", f.key),
            ));
        }
        if matches!(f.key.as_str(), "id" | "component" | "schema_version") {
            issues.push(ValidationIssue::new(
                format!("{path}/key"),
                "reserved_key",
                format!("field key `{}` is reserved", f.key),
            ));
        }
        if !seen.insert(f.key.clone()) {
            issues.push(ValidationIssue::new(
                format!("{path}/key"),
                "duplicate_key",
                format!("duplicate field key `{}`", f.key),
            ));
        }
        match &f.kind {
            FieldKind::Text {
                min_length,
                max_length,
            }
            | FieldKind::Textarea {
                min_length,
                max_length,
            } => {
                if let (Some(a), Some(b)) = (min_length, max_length)
                    && a > b
                {
                    issues.push(ValidationIssue::new(
                        &path,
                        "invalid_range",
                        "minLength > maxLength",
                    ));
                }
            }
            FieldKind::Integer {
                min: Some(a),
                max: Some(b),
            } if a > b => {
                issues.push(ValidationIssue::new(&path, "invalid_range", "min > max"));
            }
            FieldKind::Decimal {
                min: Some(a),
                max: Some(b),
            } if a > b => {
                issues.push(ValidationIssue::new(&path, "invalid_range", "min > max"));
            }
            FieldKind::Select { options } | FieldKind::Multiselect { options, .. } => {
                if options.is_empty() {
                    issues.push(ValidationIssue::new(
                        &path,
                        "missing_options",
                        "select needs at least one option",
                    ));
                }
                let uniq: HashSet<_> = options.iter().collect();
                if uniq.len() != options.len() {
                    issues.push(ValidationIssue::new(
                        &path,
                        "duplicate_options",
                        "options must be unique",
                    ));
                }
            }
            FieldKind::Blocks {
                allow,
                min_items,
                max_items,
            } => {
                for k in allow {
                    if !is_valid_key(k) {
                        issues.push(ValidationIssue::new(
                            &path,
                            "invalid_key",
                            format!("invalid component key `{k}`"),
                        ));
                    }
                }
                if let (Some(a), Some(b)) = (min_items, max_items)
                    && a > b
                {
                    issues.push(ValidationIssue::new(
                        &path,
                        "invalid_range",
                        "minItems > maxItems",
                    ));
                }
            }
            FieldKind::Object { fields } => {
                validate_fields(fields, &format!("{path}/fields"), depth + 1, issues);
            }
            FieldKind::Custom { url, settings } => {
                if !valid_editor_url(url) {
                    issues.push(ValidationIssue::new(
                        format!("{path}/url"),
                        "invalid_url",
                        "url must be an http(s) URL or a path starting with /",
                    ));
                }
                if settings
                    .as_ref()
                    .is_some_and(|s| s.to_string().len() > limits::MAX_CUSTOM_BYTES)
                {
                    issues.push(ValidationIssue::new(
                        format!("{path}/settings"),
                        "too_large",
                        format!("settings are limited to {} bytes", limits::MAX_CUSTOM_BYTES),
                    ));
                }
            }
            _ => {}
        }
        if let Some(default) = &f.default {
            let mut sub = Vec::new();
            crate::document::validate_scalar_default(
                f,
                default,
                &format!("{path}/default"),
                &mut sub,
            );
            issues.extend(sub);
        }
    }
}

/// One difference between two versions of a schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchemaChange {
    pub field: String,
    pub change: String,
    pub compatible: bool,
    pub message: String,
}

/// Classifies the changes from `old` to `new`. Incompatible changes require an explicit
/// content migration (existing documents keep their original version until migrated).
pub fn compare_schemas(old: &ComponentSchema, new: &ComponentSchema) -> Vec<SchemaChange> {
    let mut changes = Vec::new();
    compare_fields(&old.fields, &new.fields, "", &mut changes);
    changes
}

fn compare_fields(old: &[FieldDef], new: &[FieldDef], prefix: &str, out: &mut Vec<SchemaChange>) {
    for of in old {
        let name = format!("{prefix}{}", of.key);
        match new.iter().find(|nf| nf.key == of.key) {
            None => out.push(SchemaChange {
                field: name,
                change: "removed".into(),
                compatible: false,
                message: "field removed: existing values will be dropped by migration".into(),
            }),
            Some(nf) => {
                if of.kind.type_name() != nf.kind.type_name() {
                    out.push(SchemaChange {
                        field: name.clone(),
                        change: "type_changed".into(),
                        compatible: false,
                        message: format!(
                            "type changed from {} to {}",
                            of.kind.type_name(),
                            nf.kind.type_name()
                        ),
                    });
                    continue;
                }
                if !of.required && nf.required && nf.default.is_none() {
                    out.push(SchemaChange {
                        field: name.clone(),
                        change: "now_required".into(),
                        compatible: false,
                        message: "field became required without a default value".into(),
                    });
                }
                match (&of.kind, &nf.kind) {
                    (FieldKind::Select { options: a }, FieldKind::Select { options: b })
                    | (
                        FieldKind::Multiselect { options: a, .. },
                        FieldKind::Multiselect { options: b, .. },
                    ) => {
                        let removed: Vec<_> =
                            a.iter().filter(|o| !b.contains(o)).cloned().collect();
                        if !removed.is_empty() {
                            out.push(SchemaChange {
                                field: name.clone(),
                                change: "options_removed".into(),
                                compatible: false,
                                message: format!("options removed: {}", removed.join(", ")),
                            });
                        }
                    }
                    (
                        FieldKind::Text { max_length: a, .. }
                        | FieldKind::Textarea { max_length: a, .. },
                        FieldKind::Text { max_length: b, .. }
                        | FieldKind::Textarea { max_length: b, .. },
                    ) => {
                        if let Some(b) = b
                            && a.is_none_or(|a| *b < a)
                        {
                            out.push(SchemaChange {
                                field: name.clone(),
                                change: "max_length_reduced".into(),
                                compatible: false,
                                message: format!("maxLength reduced to {b}"),
                            });
                        }
                    }
                    (FieldKind::Blocks { allow: a, .. }, FieldKind::Blocks { allow: b, .. }) => {
                        if !b.is_empty() && (a.is_empty() || a.iter().any(|k| !b.contains(k))) {
                            out.push(SchemaChange {
                                field: name.clone(),
                                change: "allowed_blocks_reduced".into(),
                                compatible: false,
                                message: "fewer block types are allowed".into(),
                            });
                        }
                    }
                    (FieldKind::Object { fields: a }, FieldKind::Object { fields: b }) => {
                        compare_fields(a, b, &format!("{name}."), out);
                    }
                    _ => {}
                }
            }
        }
    }
    for nf in new {
        if !old.iter().any(|of| of.key == nf.key) {
            let compatible = !nf.required || nf.default.is_some();
            out.push(SchemaChange {
                field: format!("{prefix}{}", nf.key),
                change: "added".into(),
                compatible,
                message: if compatible {
                    "field added".into()
                } else {
                    "required field added without default".into()
                },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn custom_field_editors_are_pages() {
        for ok in [
            "/epic-fields/stars.html",
            "https://site.fr/f?x=1",
            "http://localhost:4000/f",
        ] {
            assert!(valid_editor_url(ok), "{ok}");
        }
        for bad in [
            "",
            "//evil.test/f",
            "/\\evil.test",
            "javascript:alert(1)",
            "data:text/html,x",
            "https://",
            "https://user@evil.test/",
            "stars.html",
            "/a b",
        ] {
            assert!(!valid_editor_url(bad), "{bad}");
        }
    }

    pub(crate) fn hero_v1() -> ComponentSchema {
        serde_json::from_value(json!({
            "key": "hero", "version": 1, "kind": "nested", "name": "Hero",
            "fields": [
                {"key": "title", "type": "text", "required": true, "maxLength": 120},
                {"key": "description", "type": "richtext"},
                {"key": "image", "type": "asset", "accept": ["image/*"]},
                {"key": "cta", "type": "link"},
                {"key": "variant", "type": "select", "options": ["light", "dark"], "default": "light"}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn parses_adr_example() {
        let s = hero_v1();
        assert_eq!(s.fields.len(), 5);
        assert!(matches!(
            s.fields[0].kind,
            FieldKind::Text {
                max_length: Some(120),
                ..
            }
        ));
        assert!(s.validate().is_empty(), "{:?}", s.validate());
        // round trip keeps camelCase
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["fields"][0]["maxLength"], 120);
        assert_eq!(v["fields"][0]["type"], "text");
    }

    #[test]
    fn rejects_bad_schemas() {
        let s: ComponentSchema = serde_json::from_value(json!({
            "key": "Bad Key", "kind": "nested", "name": "",
            "fields": [
                {"key": "a", "type": "text"}, {"key": "a", "type": "text"},
                {"key": "id", "type": "text"},
                {"key": "s", "type": "select", "options": []},
                {"key": "v", "type": "select", "options": ["x"], "default": "y"}
            ]
        }))
        .unwrap();
        let codes: Vec<_> = s.validate().into_iter().map(|i| i.code).collect();
        for c in [
            "invalid_key",
            "invalid_name",
            "duplicate_key",
            "reserved_key",
            "missing_options",
            "invalid_option",
        ] {
            assert!(codes.contains(&c.to_string()), "missing {c} in {codes:?}");
        }
    }

    #[test]
    fn unknown_type_is_rejected() {
        let r: Result<ComponentSchema, _> = serde_json::from_value(json!({
            "key": "x", "kind": "nested", "name": "X", "fields": [{"key": "a", "type": "script"}]
        }));
        assert!(r.is_err());
    }

    #[test]
    fn compatibility() {
        let v1 = hero_v1();
        let mut v2 = v1.clone();
        v2.fields
            .push(serde_json::from_value(json!({"key": "eyebrow", "type": "text"})).unwrap());
        let ch = compare_schemas(&v1, &v2);
        assert!(ch.iter().all(|c| c.compatible), "{ch:?}");

        let mut v3 = v1.clone();
        v3.fields.retain(|f| f.key != "cta");
        v3.fields[2].required = true; // image
        let ch = compare_schemas(&v1, &v3);
        assert!(ch.iter().any(|c| c.change == "removed" && !c.compatible));
        assert!(
            ch.iter()
                .any(|c| c.change == "now_required" && !c.compatible)
        );
    }
}
