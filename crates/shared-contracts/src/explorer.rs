//! Model of the API explorer of the admin, read from the served OpenAPI contract.
//!
//! Requests are only built for same-origin EpicCMS paths: values are percent-encoded
//! into the documented path template and never form an absolute URL.
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Surface {
    Management,
    Delivery,
    Preview,
    Mcp,
}

impl Surface {
    pub fn label(self) -> &'static str {
        match self {
            Surface::Management => "Management API",
            Surface::Delivery => "Delivery API",
            Surface::Preview => "Preview API",
            Surface::Mcp => "MCP",
        }
    }
    /// The explorer sends requests only where it can authenticate them.
    pub fn callable(self) -> bool {
        matches!(self, Surface::Management | Surface::Delivery)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub location: String,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub method: String,
    pub path: String,
    pub summary: String,
    pub description: Option<String>,
    pub scope: Option<String>,
    pub surface: Surface,
    /// First meaningful path segment after the space (contents, components…).
    pub group: String,
    pub params: Vec<Param>,
    /// Skeleton of the JSON body, from the documented schema.
    pub body: Option<Value>,
}

impl Operation {
    pub fn id(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
    pub fn mutates(&self) -> bool {
        self.method != "GET"
    }
}

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

/// Operations of the contract, sorted by surface, path and method.
pub fn operations(spec: &Value) -> Vec<Operation> {
    let schemas = spec
        .pointer("/components/schemas")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut out = vec![];
    for (path, item) in spec
        .get("paths")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let surface = if path.starts_with("/api/v1") {
            Surface::Management
        } else if path.starts_with("/delivery/v1") {
            Surface::Delivery
        } else if path.starts_with("/preview/v1") {
            Surface::Preview
        } else if path.starts_with("/mcp") {
            Surface::Mcp
        } else {
            continue;
        };
        let shared: Vec<Value> = item
            .get("parameters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for method in METHODS {
            let Some(op) = item.get(method) else { continue };
            let mut params: Vec<Param> = vec![];
            for p in shared.iter().chain(
                op.get("parameters")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten(),
            ) {
                let (Some(name), Some(location)) = (
                    p.get("name").and_then(Value::as_str),
                    p.get("in").and_then(Value::as_str),
                ) else {
                    continue;
                };
                if matches!(location, "path" | "query") && !params.iter().any(|x| x.name == name) {
                    params.push(Param {
                        name: name.into(),
                        location: location.into(),
                        required: location == "path"
                            || p.get("required").and_then(Value::as_bool).unwrap_or(false),
                    });
                }
            }
            // Path segments not declared as parameters are still required.
            for name in template_names(path) {
                if !params.iter().any(|p| p.name == name) {
                    params.push(Param {
                        name,
                        location: "path".into(),
                        required: true,
                    });
                }
            }
            let body = op
                .pointer("/requestBody/content/application~1json/schema")
                .map(|s| skeleton(s, &schemas, 0));
            out.push(Operation {
                method: method.to_uppercase(),
                path: path.clone(),
                summary: op
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                description: op
                    .get("description")
                    .and_then(Value::as_str)
                    .map(String::from),
                scope: op
                    .get("x-required-scope")
                    .and_then(Value::as_str)
                    .map(String::from),
                surface,
                group: group(path),
                params,
                body,
            });
        }
    }
    out.sort_by(|a, b| {
        (
            a.surface,
            &a.path,
            METHODS
                .iter()
                .position(|m| m.eq_ignore_ascii_case(&a.method)),
        )
            .cmp(&(
                b.surface,
                &b.path,
                METHODS
                    .iter()
                    .position(|m| m.eq_ignore_ascii_case(&b.method)),
            ))
    });
    out
}

fn template_names(path: &str) -> Vec<String> {
    path.split('/')
        .filter_map(|s| s.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
        .map(String::from)
        .collect()
}

fn group(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    // /api/v1/spaces/{space}/contents/{id} -> contents ; /api/v1/auth/login -> auth
    let rest = &parts[2.min(parts.len())..];
    let rest = match rest {
        ["spaces", "{space}", tail @ ..] if !tail.is_empty() => tail,
        ["{space}", tail @ ..] if !tail.is_empty() => tail,
        other => other,
    };
    rest.first()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "général".into())
}

/// Minimal JSON value matching a schema: required properties first, else all of them.
fn skeleton(schema: &Value, schemas: &Map<String, Value>, depth: usize) -> Value {
    if depth > 4 {
        return Value::Null;
    }
    if let Some(r) = schema.get("$ref").and_then(Value::as_str) {
        return r
            .strip_prefix("#/components/schemas/")
            .and_then(|name| schemas.get(name))
            .map(|s| skeleton(s, schemas, depth + 1))
            .unwrap_or(Value::Null);
    }
    if let Some(example) = schema.get("example") {
        return example.clone();
    }
    if let Some(first) = schema
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|e| e.first())
    {
        return first.clone();
    }
    let kind = match schema.get("type") {
        Some(Value::Array(types)) => types.iter().find(|t| *t != "null").cloned(),
        other => other.cloned(),
    };
    match kind.as_ref().and_then(Value::as_str) {
        Some("string") => json!(""),
        Some("integer") | Some("number") => json!(0),
        Some("boolean") => json!(false),
        Some("array") => json!([]),
        _ => {
            let props = schema.get("properties").and_then(Value::as_object);
            let required: Vec<&str> = schema
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let mut out = Map::new();
            for (k, v) in props.into_iter().flatten() {
                if required.is_empty() || required.contains(&k.as_str()) {
                    out.insert(k.clone(), skeleton(v, schemas, depth + 1));
                }
            }
            Value::Object(out)
        }
    }
}

