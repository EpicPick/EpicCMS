//! Content documents (one revision of one locale) and their validation.
//!
//! ```json
//! {"component":"page","schemaVersion":1,
//!  "fields":{"title":"Nos prestations","body":[
//!     {"id":"<uuid>","component":"hero","schemaVersion":1,"fields":{"title":"..."}}]},
//!  "seo":{"title":"...","description":"..."}}
//! ```
use crate::schema::{ComponentKind, ComponentSchema, FieldDef, FieldKind};
use crate::{limits, richtext};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    /// JSON pointer inside the validated document.
    pub path: String,
    pub code: String,
    pub message: String,
}

impl ValidationIssue {
    pub fn new(
        path: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            path: path.into(),
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub component: String,
    pub schema_version: i32,
    #[serde(default)]
    pub fields: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seo: Option<Seo>,
}

/// SEO data. The consuming site stays responsible for rendering meta tags.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Seo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robots: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og_image: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub id: Uuid,
    pub component: String,
    pub schema_version: i32,
    #[serde(default)]
    pub fields: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::style::BlockStyle>,
}

impl Document {
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
    pub fn from_value(v: Value) -> Result<Self, String> {
        serde_json::from_value(v).map_err(|e| format!("invalid document: {e}"))
    }
}

/// Resolves component schemas by key and version.
pub trait SchemaLookup {
    fn get(&self, key: &str, version: i32) -> Option<&ComponentSchema>;
}

impl SchemaLookup for HashMap<(String, i32), ComponentSchema> {
    fn get(&self, key: &str, version: i32) -> Option<&ComponentSchema> {
        HashMap::get(self, &(key.to_string(), version))
    }
}

/// References found while validating, checked by the application layer against the
/// database (existence inside the same space, allowed content types).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct References {
    pub assets: Vec<AssetRef>,
    pub contents: Vec<ContentRef>,
    /// (component key, version) pairs used by the document, root included.
    pub schema_versions: HashSet<(String, i32)>,
    pub block_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssetRef {
    pub path: String,
    pub asset_id: Uuid,
    pub accept: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContentRef {
    pub path: String,
    pub content_id: Uuid,
    /// Allowed component keys for the target (empty = any).
    pub allowed_types: Vec<String>,
}

struct Ctx<'a> {
    lookup: Option<&'a dyn SchemaLookup>,
    issues: Vec<ValidationIssue>,
    refs: References,
    block_ids: HashSet<Uuid>,
}

impl Ctx<'_> {
    fn issue(&mut self, path: impl Into<String>, code: &str, message: impl Into<String>) {
        self.issues.push(ValidationIssue::new(path, code, message));
    }
}

/// Validates a whole document. Returns all issues and the references to check.
pub fn validate_document(
    doc: &Document,
    lookup: &dyn SchemaLookup,
) -> (Vec<ValidationIssue>, References) {
    let mut ctx = Ctx {
        lookup: Some(lookup),
        issues: Vec::new(),
        refs: References::default(),
        block_ids: HashSet::new(),
    };
    match lookup.get(&doc.component, doc.schema_version) {
        None => ctx.issue(
            "/component",
            "unknown_component",
            format!(
                "component `{}` v{} does not exist",
                doc.component, doc.schema_version
            ),
        ),
        Some(schema) => {
            if !schema.kind.is_content_type() {
                ctx.issue(
                    "/component",
                    "invalid_root",
                    format!(
                        "component `{}` is nested and cannot be a content type",
                        doc.component
                    ),
                );
            }
            ctx.refs
                .schema_versions
                .insert((doc.component.clone(), doc.schema_version));
            validate_fields(&schema.fields, &doc.fields, "/fields", 0, &mut ctx);
        }
    }
    if doc.component == crate::saved::SHARED && !crate::saved::sources(&doc.fields).is_empty() {
        ctx.issue(
            "/fields/body",
            "nested_synced_block",
            "a synchronised block cannot contain another one",
        );
    }
    if crate::experiment::nested(&doc.fields) {
        ctx.issue(
            "/fields/body",
            "nested_experiment",
            "an A/B test cannot contain another one",
        );
    }
    if let Some(seo) = &doc.seo {
        validate_seo(seo, &mut ctx);
    }
    if ctx.refs.block_count > limits::MAX_BLOCKS {
        let n = ctx.refs.block_count;
        ctx.issue(
            "/",
            "too_many_blocks",
            format!("document has {n} blocks, maximum is {}", limits::MAX_BLOCKS),
        );
    }
    let size = serde_json::to_vec(doc).map(|v| v.len()).unwrap_or(0);
    if size > limits::MAX_DOCUMENT_BYTES {
        ctx.issue(
            "/",
            "too_large",
            format!(
                "document is {size} bytes, maximum is {}",
                limits::MAX_DOCUMENT_BYTES
            ),
        );
    }
    (ctx.issues, ctx.refs)
}

