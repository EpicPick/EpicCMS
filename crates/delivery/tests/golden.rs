//! The Rust renderer must produce exactly the HTML of `render-core.js` (ADR-010).
//! Regenerate the reference with `node crates/delivery/tests/golden/generate.mjs`.
use epiccms_delivery::render;
use serde_json::Value;

fn cases() -> Value {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/cases.json"
    ))
    .expect("golden cases");
    serde_json::from_str(&raw).expect("valid json")
}

#[test]
fn golden_matches_js() {
    let all = cases();
    let list = all["cases"].as_array().unwrap();
    assert!(list.len() >= 8);
    for c in list {
        let got = render::blocks_html(&c["list"], &c["refs"]);
        let want = c["html"].as_str().unwrap();
        if got != want {
            let at = got
                .chars()
                .zip(want.chars())
                .take_while(|(a, b)| a == b)
                .count();
            let ctx = |s: &str| {
                s.chars()
                    .skip(at.saturating_sub(80))
                    .take(200)
                    .collect::<String>()
            };
            panic!(
                "case {} differs at char {at}\n rust: {}\n   js: {}",
                c["name"],
                ctx(&got),
                ctx(want)
            );
        }
    }
}

#[test]
fn theme_matches_js() {
    for t in cases()["themes"].as_array().unwrap() {
        let (classes, vars) = render::theme(&t["theme"]);
        assert_eq!(classes, t["classes"].as_str().unwrap());
        assert_eq!(vars, t["vars"].as_str().unwrap());
    }
}
