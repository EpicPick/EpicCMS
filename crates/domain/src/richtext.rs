//! Structured richtext: a documented JSON AST with an allow-list of node types.
//! No HTML is ever stored. See docs/api/richtext.md.
//!
//! ```json
//! {"type":"doc","content":[
//!   {"type":"heading","level":2,"content":[{"type":"text","text":"Title"}]},
//!   {"type":"paragraph","content":[
//!     {"type":"text","text":"Bold","marks":["bold"]},
//!     {"type":"link","href":"https://example.com","content":[{"type":"text","text":"link"}]}
//!   ]},
//!   {"type":"bullet_list","content":[{"type":"list_item","content":[{"type":"text","text":"a"}]}]}
//! ]}
//! ```
use crate::document::ValidationIssue;
use serde_json::{Map, Value, json};

const BLOCK_TYPES: [&str; 5] = [
    "paragraph",
    "heading",
    "bullet_list",
    "ordered_list",
    "quote",
];
const MARKS: [&str; 3] = ["bold", "italic", "code"];
const MAX_NODES: usize = 5_000;

/// Validates a richtext AST. `max_length` bounds the plain-text length.
pub fn validate(
    value: &Value,
    path: &str,
    max_length: Option<usize>,
    issues: &mut Vec<ValidationIssue>,
) {
    let Some(obj) = value.as_object() else {
        issues.push(ValidationIssue::new(
            path,
            "invalid_type",
            "richtext must be an object",
        ));
        return;
    };
    if obj.get("type").and_then(Value::as_str) != Some("doc") {
        issues.push(ValidationIssue::new(
            path,
            "invalid_richtext",
            "root node must be of type `doc`",
        ));
        return;
    }
    check_keys(obj, &["type", "content"], path, issues);
    let mut count = 0usize;
    let content = obj.get("content").and_then(Value::as_array);
    for (i, block) in content.into_iter().flatten().enumerate() {
        validate_block(block, &format!("{path}/content/{i}"), &mut count, issues);
    }
    if count > MAX_NODES {
        issues.push(ValidationIssue::new(
            path,
            "too_large",
            "richtext has too many nodes",
        ));
    }
    if let Some(max) = max_length {
        let len = plain_text(value).chars().count();
        if len > max {
            issues.push(ValidationIssue::new(
                path,
                "too_long",
                format!("text is {len} characters, maximum is {max}"),
            ));
        }
    }
}

fn check_keys(
    obj: &Map<String, Value>,
    allowed: &[&str],
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    for k in obj.keys() {
        if !allowed.contains(&k.as_str()) {
            issues.push(ValidationIssue::new(
                path,
                "unknown_property",
                format!("property `{k}` is not allowed"),
            ));
        }
    }
}

fn validate_block(node: &Value, path: &str, count: &mut usize, issues: &mut Vec<ValidationIssue>) {
    *count += 1;
    let Some(obj) = node.as_object() else {
        issues.push(ValidationIssue::new(
            path,
            "invalid_node",
            "node must be an object",
        ));
        return;
    };
    let ty = obj.get("type").and_then(Value::as_str).unwrap_or("");
    if !BLOCK_TYPES.contains(&ty) {
        issues.push(ValidationIssue::new(
            path,
            "invalid_node",
            format!("block node type `{ty}` is not allowed"),
        ));
        return;
    }
    match ty {
        "heading" => {
            check_keys(obj, &["type", "level", "content"], path, issues);
            let level = obj.get("level").and_then(Value::as_u64).unwrap_or(0);
            if !(2..=4).contains(&level) {
                issues.push(ValidationIssue::new(
                    path,
                    "invalid_level",
                    "heading level must be 2, 3 or 4",
                ));
            }
            validate_inlines(obj.get("content"), path, count, issues);
        }
        "bullet_list" | "ordered_list" => {
            check_keys(obj, &["type", "content"], path, issues);
            for (i, item) in obj
                .get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let ip = format!("{path}/content/{i}");
                *count += 1;
                match item.as_object() {
                    Some(io) if io.get("type").and_then(Value::as_str) == Some("list_item") => {
                        check_keys(io, &["type", "content"], &ip, issues);
                        validate_inlines(io.get("content"), &ip, count, issues);
                    }
                    _ => issues.push(ValidationIssue::new(
                        ip,
                        "invalid_node",
                        "list children must be `list_item`",
                    )),
                }
            }
        }
        _ => {
            check_keys(obj, &["type", "content"], path, issues);
            validate_inlines(obj.get("content"), path, count, issues);
        }
    }
}