fn validate_seo(seo: &Seo, ctx: &mut Ctx) {
    let checks = [
        ("title", &seo.title, 200),
        ("description", &seo.description, 400),
        ("robots", &seo.robots, 100),
    ];
    for (k, v, max) in checks {
        if let Some(v) = v
            && v.chars().count() > max
        {
            ctx.issue(
                format!("/seo/{k}"),
                "too_long",
                format!("maximum {max} characters"),
            );
        }
    }
    if let Some(c) = &seo.canonical
        && !(c.starts_with("https://") || c.starts_with("http://") || c.starts_with('/'))
    {
        ctx.issue(
            "/seo/canonical",
            "invalid_url",
            "canonical must be an absolute http(s) URL or a path",
        );
    }
    if let Some(img) = &seo.og_image {
        validate_asset(img, "/seo/ogImage", &["image/*".to_string()], ctx);
    }
}

fn is_empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::Object(o)) => {
            // empty richtext doc
            o.get("type").and_then(Value::as_str) == Some("doc")
                && o.get("content")
                    .and_then(Value::as_array)
                    .is_none_or(|c| c.is_empty())
        }
        _ => false,
    }
}

fn validate_fields(
    defs: &[FieldDef],
    values: &Map<String, Value>,
    base: &str,
    depth: usize,
    ctx: &mut Ctx,
) {
    if depth > limits::MAX_DEPTH {
        ctx.issue(
            base,
            "too_deep",
            format!("maximum nesting depth is {}", limits::MAX_DEPTH),
        );
        return;
    }
    for key in values.keys() {
        if !defs.iter().any(|d| &d.key == key) {
            ctx.issue(
                format!("{base}/{key}"),
                "unknown_field",
                format!("field `{key}` is not defined by the schema"),
            );
        }
    }
    for def in defs {
        let path = format!("{base}/{}", def.key);
        let value = values.get(&def.key);
        if is_empty(value) {
            if def.required {
                ctx.issue(
                    &path,
                    "required",
                    format!("`{}` is required", def.label.as_deref().unwrap_or(&def.key)),
                );
            }
            continue;
        }
        if let Some(v) = value {
            validate_value(def, v, &path, depth, ctx);
        }
    }
}

/// Validates a schema default value (no block context available).
pub(crate) fn validate_scalar_default(
    def: &FieldDef,
    value: &Value,
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if matches!(
        def.kind,
        FieldKind::Blocks { .. } | FieldKind::Object { .. }
    ) {
        issues.push(ValidationIssue::new(
            path,
            "invalid_default",
            "blocks and object fields cannot have a default",
        ));
        return;
    }
    let mut ctx = Ctx {
        lookup: None,
        issues: Vec::new(),
        refs: References::default(),
        block_ids: HashSet::new(),
    };
    validate_value(def, value, path, 0, &mut ctx);
    issues.extend(ctx.issues);
}

fn validate_text(v: &Value, path: &str, min: Option<usize>, max: Option<usize>, ctx: &mut Ctx) {
    let Some(s) = v.as_str() else {
        ctx.issue(path, "invalid_type", "expected a string");
        return;
    };
    let n = s.chars().count();
    let max = max
        .unwrap_or(limits::MAX_TEXT_CHARS)
        .min(limits::MAX_TEXT_CHARS);
    if n > max {
        ctx.issue(
            path,
            "too_long",
            format!("{n} characters, maximum is {max}"),
        );
    }
    if let Some(min) = min
        && n < min
    {
        ctx.issue(
            path,
            "too_short",
            format!("{n} characters, minimum is {min}"),
        );
    }
}

fn mime_accepted(accept: &[String], mime: &str) -> bool {
    accept.is_empty()
        || accept.iter().any(|a| {
            a == mime
                || a == "*/*"
                || a.strip_suffix("/*")
                    .is_some_and(|prefix| mime.starts_with(&format!("{prefix}/")))
        })
}

/// Checks whether a MIME type matches an `accept` list (`image/*`, exact types).
pub fn accepts_mime(accept: &[String], mime: &str) -> bool {
    mime_accepted(accept, mime)
}

fn parse_uuid(v: Option<&Value>) -> Option<Uuid> {
    v.and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
}