/// Percent-encodes everything except RFC 3986 unreserved characters.
pub fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Relative URL of the operation with encoded parameters and an optional raw query
/// (`a=1&b=2`, re-encoded pair by pair).
pub fn build_url(
    op: &Operation,
    values: &BTreeMap<String, String>,
    extra_query: &str,
) -> Result<String, String> {
    let mut path = op.path.clone();
    let mut query: Vec<String> = vec![];
    for p in &op.params {
        let value = values.get(&p.name).map(|v| v.trim()).unwrap_or_default();
        if value.is_empty() {
            if p.required {
                return Err(format!("Paramètre requis : {}", p.name));
            }
            continue;
        }
        if p.location == "path" {
            path = path.replace(&format!("{{{}}}", p.name), &encode(value));
        } else {
            query.push(format!("{}={}", encode(&p.name), encode(value)));
        }
    }
    for pair in extra_query.trim().trim_start_matches('?').split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let decode = |s: &str| s.replace('+', " ");
        query.push(format!("{}={}", encode(&decode(k)), encode(&decode(v))));
    }
    if !query.is_empty() {
        path.push('?');
        path.push_str(&query.join("&"));
    }
    Ok(path)
}

/// Reproducible curl command. Secrets are placeholders, never the real values.
pub fn curl(op: &Operation, origin: &str, url: &str, body: Option<&str>) -> String {
    let mut cmd = format!(
        "curl -i -X {} '{}{}'",
        op.method,
        origin,
        url.replace('\'', "%27")
    );
    match op.surface {
        Surface::Delivery => {
            cmd.push_str(" \\\n  -H 'Authorization: Bearer $EPICCMS_DELIVERY_TOKEN'")
        }
        _ => cmd.push_str(" \\\n  -H 'Authorization: Bearer $EPICCMS_TOKEN'"),
    }
    if let Some(b) = body.filter(|b| !b.trim().is_empty()) {
        cmd.push_str(" \\\n  -H 'Content-Type: application/json'");
        cmd.push_str(&format!(" \\\n  --data '{}'", b.replace('\'', "'\\''")));
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Value {
        json!({
            "paths": {
                "/api/v1/spaces/{space}/contents/{id}": {
                    "patch": {"summary": "PATCH", "x-required-scope": "content:write",
                        "parameters": [{"name": "space", "in": "path", "required": true}],
                        "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/Update"}}}}},
                    "get": {"summary": "GET", "parameters": [{"name": "locale", "in": "query"}]}
                },
                "/delivery/v1/{space}/content": {"get": {"summary": "Published"}},
                "/preview/v1/{space}/contents/{id}": {"get": {"summary": "Draft"}},
                "/api/v1/auth/login": {"post": {"summary": "Login"}},
                "/elsewhere": {"get": {}}
            },
            "components": {"schemas": {"Update": {"type": "object", "required": ["name"],
                "properties": {"name": {"type": "string"}, "archived": {"type": "boolean"},
                    "kind": {"enum": ["a", "b"]}}}}}
        })
    }

    #[test]
    fn reads_operations_params_and_body() {
        let ops = operations(&spec());
        assert_eq!(ops.len(), 5);
        let ids: Vec<String> = ops.iter().map(Operation::id).collect();
        assert_eq!(ids[0], "POST /api/v1/auth/login");
        assert_eq!(ids[1], "GET /api/v1/spaces/{space}/contents/{id}");
        assert_eq!(ids[2], "PATCH /api/v1/spaces/{space}/contents/{id}");
        let patch = &ops[2];
        assert_eq!(patch.group, "contents");
        assert_eq!(patch.scope.as_deref(), Some("content:write"));
        assert_eq!(
            patch
                .params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["space", "id"]
        );
        assert_eq!(patch.body, Some(json!({"name": ""})));
        assert!(patch.mutates() && !ops[1].mutates());
        assert_eq!(ops[3].surface, Surface::Delivery);
        assert!(!ops[4].surface.callable());
        assert_eq!(ops[0].group, "auth");
    }

    #[test]
    fn builds_encoded_relative_urls() {
        let ops = operations(&spec());
        let get = &ops[1];
        let mut values = BTreeMap::from([("space".to_string(), "atelier".to_string())]);
        assert_eq!(
            build_url(get, &values, ""),
            Err("Paramètre requis : id".into())
        );
        values.insert("id".into(), "../../x?y".into());
        values.insert("locale".into(), "fr-FR".into());
        assert_eq!(
            build_url(get, &values, "?q=a b&status=draft").unwrap(),
            "/api/v1/spaces/atelier/contents/..%2F..%2Fx%3Fy?locale=fr-FR&q=a%20b&status=draft"
        );
        let cmd = curl(
            &ops[2],
            "http://localhost:8080",
            "/api/v1/x",
            Some("{\"name\":\"l'été\"}"),
        );
        assert!(cmd.contains("-X PATCH 'http://localhost:8080/api/v1/x'"));
        assert!(cmd.contains("$EPICCMS_TOKEN") && cmd.contains("l'\\''été"));
    }
}
