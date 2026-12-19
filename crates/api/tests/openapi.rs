//! Contract test: every Management route is documented in docs/api/openapi.yaml.
#[test]
fn every_route_is_documented() {
    let spec = epiccms_api::OPENAPI;
    let src = include_str!("../../management/src/lib.rs");
    let mut missing = vec![];
    for line in src.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix(".route(\"").or_else(|| l.strip_prefix(".route(\n")) {
            let path = rest.split('"').next().unwrap_or("");
            if !spec.contains(&format!("  /api/v1{path}:")) {
                missing.push(path.to_string());
            }
        }
    }
    // routes split over two lines
    for (i, line) in src.lines().enumerate() {
        if line.trim() == ".route(" {
            let next = src.lines().nth(i + 1).unwrap_or("").trim().trim_matches(|c| c == '"' || c == ',');
            if !spec.contains(&format!("  /api/v1{next}:")) {
                missing.push(next.to_string());
            }
        }
    }
    assert!(missing.is_empty(), "undocumented routes: {missing:?}");
    for p in ["/delivery/v1/{space}/content:", "/preview/v1/{space}/contents/{id}:", "/mcp:"] {
        assert!(spec.contains(p), "missing {p}");
    }
}