/// Formats an image can be framed in, as `width:height`. A closed list, so that sites can
/// map each one to a class.
pub const ASSET_RATIOS: [&str; 6] = ["16:9", "3:2", "4:3", "1:1", "4:5", "3:4"];

/// The part of an image that must stay visible, as fractions of its width and height.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusPoint {
    pub x: f64,
    pub y: f64,
}

impl FocusPoint {
    pub fn is_valid(&self) -> bool {
        (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y)
    }
}

fn validate_asset(v: &Value, path: &str, accept: &[String], ctx: &mut Ctx) {
    let Some(o) = v.as_object() else {
        ctx.issue(
            path,
            "invalid_type",
            "expected an asset object {\"assetId\": \"uuid\"}",
        );
        return;
    };
    for k in o.keys() {
        if !matches!(k.as_str(), "assetId" | "alt" | "focus" | "ratio") {
            ctx.issue(
                path,
                "unknown_property",
                format!("property `{k}` is not allowed on an asset value"),
            );
        }
    }
    match parse_uuid(o.get("assetId")) {
        Some(id) => ctx.refs.assets.push(AssetRef {
            path: path.to_string(),
            asset_id: id,
            accept: accept.to_vec(),
        }),
        None => ctx.issue(path, "invalid_asset", "assetId must be a UUID"),
    }
    if let Some(alt) = o.get("alt")
        && !alt.is_string()
    {
        ctx.issue(
            format!("{path}/alt"),
            "invalid_type",
            "alt must be a string",
        );
    }
    if let Some(focus) = o.get("focus")
        && !FocusPoint::deserialize(focus).is_ok_and(|f| f.is_valid())
    {
        ctx.issue(
            format!("{path}/focus"),
            "invalid_focus",
            "focus must be {\"x\": 0..1, \"y\": 0..1}",
        );
    }
    if let Some(ratio) = o.get("ratio")
        && !ratio.as_str().is_some_and(|r| ASSET_RATIOS.contains(&r))
    {
        ctx.issue(
            format!("{path}/ratio"),
            "invalid_ratio",
            format!("ratio must be one of: {}", ASSET_RATIOS.join(", ")),
        );
    }
}

fn validate_relation(v: &Value, path: &str, to: &[String], ctx: &mut Ctx) {
    match v
        .as_object()
        .and_then(|o| parse_uuid(o.get("contentId")).map(|id| (o, id)))
    {
        Some((o, id)) if o.len() == 1 => ctx.refs.contents.push(ContentRef {
            path: path.to_string(),
            content_id: id,
            allowed_types: to.to_vec(),
        }),
        _ => ctx.issue(
            path,
            "invalid_relation",
            "expected {\"contentId\": \"uuid\"}",
        ),
    }
}

/// Shop providers a product reference may point to (ADR-010).
pub const PRODUCT_PROVIDERS: [&str; 2] = ["shopware", "prestashop"];

pub fn valid_prestashop_id(id: &str) -> bool {
    !id.starts_with('0') && id.bytes().all(|c| c.is_ascii_digit()) && id.parse::<u32>().is_ok()
}

/// `true` for a Shopware identifier: 32 lowercase hexadecimal characters.
pub fn valid_product_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A product or category of the connected shop: `{provider, id, label?}`.
fn validate_shop_ref(v: &Value, path: &str, what: &str, ctx: &mut Ctx) {
    let Some(o) = v.as_object() else {
        ctx.issue(path, "invalid_type", format!("expected a {what} reference"));
        return;
    };
    for k in o.keys() {
        if !matches!(k.as_str(), "provider" | "id" | "label") {
            ctx.issue(
                path,
                "unknown_property",
                format!("property `{k}` is not allowed on a {what}"),
            );
        }
    }
    if !o
        .get("provider")
        .and_then(Value::as_str)
        .is_some_and(|p| PRODUCT_PROVIDERS.contains(&p))
    {
        ctx.issue(
            format!("{path}/provider"),
            "invalid_provider",
            "provider must be `shopware` or `prestashop`",
        );
    }
    if !o.get("id").and_then(Value::as_str).is_some_and(|id| {
        if o.get("provider").and_then(Value::as_str) == Some("prestashop") {
            valid_prestashop_id(id)
        } else {
            valid_product_id(id)
        }
    }) {
        ctx.issue(
            format!("{path}/id"),
            if what == "product" {
                "invalid_product"
            } else {
                "invalid_category"
            },
            format!("invalid {what} identifier for the selected provider"),
        );
    }
    if let Some(l) = o.get("label")
        && !l.as_str().is_some_and(|s| s.chars().count() <= 200)
    {
        ctx.issue(
            format!("{path}/label"),
            "invalid_label",
            "label must be a string of at most 200 characters",
        );
    }
}