fn validate_inlines(
    content: Option<&Value>,
    path: &str,
    count: &mut usize,
    issues: &mut Vec<ValidationIssue>,
) {
    let Some(arr) = content.and_then(Value::as_array) else {
        if content.is_some() {
            issues.push(ValidationIssue::new(
                path,
                "invalid_node",
                "content must be an array",
            ));
        }
        return;
    };
    for (i, n) in arr.iter().enumerate() {
        validate_inline(n, &format!("{path}/content/{i}"), count, issues, false);
    }
}

fn validate_inline(
    node: &Value,
    path: &str,
    count: &mut usize,
    issues: &mut Vec<ValidationIssue>,
    in_link: bool,
) {
    *count += 1;
    let Some(obj) = node.as_object() else {
        issues.push(ValidationIssue::new(
            path,
            "invalid_node",
            "inline node must be an object",
        ));
        return;
    };
    match obj.get("type").and_then(Value::as_str) {
        Some("text") => {
            check_keys(obj, &["type", "text", "marks"], path, issues);
            if !obj.get("text").is_some_and(Value::is_string) {
                issues.push(ValidationIssue::new(
                    path,
                    "invalid_node",
                    "text node needs a string `text`",
                ));
            }
            if let Some(marks) = obj.get("marks") {
                match marks.as_array() {
                    Some(ms) => {
                        for m in ms {
                            if !m.as_str().is_some_and(|m| MARKS.contains(&m)) {
                                issues.push(ValidationIssue::new(
                                    path,
                                    "invalid_mark",
                                    format!("mark {m} is not allowed"),
                                ));
                            }
                        }
                    }
                    None => issues.push(ValidationIssue::new(
                        path,
                        "invalid_mark",
                        "marks must be an array",
                    )),
                }
            }
        }
        Some("link") if !in_link => {
            check_keys(obj, &["type", "href", "contentId", "content"], path, issues);
            match (obj.get("href").and_then(Value::as_str), obj.get("contentId").and_then(Value::as_str)) {
                (Some(href), None) if is_safe_href(href) => {}
                (None, Some(id)) if uuid::Uuid::parse_str(id).is_ok() => {}
                _ => issues.push(ValidationIssue::new(
                    path,
                    "invalid_link",
                    "link needs a safe `href` (http, https, mailto, tel, /path, #anchor) or a `contentId`",
                )),
            }
            for (i, n) in obj
                .get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
            {
                validate_inline(n, &format!("{path}/content/{i}"), count, issues, true);
            }
        }
        Some("hard_break") => check_keys(obj, &["type"], path, issues),
        other => issues.push(ValidationIssue::new(
            path,
            "invalid_node",
            format!(
                "inline node type {:?} is not allowed here",
                other.unwrap_or("")
            ),
        )),
    }
}

/// Only harmless URL schemes are accepted (no `javascript:`, `data:`, ...).
pub fn is_safe_href(href: &str) -> bool {
    let h = href.trim();
    if h.is_empty() || h.len() > 2048 || h.chars().any(|c| c.is_control()) {
        return false;
    }
    let lower = h.to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || (lower.starts_with('/') && !lower.starts_with("//"))
        || lower.starts_with('#')
}

/// Plain text extraction (search, excerpts, length checks).
pub fn plain_text(value: &Value) -> String {
    let mut out = String::new();
    collect_text(value, &mut out);
    out.trim().to_string()
}

