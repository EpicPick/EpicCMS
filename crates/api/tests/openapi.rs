//! Contract test: every Management route is documented in docs/api/openapi.yaml.
#[test]
fn every_route_is_documented() {
    let spec = epiccms_api::OPENAPI;
    let src = include_str!("../../management/src/lib.rs");
    let mut missing = vec![];
    let mut routes = src.split(".route(").skip(1).peekable();
    assert!(routes.peek().is_some(), "no management routes found");
    for route in routes {
        let path = route
            .trim_start()
            .strip_prefix('"')
            .and_then(|s| s.split_once('"'))
            .expect("expected a literal route path")
            .0;
        if !spec.contains(&format!("  /api/v1{path}:")) {
            missing.push(path);
        }
    }
    assert!(missing.is_empty(), "undocumented routes: {missing:?}");
    for p in [
        "/delivery/v1/{space}/content:",
        "/preview/v1/{space}/contents/{id}:",
        "/mcp:",
    ] {
        assert!(spec.contains(p), "missing {p}");
    }
}