fn validate_link(v: &Value, path: &str, ctx: &mut Ctx) {
    let Some(o) = v.as_object() else {
        ctx.issue(path, "invalid_type", "expected a link object");
        return;
    };
    for k in o.keys() {
        if !matches!(
            k.as_str(),
            "kind" | "url" | "contentId" | "anchor" | "label" | "newTab"
        ) {
            ctx.issue(
                path,
                "unknown_property",
                format!("property `{k}` is not allowed on a link"),
            );
        }
    }
    if let Some(l) = o.get("label")
        && !l.as_str().is_some_and(|s| s.chars().count() <= 200)
    {
        ctx.issue(
            format!("{path}/label"),
            "invalid_label",
            "label must be a string of at most 200 characters",
        );
    }
    match o.get("kind").and_then(Value::as_str) {
        Some("url") => {
            if !o
                .get("url")
                .and_then(Value::as_str)
                .is_some_and(richtext::is_safe_href)
            {
                ctx.issue(
                    format!("{path}/url"),
                    "invalid_url",
                    "url must use http, https, mailto, tel, a /path or #anchor",
                );
            }
        }
        Some("content") => match parse_uuid(o.get("contentId")) {
            Some(id) => ctx.refs.contents.push(ContentRef {
                path: path.to_string(),
                content_id: id,
                allowed_types: vec![],
            }),
            None => ctx.issue(
                format!("{path}/contentId"),
                "invalid_relation",
                "contentId must be a UUID",
            ),
        },
        _ => ctx.issue(path, "invalid_link", "link kind must be `url` or `content`"),
    }
}