fn collect_text(v: &Value, out: &mut String) {
    match v {
        Value::Object(o) => {
            if let Some(Value::String(t)) = o.get("text") {
                out.push_str(t);
            }
            if let Some(c) = o.get("content") {
                collect_text(c, out);
            }
            if matches!(
                o.get("type").and_then(Value::as_str),
                Some("paragraph" | "heading" | "list_item" | "quote")
            ) {
                out.push('\n');
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_text(x, out)),
        _ => {}
    }
}

/// Parses the editor's lightweight markup into the AST.
/// `## h2`, `### h3`, `#### h4`, `- item`, `1. item`, `> quote`, blank line = paragraph,
/// inline `**bold**`, `_italic_`, `` `code` ``, `[label](href)`.
pub fn parse_markup(src: &str) -> Value {
    let mut blocks: Vec<Value> = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut list: Option<(&'static str, Vec<Value>)> = None;

    fn flush_para(para: &mut Vec<String>, blocks: &mut Vec<Value>) {
        if !para.is_empty() {
            let text = para.join(" ");
            blocks.push(json!({"type": "paragraph", "content": parse_inline(&text)}));
            para.clear();
        }
    }
    fn flush_list(list: &mut Option<(&'static str, Vec<Value>)>, blocks: &mut Vec<Value>) {
        if let Some((ty, items)) = list.take() {
            blocks.push(json!({"type": ty, "content": items}));
        }
    }

    for raw in src.lines() {
        let line = raw.trim_end();
        let t = line.trim_start();
        if t.is_empty() {
            flush_para(&mut para, &mut blocks);
            flush_list(&mut list, &mut blocks);
            continue;
        }
        let heading = [("#### ", 4), ("### ", 3), ("## ", 2), ("# ", 2)]
            .iter()
            .find(|(p, _)| t.starts_with(p))
            .map(|(p, l)| (t[p.len()..].trim(), *l));
        if let Some((text, level)) = heading {
            flush_para(&mut para, &mut blocks);
            flush_list(&mut list, &mut blocks);
            blocks.push(json!({"type": "heading", "level": level, "content": parse_inline(text)}));
            continue;
        }
        let bullet = t.strip_prefix("- ").or_else(|| t.strip_prefix("* "));
        let ordered = ordered_item(t);
        if let Some((ty, text)) = bullet
            .map(|x| ("bullet_list", x))
            .or(ordered.map(|x| ("ordered_list", x)))
        {
            flush_para(&mut para, &mut blocks);
            if list.as_ref().is_some_and(|(lt, _)| *lt != ty) {
                flush_list(&mut list, &mut blocks);
            }
            let item = json!({"type": "list_item", "content": parse_inline(text.trim())});
            match &mut list {
                Some((_, items)) => items.push(item),
                None => list = Some((ty, vec![item])),
            }
            continue;
        }
        if let Some(q) = t.strip_prefix("> ").or_else(|| t.strip_prefix('>')) {
            flush_para(&mut para, &mut blocks);
            flush_list(&mut list, &mut blocks);
            blocks.push(json!({"type": "quote", "content": parse_inline(q.trim())}));
            continue;
        }
        flush_list(&mut list, &mut blocks);
        para.push(t.to_string());
    }
    flush_para(&mut para, &mut blocks);
    flush_list(&mut list, &mut blocks);
    json!({"type": "doc", "content": blocks})
}

fn ordered_item(t: &str) -> Option<&str> {
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    t[digits..].strip_prefix(". ")
}

fn push_text(out: &mut Vec<Value>, text: &str, marks: &[&str]) {
    if text.is_empty() {
        return;
    }
    if marks.is_empty() {
        out.push(json!({"type": "text", "text": text}));
    } else {
        out.push(json!({"type": "text", "text": text, "marks": marks}));
    }
}

/// Inline parser for `**bold**`, `_italic_`, `` `code` `` and `[label](href)`.
pub fn parse_inline(src: &str) -> Vec<Value> {
    parse_inline_with(src, &[])
}

fn parse_inline_with(src: &str, base_marks: &[&str]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut rest = src;
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            push_text(&mut out, &buf, base_marks);
            buf.clear();
            let mut marks = base_marks.to_vec();
            marks.push("bold");
            out.extend(parse_inline_with(&after[..end], &marks));
            rest = &after[end + 2..];
            continue;
        }
        if c == '_'
            && let Some(end) = rest[1..].find('_')
            && end > 0
        {
            push_text(&mut out, &buf, base_marks);
            buf.clear();
            let mut marks = base_marks.to_vec();
            marks.push("italic");
            out.extend(parse_inline_with(&rest[1..1 + end], &marks));
            rest = &rest[end + 2..];
            continue;
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`')
            && end > 0
        {
            push_text(&mut out, &buf, base_marks);
            buf.clear();
            let mut marks = base_marks.to_vec();
            marks.push("code");
            push_text(&mut out, &rest[1..1 + end], &marks);
            rest = &rest[end + 2..];
            continue;
        }
        if c == '['
            && let Some(close) = rest.find("](")
            && let Some(paren) = rest[close + 2..].find(')')
        {
            let label = &rest[1..close];
            let href = rest[close + 2..close + 2 + paren].trim();
            if !label.is_empty() && is_safe_href(href) {
                push_text(&mut out, &buf, base_marks);
                buf.clear();
                out.push(json!({"type": "link", "href": href, "content": parse_inline_with(label, base_marks)}));
                rest = &rest[close + 3 + paren..];
                continue;
            }
        }
        buf.push(c);
        rest = &rest[c.len_utf8()..];
    }
    push_text(&mut out, &buf, base_marks);
    out
}

/// Serialises an AST back to the editor markup (inverse of [`parse_markup`]).
pub fn to_markup(value: &Value) -> String {
    let mut lines: Vec<String> = Vec::new();
    for block in value
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let ty = block.get("type").and_then(Value::as_str).unwrap_or("");
        let inl = || inline_markup(block.get("content"));
        match ty {
            "heading" => {
                let level = block
                    .get("level")
                    .and_then(Value::as_u64)
                    .unwrap_or(2)
                    .clamp(2, 4) as usize;
                lines.push(format!("{} {}", "#".repeat(level), inl()));
            }
            "quote" => lines.push(format!("> {}", inl())),
            "bullet_list" | "ordered_list" => {
                let items = block
                    .get("content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut l = Vec::new();
                for (i, it) in items.iter().enumerate() {
                    let text = inline_markup(it.get("content"));
                    if ty == "bullet_list" {
                        l.push(format!("- {text}"));
                    } else {
                        l.push(format!("{}. {text}", i + 1));
                    }
                }
                lines.push(l.join("\n"));
            }
            _ => lines.push(inl()),
        }
    }
    lines.join("\n\n")
}

fn inline_markup(content: Option<&Value>) -> String {
    let mut s = String::new();
    for n in content.and_then(Value::as_array).into_iter().flatten() {
        match n.get("type").and_then(Value::as_str) {
            Some("text") => {
                let mut t = n
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let marks: Vec<&str> = n
                    .get("marks")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                if marks.contains(&"code") {
                    t = format!("`{t}`");
                }
                if marks.contains(&"italic") {
                    t = format!("_{t}_");
                }
                if marks.contains(&"bold") {
                    t = format!("**{t}**");
                }
                s.push_str(&t);
            }
            Some("link") => {
                let label = inline_markup(n.get("content"));
                let href = n.get("href").and_then(Value::as_str).unwrap_or("#");
                s.push_str(&format!("[{label}]({href})"));
            }
            Some("hard_break") => s.push(' '),
            _ => {}
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_roundtrip_and_valid() {
        let src = "## Titre\n\nUn **mot** et _un autre_ avec [lien](https://ex.com).\n\n- a\n- b\n\n1. un\n2. deux\n\n> citation";
        let ast = parse_markup(src);
        let mut issues = Vec::new();
        validate(&ast, "/f", None, &mut issues);
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(ast["content"][0]["type"], "heading");
        assert_eq!(ast["content"][1]["content"][1]["marks"][0], "bold");
        assert_eq!(ast["content"][1]["content"][5]["href"], "https://ex.com");
        assert_eq!(ast["content"][2]["type"], "bullet_list");
        assert_eq!(ast["content"][3]["type"], "ordered_list");
        assert_eq!(to_markup(&ast), src);
    }

    #[test]
    fn rejects_xss_and_unknown_nodes() {
        let bad = json!({"type":"doc","content":[
            {"type":"paragraph","content":[{"type":"link","href":"javascript:alert(1)","content":[]}]},
            {"type":"html","value":"<script>alert(1)</script>"},
            {"type":"paragraph","content":[{"type":"text","text":"x","marks":["script"]}], "onclick":"x"}
        ]});
        let mut issues = Vec::new();
        validate(&bad, "", None, &mut issues);
        let codes: Vec<_> = issues.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"invalid_link"));
        assert!(codes.contains(&"invalid_node"));
        assert!(codes.contains(&"invalid_mark"));
        assert!(codes.contains(&"unknown_property"));
        // the markup parser never produces unsafe links
        let ast = parse_markup("[x](javascript:alert(1))");
        assert_eq!(ast["content"][0]["content"][0]["type"], "text");
    }

    #[test]
    fn max_length() {
        let ast = parse_markup("abcdef");
        let mut issues = Vec::new();
        validate(&ast, "", Some(3), &mut issues);
        assert_eq!(issues[0].code, "too_long");
        assert_eq!(plain_text(&ast), "abcdef");
    }
}