fn validate_value(def: &FieldDef, v: &Value, path: &str, depth: usize, ctx: &mut Ctx) {
    match &def.kind {
        FieldKind::Text {
            min_length,
            max_length,
        } => {
            validate_text(v, path, *min_length, *max_length, ctx);
            if v.as_str().is_some_and(|s| s.contains('\n')) {
                ctx.issue(
                    path,
                    "invalid_text",
                    "single-line text cannot contain line breaks",
                );
            }
        }
        FieldKind::Textarea {
            min_length,
            max_length,
        } => validate_text(v, path, *min_length, *max_length, ctx),
        FieldKind::Richtext { max_length } => {
            let mut issues = Vec::new();
            richtext::validate(v, path, *max_length, &mut issues);
            ctx.issues.extend(issues);
        }
        FieldKind::Integer { min, max } => match v.as_i64() {
            None => ctx.issue(path, "invalid_type", "expected an integer"),
            Some(n) => {
                if min.is_some_and(|m| n < m) || max.is_some_and(|m| n > m) {
                    ctx.issue(path, "out_of_range", format!("{n} is out of range"));
                }
            }
        },
        FieldKind::Decimal { min, max } => match v.as_f64() {
            Some(n) if n.is_finite() => {
                if min.is_some_and(|m| n < m) || max.is_some_and(|m| n > m) {
                    ctx.issue(path, "out_of_range", format!("{n} is out of range"));
                }
            }
            _ => ctx.issue(path, "invalid_type", "expected a number"),
        },
        FieldKind::Boolean {} => {
            if !v.is_boolean() {
                ctx.issue(path, "invalid_type", "expected a boolean");
            }
        }
        FieldKind::Date {} => {
            if !v.as_str().is_some_and(|s| {
                time::Date::parse(s, time::macros::format_description!("[year]-[month]-[day]"))
                    .is_ok()
            }) {
                ctx.issue(path, "invalid_date", "expected a date YYYY-MM-DD");
            }
        }
        FieldKind::Datetime {} => {
            if !v.as_str().is_some_and(|s| {
                time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
                    .is_ok()
            }) {
                ctx.issue(path, "invalid_datetime", "expected an RFC 3339 date-time");
            }
        }
        FieldKind::Select { options } => {
            if !v.as_str().is_some_and(|s| options.iter().any(|o| o == s)) {
                ctx.issue(
                    path,
                    "invalid_option",
                    format!("value must be one of: {}", options.join(", ")),
                );
            }
        }
        FieldKind::Multiselect {
            options,
            min_items,
            max_items,
        } => match v.as_array() {
            None => ctx.issue(path, "invalid_type", "expected an array of options"),
            Some(arr) => {
                for (i, x) in arr.iter().enumerate() {
                    if !x.as_str().is_some_and(|s| options.iter().any(|o| o == s)) {
                        ctx.issue(format!("{path}/{i}"), "invalid_option", "unknown option");
                    }
                }
                check_count(arr.len(), *min_items, *max_items, path, ctx);
            }
        },
        FieldKind::Color {} => {
            let ok = v.as_str().is_some_and(|s| {
                let hex = s.strip_prefix('#').unwrap_or("");
                matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
            });
            if !ok {
                ctx.issue(path, "invalid_color", "expected a hex colour like #1b1a22");
            }
        }
        FieldKind::Asset { accept } => validate_asset(v, path, accept, ctx),
        FieldKind::Assets { accept, max_items } => match v.as_array() {
            None => ctx.issue(path, "invalid_type", "expected an array of assets"),
            Some(arr) => {
                for (i, x) in arr.iter().enumerate() {
                    validate_asset(x, &format!("{path}/{i}"), accept, ctx);
                }
                check_count(arr.len(), None, *max_items, path, ctx);
            }
        },
        FieldKind::Link {} => validate_link(v, path, ctx),
        FieldKind::Product {} => validate_shop_ref(v, path, "product", ctx),
        FieldKind::Category {} => validate_shop_ref(v, path, "category", ctx),
        FieldKind::Relation { to } => validate_relation(v, path, to, ctx),
        FieldKind::Relations { to, max_items } => match v.as_array() {
            None => ctx.issue(path, "invalid_type", "expected an array of relations"),
            Some(arr) => {
                for (i, x) in arr.iter().enumerate() {
                    validate_relation(x, &format!("{path}/{i}"), to, ctx);
                }
                check_count(arr.len(), None, *max_items, path, ctx);
            }
        },
        FieldKind::Object { fields } => match v.as_object() {
            None => ctx.issue(path, "invalid_type", "expected an object"),
            Some(o) => validate_fields(fields, o, path, depth + 1, ctx),
        },
        FieldKind::Custom { .. } => {
            if v.to_string().len() > limits::MAX_CUSTOM_BYTES {
                ctx.issue(
                    path,
                    "too_large",
                    format!("value is limited to {} bytes", limits::MAX_CUSTOM_BYTES),
                );
            }
            custom_refs(v, path, ctx);
        }
        FieldKind::Blocks {
            allow,
            min_items,
            max_items,
        } => {
            let Some(arr) = v.as_array() else {
                ctx.issue(path, "invalid_type", "expected an array of blocks");
                return;
            };
            check_count(arr.len(), *min_items, *max_items, path, ctx);
            for (i, item) in arr.iter().enumerate() {
                validate_block(item, &format!("{path}/{i}"), allow, depth + 1, ctx);
            }
        }
    }
}

/// Media and contents named inside a custom value (`assetId`, `contentId`) are references
/// like any other: checked in the space, resolved for the site, protected from deletion.
fn custom_refs(v: &Value, path: &str, ctx: &mut Ctx) {
    match v {
        Value::Object(o) => {
            if let Some(asset_id) = parse_uuid(o.get("assetId")) {
                ctx.refs.assets.push(AssetRef {
                    path: path.to_string(),
                    asset_id,
                    accept: vec![],
                });
            }
            if let Some(content_id) = parse_uuid(o.get("contentId")) {
                ctx.refs.contents.push(ContentRef {
                    path: path.to_string(),
                    content_id,
                    allowed_types: vec![],
                });
            }
            for (k, x) in o {
                custom_refs(x, &format!("{path}/{k}"), ctx);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                custom_refs(x, &format!("{path}/{i}"), ctx);
            }
        }
        _ => {}
    }
}

fn check_count(n: usize, min: Option<usize>, max: Option<usize>, path: &str, ctx: &mut Ctx) {
    if let Some(min) = min
        && n < min
    {
        ctx.issue(
            path,
            "too_few_items",
            format!("{n} items, minimum is {min}"),
        );
    }
    if let Some(max) = max
        && n > max
    {
        ctx.issue(
            path,
            "too_many_items",
            format!("{n} items, maximum is {max}"),
        );
    }
}

fn validate_block(item: &Value, path: &str, allow: &[String], depth: usize, ctx: &mut Ctx) {
    ctx.refs.block_count += 1;
    if depth > limits::MAX_DEPTH {
        ctx.issue(
            path,
            "too_deep",
            format!("maximum nesting depth is {}", limits::MAX_DEPTH),
        );
        return;
    }
    let block: Block = match serde_json::from_value(item.clone()) {
        Ok(b) => b,
        Err(e) => {
            ctx.issue(path, "invalid_block", format!("invalid block: {e}"));
            return;
        }
    };
    if item.get("style").is_some_and(|s| !s.is_object()) {
        ctx.issue(
            format!("{path}/style"),
            "invalid_type",
            "style must be an object",
        );
    }
    if let Some(o) = item.as_object() {
        for k in o.keys() {
            if !matches!(
                k.as_str(),
                "id" | "component" | "schemaVersion" | "fields" | "style"
            ) {
                ctx.issue(
                    path,
                    "unknown_property",
                    format!("property `{k}` is not allowed on a block"),
                );
            }
        }
    }
    if !ctx.block_ids.insert(block.id) {
        ctx.issue(
            format!("{path}/id"),
            "duplicate_block_id",
            format!("block id {} is used twice", block.id),
        );
    }
    // a synchronised block is a section like any other: page types need no new version
    let any_section = depth == 1
        && [crate::saved::SYNCED, crate::experiment::EXPERIMENT]
            .contains(&block.component.as_str());
    if !allow.is_empty() && !allow.contains(&block.component) && !any_section {
        ctx.issue(
            format!("{path}/component"),
            "block_not_allowed",
            format!(
                "component `{}` is not allowed here (allowed: {})",
                block.component,
                allow.join(", ")
            ),
        );
    }
    let Some(lookup) = ctx.lookup else {
        return;
    };
    match lookup.get(&block.component, block.schema_version) {
        None => ctx.issue(
            format!("{path}/component"),
            "unknown_component",
            format!(
                "component `{}` v{} does not exist",
                block.component, block.schema_version
            ),
        ),
        Some(schema) => {
            if schema.kind != ComponentKind::Nested {
                ctx.issue(
                    format!("{path}/component"),
                    "invalid_block",
                    format!("component `{}` is not a nested component", block.component),
                );
            }
            ctx.refs
                .schema_versions
                .insert((block.component.clone(), block.schema_version));
            let fields = schema.fields.clone();
            validate_fields(
                &fields,
                &block.fields,
                &format!("{path}/fields"),
                depth,
                ctx,
            );
        }
    }
}

/// Builds the initial field map of a new block/document from schema defaults.
pub fn default_fields(schema: &ComponentSchema) -> Map<String, Value> {
    let mut m = Map::new();
    for f in &schema.fields {
        if let Some(d) = &f.default {
            m.insert(f.key.clone(), d.clone());
        } else if matches!(f.kind, FieldKind::Blocks { .. }) {
            m.insert(f.key.clone(), Value::Array(vec![]));
        }
    }
    m
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn custom_values_are_bounded_and_their_references_known() {
        let def: FieldDef =
            serde_json::from_value(json!({"key":"map","type":"custom","url":"/f.html"})).unwrap();
        let mut ctx = Ctx {
            lookup: None,
            issues: vec![],
            refs: References::default(),
            block_ids: HashSet::new(),
        };
        let id = Uuid::now_v7();
        let value = json!({"pins":[{"assetId":id},{"assetId":"not-an-id","contentId":id}]});
        validate_value(&def, &value, "/map", 0, &mut ctx);
        assert!(ctx.issues.is_empty());
        assert_eq!(ctx.refs.assets[0].path, "/map/pins/0");
        assert_eq!((ctx.refs.assets.len(), ctx.refs.contents.len()), (1, 1));
        let big = json!("x".repeat(limits::MAX_CUSTOM_BYTES));
        validate_value(&def, &big, "/map", 0, &mut ctx);
        assert_eq!(ctx.issues[0].code, "too_large");
    }

    #[test]
    fn image_framing_is_bounded() {
        let check = |extra: Value| {
            let mut v = json!({"assetId": Uuid::now_v7()});
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let mut ctx = Ctx {
                lookup: None,
                issues: vec![],
                refs: References::default(),
                block_ids: HashSet::new(),
            };
            validate_asset(&v, "/image", &[], &mut ctx);
            ctx.issues.into_iter().map(|i| i.code).collect::<Vec<_>>()
        };
        assert!(check(json!({"focus":{"x":0,"y":1},"ratio":"16:9"})).is_empty());
        for bad in [
            json!({"x":1.1,"y":0}),
            json!({"x":0.5}),
            json!("50% 50%"),
            json!({"x":0.5,"y":0.5,"z":1}),
        ] {
            assert_eq!(check(json!({"focus":bad})), ["invalid_focus"]);
        }
        assert_eq!(check(json!({"ratio":"url(x)"})), ["invalid_ratio"]);
    }

    #[test]
    fn prestashop_ids_are_canonical_positive_integers() {
        assert!(valid_prestashop_id("42"));
        for id in [
            "",
            "0",
            "012",
            "+1",
            "../1",
            "4294967296",
            "a515ae260223466f8e37471d279e6406",
        ] {
            assert!(!valid_prestashop_id(id));
        }
    }

    pub fn registry() -> HashMap<(String, i32), ComponentSchema> {
        let schemas = vec![
            json!({"key":"page","version":1,"kind":"root","name":"Page","fields":[
                {"key":"title","type":"text","required":true,"maxLength":120},
                {"key":"body","type":"blocks","allow":["hero","text","cards"]},
                {"key":"related","type":"relations","to":["page"],"maxItems":3}
            ]}),
            json!({"key":"hero","version":1,"kind":"nested","name":"Hero","fields":[
                {"key":"title","type":"text","required":true,"maxLength":40},
                {"key":"image","type":"asset","accept":["image/*"]},
                {"key":"cta","type":"link"},
                {"key":"variant","type":"select","options":["light","dark"],"default":"light"}
            ]}),
            json!({"key":"text","version":1,"kind":"nested","name":"Text","fields":[
                {"key":"body","type":"richtext"}
            ]}),
            json!({"key":"cards","version":1,"kind":"nested","name":"Cards","fields":[
                {"key":"items","type":"blocks","allow":["card"],"maxItems":6}
            ]}),
            json!({"key":"card","version":1,"kind":"nested","name":"Card","fields":[
                {"key":"title","type":"text","required":true},
                {"key":"meta","type":"object","fields":[{"key":"date","type":"date"},{"key":"count","type":"integer","min":0}]},
                {"key":"color","type":"color"}
            ]}),
        ];
        schemas
            .into_iter()
            .map(|v| {
                let s: ComponentSchema = serde_json::from_value(v).unwrap();
                ((s.key.clone(), s.version), s)
            })
            .collect()
    }

    pub fn sample_doc() -> Document {
        Document::from_value(json!({
            "component":"page","schemaVersion":1,
            "fields":{"title":"Nos prestations","body":[
                {"id":"0193f6c2-7a1e-7c3b-9a1e-000000000001","component":"hero","schemaVersion":1,
                 "fields":{"title":"Des solutions","image":{"assetId":"0193f6c2-7a1e-7c3b-9a1e-0000000000a1"},
                           "cta":{"kind":"url","url":"https://example.com","label":"Go"},"variant":"dark"}},
                {"id":"0193f6c2-7a1e-7c3b-9a1e-000000000002","component":"cards","schemaVersion":1,
                 "fields":{"items":[
                    {"id":"0193f6c2-7a1e-7c3b-9a1e-000000000003","component":"card","schemaVersion":1,
                     "fields":{"title":"A","meta":{"date":"2026-12-19","count":3},"color":"#ff6b4a"}}
                 ]}},
                {"id":"0193f6c2-7a1e-7c3b-9a1e-000000000004","component":"text","schemaVersion":1,
                 "fields":{"body":{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Hello"}]}]}}}
            ],
            "related":[{"contentId":"0193f6c2-7a1e-7c3b-9a1e-0000000000c1"}]},
            "seo":{"title":"Services","description":"Nos services"}
        }))
        .unwrap()
    }

    #[test]
    fn civil_dates_require_a_real_calendar_day() {
        let reg = registry();
        let mut doc = sample_doc();
        for (date, valid) in [
            ("2024-02-29", true),
            ("2025-02-29", false),
            ("2024-04-31", false),
        ] {
            doc.fields.get_mut("body").unwrap()[1]["fields"]["items"][0]["fields"]["meta"]["date"] =
                json!(date);
            let (issues, _) = validate_document(&doc, &reg);
            assert_eq!(issues.is_empty(), valid, "{date}: {issues:?}");
        }
    }

    #[test]
    fn valid_document_and_refs() {
        let reg = registry();
        let (issues, refs) = validate_document(&sample_doc(), &reg);
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(refs.assets.len(), 1);
        assert_eq!(refs.contents.len(), 1);
        assert_eq!(refs.contents[0].allowed_types, vec!["page"]);
        assert_eq!(refs.block_count, 4);
        assert_eq!(refs.schema_versions.len(), 5);
    }

    #[test]
    fn invalid_values_are_reported_with_paths() {
        let reg = registry();
        let mut doc = sample_doc();
        doc.fields.remove("title");
        doc.fields.insert("hack".into(), json!("x"));
        let body = doc.fields.get_mut("body").unwrap().as_array_mut().unwrap();
        body[0]["fields"]["variant"] = json!("neon");
        body[0]["fields"]["title"] = json!("x".repeat(41));
        body[0]["fields"]["cta"] = json!({"kind":"url","url":"javascript:alert(1)"});
        body[1]["fields"]["items"][0]["fields"]["meta"]["count"] = json!(-1);
        body[1]["fields"]["items"][0]["fields"]["color"] = json!("red");
        body.push(json!({"id":"0193f6c2-7a1e-7c3b-9a1e-000000000001","component":"card","schemaVersion":1,"fields":{"title":"dup"}}));
        let (issues, _) = validate_document(&doc, &reg);
        let found: Vec<(String, String)> = issues
            .iter()
            .map(|i| (i.path.clone(), i.code.clone()))
            .collect();
        let expect = [
            ("/fields/title", "required"),
            ("/fields/hack", "unknown_field"),
            ("/fields/body/0/fields/variant", "invalid_option"),
            ("/fields/body/0/fields/title", "too_long"),
            ("/fields/body/0/fields/cta/url", "invalid_url"),
            (
                "/fields/body/1/fields/items/0/fields/meta/count",
                "out_of_range",
            ),
            (
                "/fields/body/1/fields/items/0/fields/color",
                "invalid_color",
            ),
            ("/fields/body/3/id", "duplicate_block_id"),
            ("/fields/body/3/component", "block_not_allowed"),
        ];
        for (p, c) in expect {
            assert!(
                found.contains(&(p.to_string(), c.to_string())),
                "missing {p} {c} in {found:?}"
            );
        }
    }

    #[test]
    fn nested_cannot_be_root_and_unknown_version() {
        let reg = registry();
        let doc = Document::from_value(
            json!({"component":"hero","schemaVersion":1,"fields":{"title":"x"}}),
        )
        .unwrap();
        let (issues, _) = validate_document(&doc, &reg);
        assert!(issues.iter().any(|i| i.code == "invalid_root"));
        let doc = Document::from_value(json!({"component":"page","schemaVersion":9,"fields":{}}))
            .unwrap();
        let (issues, _) = validate_document(&doc, &reg);
        assert!(issues.iter().any(|i| i.code == "unknown_component"));
    }

    #[test]
    fn mime_accept() {
        assert!(accepts_mime(&["image/*".into()], "image/png"));
        assert!(!accepts_mime(&["image/*".into()], "application/pdf"));
        assert!(accepts_mime(&[], "application/pdf"));
    }

    #[test]
    fn defaults() {
        let reg = registry();
        let hero = reg.get(&("hero".to_string(), 1)).unwrap();
        let f = default_fields(hero);
        assert_eq!(f["variant"], "light");
    }
}

/// Schema-independent scan of `{"assetId": …}` and `{"contentId": …}` references
/// (asset fields, relations, links, richtext links). Used for read-side resolution.
pub fn scan_references(doc: &Document) -> (Vec<Uuid>, Vec<Uuid>) {
    fn walk(v: &Value, assets: &mut Vec<Uuid>, contents: &mut Vec<Uuid>) {
        match v {
            Value::Object(o) => {
                if let Some(id) = o
                    .get("assetId")
                    .and_then(Value::as_str)
                    .and_then(|s| Uuid::parse_str(s).ok())
                    && !assets.contains(&id)
                {
                    assets.push(id);
                }
                if let Some(id) = o
                    .get("contentId")
                    .and_then(Value::as_str)
                    .and_then(|s| Uuid::parse_str(s).ok())
                    && !contents.contains(&id)
                {
                    contents.push(id);
                }
                o.values().for_each(|x| walk(x, assets, contents));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, assets, contents)),
            _ => {}
        }
    }
    let (mut assets, mut contents) = (Vec::new(), Vec::new());
    for v in doc.fields.values() {
        walk(v, &mut assets, &mut contents);
    }
    if let Some(og) = doc.seo.as_ref().and_then(|s| s.og_image.as_ref()) {
        walk(og, &mut assets, &mut contents);
    }
    (assets, contents)
}

#[cfg(test)]
mod scan_tests {
    use super::*;

    #[test]
    fn scans_without_schema() {
        let (a, c) = scan_references(&tests::sample_doc());
        assert_eq!(a.len(), 1);
        assert_eq!(c.len(), 1);
    }
}
