//! Server-side HTML rendering of published content (ADR-010).
//!
//! A faithful port of `examples/demo-site/render-core.js` and `theme.js`: same tree,
//! same attribute order, same escaping. `tests/golden` holds HTML produced by the JS
//! renderer; `golden_matches_js` fails as soon as the two diverge.
//!
//! Content is always text: every value is escaped, links go through `safe_href`, and
//! no script, iframe or style attribute comes from content (theme values are checked
//! against fixed lists and a hex pattern).
use serde_json::{Map, Value};

// ---------------------------------------------------------------- tree

#[derive(Debug, Clone)]
enum Attr {
    Str(String),
    Flag,
}

#[derive(Debug, Clone)]
enum Node {
    Text(String),
    El(El),
}

#[derive(Debug, Clone)]
struct El {
    tag: &'static str,
    attrs: Vec<(String, Attr)>,
    children: Vec<Node>,
}

impl El {
    fn set(&mut self, key: &str, value: Attr) {
        match self.attrs.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value,
            None => self.attrs.push((key.to_string(), value)),
        }
    }
    fn has(&self, key: &str) -> bool {
        self.attrs.iter().any(|(k, _)| k == key)
    }
}

/// Builder mirroring `h(tag, attrs, ...children)`: `None` attributes are dropped,
/// empty text children are dropped.
struct H(El);

fn h(tag: &'static str) -> H {
    H(El {
        tag,
        attrs: Vec::new(),
        children: Vec::new(),
    })
}

impl H {
    fn a(mut self, key: &str, value: impl Into<Option<String>>) -> Self {
        if let Some(v) = value.into() {
            self.0.attrs.push((key.to_string(), Attr::Str(v)));
        }
        self
    }
    fn s(self, key: &str, value: &str) -> Self {
        self.a(key, Some(value.to_string()))
    }
    fn flag(mut self, key: &str, on: bool) -> Self {
        if on {
            self.0.attrs.push((key.to_string(), Attr::Flag));
        }
        self
    }
    fn c(mut self, child: impl Into<Kids>) -> Self {
        for n in child.into().0 {
            if !matches!(&n, Node::Text(t) if t.is_empty()) {
                self.0.children.push(n);
            }
        }
        self
    }
    fn t(self, text: impl Into<String>) -> Self {
        self.c(Node::Text(text.into()))
    }
    fn done(self) -> Node {
        Node::El(self.0)
    }
}

struct Kids(Vec<Node>);
impl From<Node> for Kids {
    fn from(n: Node) -> Self {
        Kids(vec![n])
    }
}
impl From<Option<Node>> for Kids {
    fn from(n: Option<Node>) -> Self {
        Kids(n.into_iter().collect())
    }
}
impl From<Vec<Node>> for Kids {
    fn from(n: Vec<Node>) -> Self {
        Kids(n)
    }
}
impl From<H> for Kids {
    fn from(n: H) -> Self {
        Kids(vec![n.done()])
    }
}

// ---------------------------------------------------------------- JS value semantics

const NULL: Value = Value::Null;

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&NULL)
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// `String(v)` for the values content can hold.
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => i.to_string(),
            (None, Some(f)) if f.fract() == 0.0 && f.abs() < 1e21 => format!("{f:.0}"),
            (None, Some(f)) => f.to_string(),
            _ => n.to_string(),
        },
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    js_string(x)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `a || b` where both are displayed as text.
fn or(v: &Value, fallback: &str) -> String {
    if truthy(v) {
        js_string(v)
    } else {
        fallback.to_string()
    }
}

/// The value as text when truthy (`f.x ? … : null`).
fn opt(v: &Value) -> Option<String> {
    truthy(v).then(|| js_string(v))
}

fn lines(v: &Value) -> Vec<String> {
    let s = if truthy(v) {
        js_string(v)
    } else {
        String::new()
    };
    s.split('\n')
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn anchor(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    let start = chars.len().saturating_sub(8);
    format!("b-{}", chars[start..].iter().collect::<String>())
}

/// `encodeURIComponent`.
fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn safe_href(href: &str) -> String {
    let lower = href.to_ascii_lowercase();
    let ok = lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with('#')
        || (href.starts_with('/') && !href.starts_with("//"));
    if ok { href.to_string() } else { "#".into() }
}

// ---------------------------------------------------------------- helpers

fn inline(nodes: &Value) -> Vec<Node> {
    let mut out = Vec::new();
    for n in nodes.as_array().map(Vec::as_slice).unwrap_or_default() {
        match get(n, "type").as_str() {
            Some("text") => {
                let mut node = Node::Text(or(get(n, "text"), ""));
                for m in get(n, "marks")
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                {
                    let tag = match m.as_str() {
                        Some("bold") => "strong",
                        Some("italic") => "em",
                        _ => "code",
                    };
                    node = h(tag).c(node).done();
                }
                out.push(node);
            }
            Some("link") => out.push(
                h("a")
                    .a("href", Some(safe_href(&or(get(n, "href"), ""))))
                    .c(inline(get(n, "content")))
                    .done(),
            ),
            Some("hard_break") => out.push(h("br").done()),
            _ => {}
        }
    }
    // an empty text node is dropped by h(); keep the same behaviour
    out.retain(|n| !matches!(n, Node::Text(t) if t.is_empty()));
    out
}

fn richtext(doc: &Value) -> Option<Node> {
    if get(doc, "type").as_str() != Some("doc") {
        return None;
    }
    let mut root = h("div").s("class", "rt");
    for b in get(doc, "content")
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let content = get(b, "content");
        let node = match get(b, "type").as_str() {
            Some("heading") => {
                let level = get(b, "level")
                    .as_f64()
                    .filter(|l| *l != 0.0)
                    .unwrap_or(2.0);
                let tag = match level.clamp(2.0, 4.0) as i64 {
                    3 => "h3",
                    4 => "h4",
                    _ => "h2",
                };
                h(tag).c(inline(content))
            }
            Some(kind @ ("bullet_list" | "ordered_list")) => {
                let items = content
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .map(|i| h("li").c(inline(get(i, "content"))).done())
                    .collect::<Vec<_>>();
                h(if kind == "bullet_list" { "ul" } else { "ol" }).c(items)
            }
            Some("quote") => h("blockquote").c(inline(content)),
            _ => h("p").c(inline(content)),
        };
        root = root.c(node);
    }
    Some(root.done())
}

fn href_of(value: &Value, refs: &Value) -> Option<String> {
    if !truthy(value) {
        return None;
    }
    Some(match get(value, "kind").as_str() {
        Some("url") => safe_href(&or(get(value, "url"), "")),
        Some("content") => {
            let id = js_string(get(value, "contentId"));
            or(get(get(get(refs, "contents"), &id), "path"), "#")
        }
        _ => "#".into(),
    })
}

fn link(value: &Value, refs: &Value, cls: &str, fallback: &str) -> Option<Node> {
    if !truthy(value) {
        return None;
    }
    Some(
        h("a")
            .s("class", cls)
            .a("href", href_of(value, refs))
            .t(or(get(value, "label"), fallback))
            .done(),
    )
}

/// Classes framing an image: chosen format and point to keep visible (see blocks.css).
fn framing(value: &Value, asset: &Value) -> String {
    let mut out = String::new();
    if let Some(r) = get(value, "ratio")
        .as_str()
        .filter(|r| epiccms_domain::document::ASSET_RATIOS.contains(r))
    {
        out.push_str(&format!(" crop-{}", r.replace(':', "x")));
    }
    let own = get(value, "focus");
    let focus = if truthy(own) {
        own
    } else {
        get(asset, "focus")
    };
    if let (Some(x), Some(y)) = (get(focus, "x").as_f64(), get(focus, "y").as_f64()) {
        let step = |n: f64| (n.clamp(0.0, 1.0) * 20.0).round() as u32 * 5;
        out.push_str(&format!(" focus fx-{} fy-{}", step(x), step(y)));
    }
    out
}

fn image(value: &Value, refs: &Value, cls: &str) -> Option<Node> {
    let id = get(value, "assetId");
    if !truthy(id) {
        return None;
    }
    let id = js_string(id);
    let a = get(get(refs, "assets"), &id);
    if !truthy(a) {
        return Some(
            h("div")
                .s("class", &format!("{cls} img-pending"))
                .s("data-asset-pending", &id)
                .t("Image en cours de traitement…")
                .done(),
        );
    }
    let alt = if truthy(get(value, "alt")) {
        js_string(get(value, "alt"))
    } else {
        or(get(a, "alt"), "")
    };
    let num = |v: &Value| (!v.is_null()).then(|| js_string(v));
    let img = h("img")
        .s("class", &format!("{cls}{}", framing(value, a)))
        .a("src", Some(js_string(get(a, "url"))))
        .s("alt", &alt)
        .a("width", num(get(a, "width")))
        .a("height", num(get(a, "height")))
        .s("loading", "lazy")
        .done();
    let size = get(a, "size").as_f64().unwrap_or(f64::NAN);
    let mut variants: Vec<&Value> = get(a, "variants")
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|v| get(v, "size").as_f64().is_some_and(|s| s < size))
        .collect();
    variants.sort_by(|x, y| {
        let (a, b) = (
            get(x, "size").as_f64().unwrap_or(0.0),
            get(y, "size").as_f64().unwrap_or(0.0),
        );
        a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
    });
    if variants.is_empty() {
        return Some(img);
    }
    let sources = variants
        .into_iter()
        .map(|v| {
            h("source")
                .a("type", Some(js_string(get(v, "mime"))))
                .a("srcset", Some(js_string(get(v, "url"))))
                .a("width", num(get(v, "width")))
                .a("height", num(get(v, "height")))
                .done()
        })
        .collect::<Vec<_>>();
    Some(h("picture").c(sources).c(img).done())
}

/// `field(name, tag, value, attrs)`: extra attributes first, then `data-epic-field`.
fn field(name: &str, tag: &'static str, value: &Value, attrs: &[(&str, &str)]) -> Option<Node> {
    let text = opt(value)?;
    let mut e = h(tag);
    for (k, v) in attrs {
        e = e.s(k, v);
    }
    Some(e.s("data-epic-field", name).t(text).done())
}

fn heading(f: &Value, tag: &'static str) -> Option<Node> {
    if f.get("heading").is_some() {
        field("heading", tag, get(f, "heading"), &[])
    } else {
        None
    }
}

fn f_el(tag: &'static str, name: &str) -> H {
    h(tag).s("data-epic-field", name)
}

const ICONS: &[(&str, &str)] = &[
    (
        "star",
        "M12 3l2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2L3 9.6l6.2-.9z",
    ),
    (
        "heart",
        "M12 20s-7-4.4-9-8.6C1.6 8 3.6 5 6.6 5c2 0 3.2 1 5.4 3 2.2-2 3.4-3 5.4-3 3 0 5 3 3.6 6.4C19 15.6 12 20 12 20z",
    ),
    ("leaf", "M5 19c8 0 14-6 14-14-8 0-14 6-14 14zm0 0l7-7"),
    ("shield", "M12 3l8 3v6c0 4.5-3.4 8-8 9-4.6-1-8-4.5-8-9V6z"),
    ("clock", "M12 3a9 9 0 100 18 9 9 0 000-18zm0 4v5l3 2"),
    (
        "map",
        "M12 21s-6-5.5-6-11a6 6 0 0112 0c0 5.5-6 11-6 11zm0-9a2 2 0 100-4 2 2 0 000 4z",
    ),
    (
        "users",
        "M9 11a3 3 0 100-6 3 3 0 000 6zm8 1a2.5 2.5 0 100-5M3 20c0-3 3-5 6-5s6 2 6 5m2-5c2.5 0 4 1.6 4 4",
    ),
    ("tool", "M14 6a4 4 0 005 5l-8 8-3-3 8-8a4 4 0 01-2-2z"),
    ("chat", "M4 5h16v11H9l-5 4z"),
    ("check", "M5 12l4 4 10-10"),
];

fn icon(name: &Value) -> Node {
    let key = name.as_str().unwrap_or("");
    let d = ICONS
        .iter()
        .find(|(k, _)| *k == key)
        .or_else(|| ICONS.iter().find(|(k, _)| *k == "check"))
        .map(|(_, d)| *d)
        .unwrap_or_default();
    h("svg")
        .s("class", "ico")
        .s("viewBox", "0 0 24 24")
        .s("aria-hidden", "true")
        .c(h("path").s("d", d))
        .done()
}

pub const LABELS: &[(&str, &str)] = &[
    ("hero", "Hero"),
    ("hero_split", "Hero image à côté"),
    ("page_header", "Bandeau de page"),
    ("hero_video", "Hero vidéo"),
    ("text", "Texte"),
    ("text_image", "Texte et image"),
    ("quote", "Citation"),
    ("marquee", "Bandeau défilant"),
    ("stats", "Chiffres clés"),
    ("stat_item", "Chiffre"),
    ("steps", "Étapes"),
    ("step_item", "Étape"),
    ("timeline", "Frise chronologique"),
    ("timeline_item", "Date"),
    ("columns", "Colonnes de texte"),
    ("column_item", "Colonne"),
    ("callout", "Encadré"),
    ("cards", "Grille de cartes"),
    ("card", "Carte"),
    ("features", "Avantages"),
    ("feature_item", "Avantage"),
    ("team", "Équipe"),
    ("team_member", "Membre"),
    ("testimonials", "Témoignages"),
    ("testimonial", "Témoignage"),
    ("logos", "Logos clients"),
    ("logo_item", "Logo"),
    ("gallery", "Galerie"),
    ("gallery_item", "Image"),
    ("cta_banner", "Appel à l'action"),
    ("pricing", "Tarifs"),
    ("pricing_plan", "Offre"),
    ("comparison", "Comparatif"),
    ("comparison_row", "Ligne"),
    ("contact", "Coordonnées"),
    ("experiment", "Test A/B"),
    ("form", "Formulaire"),
    ("form_field", "Champ de formulaire"),
    ("newsletter", "Lettre d'information"),
    ("media", "Média"),
    ("video", "Vidéo"),
    ("map", "Plan d'accès"),
    ("embed", "Contenu externe"),
    ("faq", "FAQ"),
    ("faq_item", "Question"),
    ("tabs", "Onglets"),
    ("tab_item", "Onglet"),
    ("accordion", "Accordéon"),
    ("accordion_item", "Panneau"),
    ("table", "Tableau"),
    ("divider", "Séparateur"),
    ("breadcrumb", "Fil d'Ariane"),
    ("toc", "Sommaire"),
    ("link_list", "Liste de liens"),
    ("link_item", "Lien"),
    ("products", "Produits"),
    ("product_item", "Produit"),
    ("category_products", "Produits d’une catégorie"),
    ("new_products", "Nouveautés"),
    ("sale_products", "Promotions"),
    ("best_sellers", "Meilleures ventes"),
];

// ---------------------------------------------------------------- blocks

#[derive(Default, Clone)]
struct Ctx {
    id: String,
    first: bool,
    group: Option<String>,
    headings: Option<Vec<(String, String)>>,
    /// `experiment` property of an A/B test block.
    test: Value,
}

fn items(f: &Value, refs: &Value) -> Vec<Node> {
    blocks(get(f, "items"), refs, &Ctx::default())
}

fn shop_id(reference: &Value) -> Option<String> {
    let id = get(reference, "id").as_str()?;
    if get(reference, "provider") == "prestashop" {
        epiccms_domain::document::valid_prestashop_id(id).then(|| format!("ps-{id}"))
    } else {
        epiccms_domain::document::valid_product_id(id).then(|| id.to_owned())
    }
}

fn shop_link(id: &str, kind: &str) -> String {
    if let Some(number) = id.strip_prefix("ps-") {
        format!("/index.php?controller={kind}&id_{kind}={number}")
    } else if kind == "product" {
        format!("/detail/{id}")
    } else {
        format!("/navigation/{id}")
    }
}

fn render(component: &str, f: &Value, refs: &Value, ctx: &Ctx) -> Option<Node> {
    let n = match component {
        "hero" => h("section")
            .s(
                "class",
                &format!("hero hero-{}", or(get(f, "variant"), "dark")),
            )
            .c(h("div")
                .s("class", "hero-text")
                .c(field(
                    "eyebrow",
                    "p",
                    get(f, "eyebrow"),
                    &[("class", "eyebrow")],
                ))
                .c(f_el("h1", "title").t(or(get(f, "title"), "")))
                .c(f_el("div", "description").c(richtext(get(f, "description"))))
                .c(link(get(f, "cta"), refs, "btn", "En savoir plus")))
            .c(image(get(f, "image"), refs, "hero-img")),
        "hero_split" => h("section")
            .s(
                "class",
                &format!("split split-{}", or(get(f, "image_side"), "right")),
            )
            .c(h("div")
                .s("class", "split-text")
                .c(field(
                    "eyebrow",
                    "p",
                    get(f, "eyebrow"),
                    &[("class", "eyebrow")],
                ))
                .c(f_el("h1", "title").t(or(get(f, "title"), "")))
                .c(f_el("div", "text").c(richtext(get(f, "text"))))
                .c(h("div")
                    .s("class", "actions")
                    .c(link(get(f, "cta"), refs, "btn", "En savoir plus"))
                    .c(link(
                        get(f, "secondary"),
                        refs,
                        "btn btn-ghost",
                        "En savoir plus",
                    ))))
            .c(h("div")
                .s("class", "split-media")
                .c(image(get(f, "image"), refs, "split-img"))),
        "page_header" => h("header")
            .s(
                "class",
                &format!("page-header tone-{}", or(get(f, "tone"), "tinted")),
            )
            .c(field(
                "eyebrow",
                "p",
                get(f, "eyebrow"),
                &[("class", "eyebrow")],
            ))
            .c(f_el("h1", "title").t(or(get(f, "title"), "")))
            .c(field("intro", "p", get(f, "intro"), &[("class", "lead")])),
        "hero_video" => h("section")
            .s("class", "hero hero-dark hero-video")
            .c(h("div")
                .s("class", "hero-text")
                .c(f_el("h1", "title").t(or(get(f, "title"), "")))
                .c(field(
                    "subtitle",
                    "p",
                    get(f, "subtitle"),
                    &[("class", "lead")],
                ))
                .c(link(get(f, "cta"), refs, "btn", "En savoir plus")))
            .c(h("a")
                .s("class", "video-thumb")
                .a(
                    "href",
                    Some(href_of(get(f, "video"), refs).unwrap_or_else(|| "#".into())),
                )
                .s("aria-label", "Lire la vidéo")
                .c(image(get(f, "poster"), refs, "hero-img"))
                .c(h("span").s("class", "play").s("aria-hidden", "true").t("▶"))),
        "text" => h("section")
            .s("class", "text-block")
            .c(heading(f, "h2"))
            .c(f_el("div", "body").c(richtext(get(f, "body")))),
        "text_image" => h("section")
            .s(
                "class",
                &format!("text-image split-{}", or(get(f, "image_side"), "right")),
            )
            .c(h("div")
                .c(heading(f, "h2"))
                .c(f_el("div", "body").c(richtext(get(f, "body"))))
                .c(link(get(f, "link"), refs, "text-link", "En savoir plus")))
            .c(image(get(f, "image"), refs, "ti-img")),
        "quote" => {
            let caption = (truthy(get(f, "author")) || truthy(get(f, "role"))).then(|| {
                h("figcaption")
                    .c(image(get(f, "photo"), refs, "avatar"))
                    .c(h("span")
                        .c(field("author", "strong", get(f, "author"), &[]))
                        .c(field("role", "span", get(f, "role"), &[])))
                    .done()
            });
            h("figure")
                .s("class", "quote-block")
                .c(f_el("blockquote", "quote").t(or(get(f, "quote"), "")))
                .c(caption)
        }
        "marquee" => {
            let words = lines(get(f, "items"));
            let mut row = words.clone();
            while !row.is_empty() && row.len() < 8 {
                row.extend(words.iter().cloned());
            }
            let half = |hidden: bool| {
                row.iter()
                    .map(|w| {
                        h("span")
                            .s("class", "marquee-item")
                            .a("aria-hidden", hidden.then(|| "true".to_string()))
                            .t(w.clone())
                            .done()
                    })
                    .collect::<Vec<_>>()
            };
            h("section")
                .s(
                    "class",
                    &format!(
                        "marquee marquee-{} marquee-{}",
                        or(get(f, "style"), "accent"),
                        or(get(f, "speed"), "normal")
                    ),
                )
                .s("aria-label", &words.join(", "))
                .c(h("div")
                    .s("class", "marquee-track")
                    .s("data-epic-field", "items")
                    .c(half(false))
                    .c(half(true)))
        }
        "stat_item" => h("div")
            .s("class", "stat")
            .c(f_el("strong", "value").t(or(get(f, "value"), "")))
            .c(f_el("span", "label").t(or(get(f, "label"), ""))),
        "stats" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("div").s("class", "stats").c(items(f, refs))),
        "step_item" => h("li")
            .s("class", "step")
            .c(f_el("h3", "title").t(or(get(f, "title"), "")))
            .c(field("body", "p", get(f, "body"), &[])),
        "steps" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("ol").s("class", "steps").c(items(f, refs))),
        "timeline_item" => h("li")
            .s("class", "tl-item")
            .c(f_el("time", "date").t(or(get(f, "date"), "")))
            .c(f_el("h3", "title").t(or(get(f, "title"), "")))
            .c(field("body", "p", get(f, "body"), &[])),
        "timeline" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("ol").s("class", "timeline").c(items(f, refs))),
        "column_item" => h("div")
            .s("class", "col")
            .c(field("heading", "h3", get(f, "heading"), &[]))
            .c(f_el("div", "body").c(richtext(get(f, "body")))),
        "columns" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("div")
                .s(
                    "class",
                    &format!("grid cols-{}", or(get(f, "columns"), "2")),
                )
                .c(items(f, refs))),
        "callout" => h("aside")
            .s(
                "class",
                &format!("callout callout-{}", or(get(f, "tone"), "info")),
            )
            .s("role", "note")
            .c(field("title", "strong", get(f, "title"), &[]))
            .c(f_el("p", "body").t(or(get(f, "body"), ""))),
        "card" => h("article")
            .s("class", "card")
            .c(image(get(f, "image"), refs, "card-img"))
            .c(f_el("h3", "title").t(or(get(f, "title"), "")))
            .c(field("body", "p", get(f, "body"), &[]))
            .c(link(get(f, "link"), refs, "card-link", "En savoir plus")),
        "cards" => h("section")
            .s("class", "cards-block")
            .c(heading(f, "h2"))
            .c(h("div")
                .s(
                    "class",
                    &format!("cards cols-{}", or(get(f, "columns"), "3")),
                )
                .c(items(f, refs))),
        "feature_item" => h("div")
            .s("class", "feature")
            .c(icon(get(f, "icon")))
            .c(f_el("h3", "title").t(or(get(f, "title"), "")))
            .c(field("body", "p", get(f, "body"), &[])),
        "features" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(field("intro", "p", get(f, "intro"), &[("class", "lead")]))
            .c(h("div").s("class", "grid cols-3").c(items(f, refs))),
        "team_member" => h("article")
            .s("class", "person")
            .c(image(get(f, "photo"), refs, "person-img"))
            .c(f_el("h3", "name").t(or(get(f, "name"), "")))
            .c(field("role", "p", get(f, "role"), &[("class", "muted")]))
            .c(field("bio", "p", get(f, "bio"), &[]))
            .c(link(get(f, "link"), refs, "text-link", "En savoir plus")),
        "team" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("div").s("class", "grid cols-4").c(items(f, refs))),
        "testimonial" => h("figure")
            .s("class", "testimonial")
            .c(f_el("blockquote", "quote").t(or(get(f, "quote"), "")))
            .c(h("figcaption")
                .c(image(get(f, "photo"), refs, "avatar"))
                .c(h("span")
                    .c(f_el("strong", "author").t(or(get(f, "author"), "")))
                    .c(field("role", "span", get(f, "role"), &[])))),
        "testimonials" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("div").s("class", "grid cols-3").c(items(f, refs))),
        "logo_item" => {
            let inner = image(get(f, "image"), refs, "logo-img").unwrap_or_else(|| {
                h("span")
                    .s("class", "logo-name")
                    .t(or(get(f, "name"), ""))
                    .done()
            });
            let title = (!get(f, "name").is_null()).then(|| js_string(get(f, "name")));
            if truthy(get(f, "link")) {
                h("a")
                    .s("class", "logo-item")
                    .a("href", href_of(get(f, "link"), refs))
                    .a("title", title)
                    .c(inner)
            } else {
                h("div").s("class", "logo-item").a("title", title).c(inner)
            }
        }
        "logos" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("div").s("class", "logos").c(items(f, refs))),
        "gallery_item" => h("figure")
            .s("class", "gallery-item")
            .c(image(get(f, "image"), refs, "gallery-img"))
            .c(field("caption", "figcaption", get(f, "caption"), &[])),
        "gallery" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("div")
                .s(
                    "class",
                    &format!("grid cols-{}", or(get(f, "columns"), "3")),
                )
                .c(items(f, refs))),
        "cta_banner" => h("section")
            .s(
                "class",
                &format!("cta cta-{}", or(get(f, "tone"), "accent")),
            )
            .c(h("div")
                .c(f_el("h2", "title").t(or(get(f, "title"), "")))
                .c(field("text", "p", get(f, "text"), &[])))
            .c(h("div")
                .s("class", "actions")
                .c(link(get(f, "primary"), refs, "btn", "En savoir plus"))
                .c(link(
                    get(f, "secondary"),
                    refs,
                    "btn btn-ghost",
                    "En savoir plus",
                ))),
        "pricing_plan" => {
            let features = lines(get(f, "features"));
            let list = (!features.is_empty()).then(|| {
                f_el("ul", "features")
                    .c(features
                        .iter()
                        .map(|l| h("li").t(l.clone()).done())
                        .collect::<Vec<_>>())
                    .done()
            });
            let class = if truthy(get(f, "highlighted")) {
                "plan plan-hl"
            } else {
                "plan"
            };
            h("article")
                .s("class", class)
                .c(f_el("h3", "name").t(or(get(f, "name"), "")))
                .c(h("p")
                    .s("class", "price")
                    .c(f_el("strong", "price").t(or(get(f, "price"), "")))
                    .c(field("period", "span", get(f, "period"), &[])))
                .c(list)
                .c(link(get(f, "cta"), refs, "btn", "Choisir"))
        }
        "pricing" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(field("intro", "p", get(f, "intro"), &[("class", "lead")]))
            .c(h("div").s("class", "plans").c(items(f, refs))),
        "comparison_row" => h("tr")
            .c(h("th")
                .s("scope", "row")
                .s("data-epic-field", "feature")
                .t(or(get(f, "feature"), "")))
            .c(f_el("td", "a").t(or(get(f, "a"), "—")))
            .c(f_el("td", "b").t(or(get(f, "b"), "—"))),
        "comparison" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("div").s("class", "table-wrap").c(h("table")
                .s("class", "table")
                .c(h("thead").c(h("tr")
                    .c(h("th").t(""))
                    .c(h("th").s("scope", "col").t(or(get(f, "label_a"), "A")))
                    .c(h("th").s("scope", "col").t(or(get(f, "label_b"), "B")))))
                .c(h("tbody").c(items(f, refs))))),
        "contact" => {
            let mut dl = h("dl");
            if let Some(email) = opt(get(f, "email")) {
                dl = dl
                    .c(h("dt").t("E-mail"))
                    .c(h("dd").c(h("a").s("href", &format!("mailto:{email}")).t(email)));
            }
            if let Some(phone) = opt(get(f, "phone")) {
                let tel: String = phone
                    .chars()
                    .filter(|c| *c == '+' || c.is_ascii_digit())
                    .collect();
                dl = dl
                    .c(h("dt").t("Téléphone"))
                    .c(h("dd").c(h("a").s("href", &format!("tel:{tel}")).t(phone)));
            }
            if let Some(address) = opt(get(f, "address")) {
                dl = dl
                    .c(h("dt").t("Adresse"))
                    .c(h("dd").s("class", "pre").t(address));
            }
            if let Some(hours) = opt(get(f, "hours")) {
                dl = dl
                    .c(h("dt").t("Horaires"))
                    .c(h("dd").s("class", "pre").t(hours));
            }
            h("section")
                .s("class", "section contact")
                .c(heading(f, "h2"))
                .c(field("text", "p", get(f, "text"), &[("class", "lead")]))
                .c(dl)
        }
        "experiment" => {
            let t = &ctx.test;
            let share = get(t, "share").as_i64();
            let live = share.is_some();
            let shown = if get(t, "show") == "b" { "b" } else { "a" };
            let part = |which: &str| {
                h("div")
                    .s("data-epic-variant", which)
                    .flag("hidden", which != shown)
                    .c(blocks(get(f, which), refs, &Ctx::default()))
            };
            h("div")
                .s("class", if live { "ab ab-live" } else { "ab" })
                .a(
                    "data-epic-experiment",
                    live.then(|| js_string(get(t, "id"))),
                )
                .a("data-epic-share", share.map(|s| s.to_string()))
                .a("data-epic-goal", live.then(|| js_string(get(t, "goal"))))
                .a(
                    "data-epic-events",
                    opt(get(refs, "experiments")).filter(|_| live),
                )
                .c(part("a"))
                .c(part("b"))
        }
        "form_field" => {
            let name = format!("f_{}", ctx.id);
            let required = get(f, "required") == &Value::Bool(true);
            let kind = get(f, "kind").as_str().unwrap_or("");
            let label = f_el("span", "label").t(or(get(f, "label"), "")).done();
            let mark = required.then(|| {
                h("span")
                    .s("class", "req")
                    .s("aria-hidden", "true")
                    .t(" *")
                    .done()
            });
            if kind == "checkbox" {
                h("label")
                    .s("class", "form-check")
                    .c(h("input")
                        .s("type", "checkbox")
                        .s("name", &name)
                        .s("value", "oui")
                        .flag("required", required))
                    .c(label)
                    .c(mark)
            } else {
                let control = match kind {
                    "textarea" => h("textarea")
                        .s("name", &name)
                        .s("rows", "5")
                        .s("maxlength", "5000")
                        .flag("required", required),
                    "choice" => {
                        let mut select = h("select")
                            .s("name", &name)
                            .flag("required", required)
                            .c(h("option").s("value", "").t("Choisir…"));
                        for c in lines(get(f, "choices")) {
                            select = select.c(h("option").s("value", &c).t(c.clone()));
                        }
                        select
                    }
                    _ => {
                        let (ty, auto) = match kind {
                            "email" => ("email", Some("email".to_string())),
                            "phone" => ("tel", Some("tel".to_string())),
                            _ => ("text", None),
                        };
                        h("input")
                            .s("type", ty)
                            .s("name", &name)
                            .s("maxlength", "500")
                            .a("autocomplete", auto)
                            .flag("required", required)
                    }
                };
                h("label")
                    .s("class", "form-field")
                    .c(h("span").c(label).c(mark))
                    .c(control)
            }
        }
        "form" => {
            let action = refs.get("forms").map(|forms| {
                format!(
                    "{}{}{}",
                    js_string(get(forms, "base")),
                    ctx.id,
                    or(get(forms, "query"), "")
                )
            });
            let consent = opt(get(f, "consent")).map(|text| {
                h("label")
                    .s("class", "form-check")
                    .c(h("input")
                        .s("type", "checkbox")
                        .s("name", "consent")
                        .s("value", "oui")
                        .flag("required", true))
                    .c(f_el("span", "consent").t(text))
                    .done()
            });
            h("section")
                .s("class", "section form-block")
                .c(heading(f, "h2"))
                .c(field("text", "p", get(f, "text"), &[("class", "lead")]))
                .c(h("form")
                    .s("data-epic-form", &ctx.id)
                    .s("method", "post")
                    .a("action", action)
                    .c(blocks(get(f, "items"), refs, &Ctx::default()))
                    .c(h("div")
                        .s("class", "form-trap")
                        .s("aria-hidden", "true")
                        .c(h("label").t("Site web").c(h("input")
                            .s("type", "text")
                            .s("name", "website")
                            .s("tabindex", "-1")
                            .s("autocomplete", "off"))))
                    .c(consent)
                    .c(h("button").s("class", "btn").s("type", "submit").c(f_el(
                        "span",
                        "button_label",
                    )
                    .t(or(get(f, "button_label"), "Envoyer"))))
                    .c(h("p")
                        .s("class", "form-status")
                        .s("role", "status")
                        .flag("data-epic-form-status", true)))
        }
        "newsletter" => {
            let button = or(get(f, "button_label"), "S'inscrire");
            h("section")
                .s("class", "cta cta-light newsletter")
                .c(h("div")
                    .c(f_el("h2", "title").t(or(get(f, "title"), "")))
                    .c(field("text", "p", get(f, "text"), &[]))
                    .c(field(
                        "privacy",
                        "p",
                        get(f, "privacy"),
                        &[("class", "small muted")],
                    )))
                .c(h("div")
                    .s("class", "actions")
                    .c(link(get(f, "action"), refs, "btn", &button)))
        }
        "media" => h("figure")
            .s(
                "class",
                &format!("media media-{}", or(get(f, "layout"), "contained")),
            )
            .c(image(get(f, "image"), refs, "media-img"))
            .c(field("caption", "figcaption", get(f, "caption"), &[])),
        "video" => {
            let label = format!("Lire la vidéo {}", or(get(f, "title"), ""));
            let poster = image(get(f, "poster"), refs, "video-img")
                .unwrap_or_else(|| h("span").s("class", "video-blank").done());
            h("figure")
                .s("class", "section video")
                .c(field("title", "h2", get(f, "title"), &[]))
                .c(h("a")
                    .s("class", "video-thumb")
                    .a(
                        "href",
                        Some(href_of(get(f, "video"), refs).unwrap_or_else(|| "#".into())),
                    )
                    .s("aria-label", label.trim())
                    .c(poster)
                    .c(h("span").s("class", "play").s("aria-hidden", "true").t("▶")))
                .c(field("caption", "figcaption", get(f, "caption"), &[]))
        }
        "map" => {
            let target = if truthy(get(f, "link")) {
                href_of(get(f, "link"), refs)
            } else {
                Some(format!(
                    "https://www.openstreetmap.org/search?query={}",
                    encode_uri_component(&or(get(f, "address"), ""))
                ))
            };
            h("section")
                .s("class", "section map")
                .c(field("title", "h2", get(f, "title"), &[]))
                .c(h("p")
                    .s("class", "pre")
                    .s("data-epic-field", "address")
                    .t(or(get(f, "address"), "")))
                .c(h("a")
                    .s("class", "btn")
                    .a("href", target)
                    .t("Voir sur la carte"))
                .c(field(
                    "directions",
                    "p",
                    get(f, "directions"),
                    &[("class", "pre muted")],
                ))
        }
        "embed" => h("section").s("class", "section").c(h("a")
            .s("class", "embed-card")
            .a(
                "href",
                Some(href_of(get(f, "link"), refs).unwrap_or_else(|| "#".into())),
            )
            .c(f_el("strong", "title").t(or(get(f, "title"), "")))
            .c(field("text", "span", get(f, "text"), &[]))
            .c(h("span").s("class", "muted small").t("Ouvrir ↗"))),
        "faq_item" => h("details")
            .s("class", "faq-item")
            .c(f_el("summary", "question").t(or(get(f, "question"), "")))
            .c(richtext(get(f, "answer"))),
        "faq" | "accordion" => h("section")
            .s("class", "faq")
            .c(heading(f, "h2"))
            .c(items(f, refs)),
        "tab_item" => h("details")
            .s("class", "tab")
            .a("name", ctx.group.clone())
            .flag("open", ctx.first)
            .c(f_el("summary", "label").t(or(get(f, "label"), "")))
            .c(f_el("div", "body").c(richtext(get(f, "body")))),
        "tabs" => {
            let group = format!("tabs-{}", anchor(&ctx.id));
            let inner = Ctx {
                group: Some(group),
                ..Ctx::default()
            };
            h("section")
                .s("class", "section tabs")
                .c(heading(f, "h2"))
                .c(blocks(get(f, "items"), refs, &inner))
        }
        "accordion_item" => h("details")
            .s("class", "faq-item")
            .c(f_el("summary", "title").t(or(get(f, "title"), "")))
            .c(f_el("div", "body").c(richtext(get(f, "body")))),
        "table" => {
            let mut rows: Vec<Vec<String>> = lines(get(f, "rows"))
                .iter()
                .map(|r| r.split(';').map(|c| c.trim().to_string()).collect())
                .collect();
            let head = (truthy(get(f, "header")) && !rows.is_empty()).then(|| rows.remove(0));
            let head = head.map(|cells| {
                h("thead")
                    .c(h("tr").c(cells
                        .into_iter()
                        .map(|c| h("th").s("scope", "col").t(c).done())
                        .collect::<Vec<_>>()))
                    .done()
            });
            let body = rows
                .into_iter()
                .map(|r| {
                    h("tr")
                        .c(r.into_iter()
                            .map(|c| h("td").t(c).done())
                            .collect::<Vec<_>>())
                        .done()
                })
                .collect::<Vec<_>>();
            h("section")
                .s("class", "section")
                .c(heading(f, "h2"))
                .c(h("div").s("class", "table-wrap").c(h("table")
                    .s("class", "table")
                    .c(field("caption", "caption", get(f, "caption"), &[]))
                    .c(head)
                    .c(h("tbody").c(body))))
        }
        "divider" => {
            if get(f, "style").as_str() == Some("space") {
                h("div").s("class", "spacer").s("aria-hidden", "true")
            } else {
                h("hr").s(
                    "class",
                    &format!("divider divider-{}", or(get(f, "style"), "line")),
                )
            }
        }
        "link_item" => h("li").c(link(get(f, "link"), refs, "", "Lien")).c(field(
            "description",
            "span",
            get(f, "description"),
            &[("class", "muted small")],
        )),
        "breadcrumb" => h("nav")
            .s("class", "breadcrumb")
            .s("aria-label", "Fil d'Ariane")
            .c(h("ol").c(items(f, refs))),
        "toc" => {
            let title = or(get(f, "title"), "Sommaire");
            let entries = ctx
                .headings
                .clone()
                .unwrap_or_default()
                .into_iter()
                .map(|(a, label)| {
                    h("li")
                        .c(h("a").s("href", &format!("#{a}")).t(label))
                        .done()
                })
                .collect::<Vec<_>>();
            h("nav")
                .s("class", "section toc")
                .s("aria-label", &title)
                .c(f_el("strong", "title").t(title.clone()))
                .c(h("ol").c(entries))
        }
        "link_list" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(h("ul").s("class", "link-list").c(items(f, refs))),
        "product_item" => {
            let product = get(f, "product");
            let id = shop_id(product);
            let fallback = id.as_ref().map(|id| {
                h("a")
                    .s("class", "product-link")
                    .s("href", &shop_link(id, "product"))
                    .t(or(get(product, "label"), "Voir le produit"))
                    .done()
            });
            h("article")
                .s("class", "product")
                .a("data-epic-product", id)
                .c(h("slot")
                    .s("name", &format!("product-{}", ctx.id))
                    .c(fallback))
        }
        "products" => h("section")
            .s("class", "section")
            .c(heading(f, "h2"))
            .c(field("intro", "p", get(f, "intro"), &[("class", "lead")]))
            .c(h("div")
                .s(
                    "class",
                    &format!("grid cols-{}", or(get(f, "columns"), "4")),
                )
                .c(items(f, refs))),
        "category_products" | "new_products" | "sale_products" | "best_sellers" => {
            let category = get(f, "category");
            let id = shop_id(category);
            let limit = get(f, "limit")
                .as_f64()
                .filter(|l| l.fract() == 0.0 && (1.0..=24.0).contains(l))
                .map(|l| l as i64)
                .unwrap_or(8);
            if component != "category_products" {
                let order = match component {
                    "new_products" => "newest",
                    "sale_products" => "sale",
                    _ => "topseller",
                };
                return Some(
                    h("section")
                        .s("class", "section")
                        .c(heading(f, "h2"))
                        .c(h("div")
                            .s("class", "category-products")
                            .s("data-epic-collection", order)
                            .s("data-epic-limit", &limit.to_string())
                            .c(h("slot").s("name", &format!("category-{}", ctx.id))))
                        .done(),
                );
            }
            let fallback = id.as_ref().map(|id| {
                h("a")
                    .s("class", "product-link")
                    .s("href", &shop_link(id, "category"))
                    .t(or(get(category, "label"), "Voir la catégorie"))
                    .done()
            });
            h("section")
                .s("class", "section")
                .c(heading(f, "h2"))
                .c(field("intro", "p", get(f, "intro"), &[("class", "lead")]))
                .c(h("div")
                    .s("class", "category-products")
                    .a("data-epic-category", id.clone())
                    .a("data-epic-limit", id.as_ref().map(|_| limit.to_string()))
                    .a(
                        "data-epic-order",
                        id.as_ref().map(|_| or(get(f, "order"), "topseller")),
                    )
                    .c(h("slot")
                        .s("name", &format!("category-{}", ctx.id))
                        .c(fallback)))
        }
        _ => return None,
    };
    Some(n.done())
}

fn blocks(list: &Value, refs: &Value, ctx: &Ctx) -> Vec<Node> {
    let items = list.as_array().map(Vec::as_slice).unwrap_or_default();
    let headings = ctx.headings.clone().unwrap_or_else(|| {
        items
            .iter()
            .filter(|b| {
                let f = get(b, "fields");
                get(b, "component").as_str() != Some("toc")
                    && (truthy(get(f, "heading"))
                        || (get(b, "component").as_str() != Some("hero")
                            && truthy(get(f, "title"))))
            })
            .map(|b| {
                let f = get(b, "fields");
                let label = if truthy(get(f, "heading")) {
                    js_string(get(f, "heading"))
                } else {
                    js_string(get(f, "title"))
                };
                (anchor(&js_string(get(b, "id"))), label)
            })
            .collect()
    });
    items
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let component = js_string(get(b, "component"));
            let id = js_string(get(b, "id"));
            let inner = Ctx {
                id: id.clone(),
                first: i == 0,
                group: ctx.group.clone(),
                headings: Some(headings.clone()),
                test: get(b, "experiment").clone(),
            };
            let fields = match get(b, "fields") {
                v @ Value::Object(_) => v.clone(),
                _ => Value::Object(Map::new()),
            };
            let node = render(&component, &fields, refs, &inner).unwrap_or_else(|| {
                h("div")
                    .s("class", "unknown")
                    .t(format!("Composant inconnu : {component}"))
                    .done()
            });
            let Node::El(mut el) = node else {
                return node;
            };
            let label = LABELS
                .iter()
                .find(|(k, _)| *k == component)
                .map(|(_, l)| l.to_string())
                .unwrap_or_else(|| component.clone());
            el.set("data-epic-block-id", Attr::Str(id.clone()));
            el.set("data-epic-component", Attr::Str(label));
            if ctx.group.is_none() && !el.has("id") {
                el.set("id", Attr::Str(anchor(&id)));
            }
            let mut classes = style_classes(get(b, "style"));
            if !classes.is_empty() {
                if let Some((_, Attr::Str(own))) = el.attrs.iter().find(|(k, _)| k == "class")
                    && !own.is_empty()
                {
                    classes = format!("{own} {classes}");
                }
                el.set("class", Attr::Str(classes));
            }
            Node::El(el)
        })
        .collect()
}

const STYLES: &[(&str, &str, &[&str])] = &[
    ("background", "bg", &["soft", "accent", "dark"]),
    ("spaceTop", "pt", &["none", "small", "large", "huge"]),
    ("spaceBottom", "pb", &["none", "small", "large", "huge"]),
    ("align", "align", &["left", "center", "right"]),
    ("width", "width", &["narrow", "wide", "full"]),
    ("hideOn", "hide", &["mobile", "desktop"]),
];

/// Classes of a block's `style`: only the known choices.
fn style_classes(style: &Value) -> String {
    let mut classes = vec![];
    let mut add = |obj: &Value, prefix: &str, choices: &[(&str, &str, &[&str])]| {
        for (key, name, allowed) in choices {
            if let Some(v) = obj
                .get(*key)
                .and_then(Value::as_str)
                .filter(|v| allowed.contains(v))
            {
                classes.push(format!("s-{prefix}{name}-{v}"));
            }
        }
    };
    add(style, "", STYLES);
    for (device, prefix) in [("desktop", "d-"), ("tablet", "t-"), ("mobile", "m-")] {
        if let Some(obj) = style.get(device) {
            add(obj, prefix, &STYLES[1..5]);
            add(
                obj,
                prefix,
                &[
                    ("textSize", "text", &["small", "medium", "large"]),
                    ("visibility", "visibility", &["visible", "hidden"]),
                ],
            );
        }
    }
    classes.join(" ")
}

// ---------------------------------------------------------------- serialisation

const VOID: &[&str] = &["br", "hr", "img", "source", "input"];

fn esc(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

fn to_html(node: &Node, out: &mut String) {
    match node {
        Node::Text(t) => esc(t, out),
        Node::El(e) => {
            out.push('<');
            out.push_str(e.tag);
            for (k, v) in &e.attrs {
                out.push(' ');
                out.push_str(k);
                if let Attr::Str(v) = v {
                    out.push_str("=\"");
                    esc(v, out);
                    out.push('"');
                }
            }
            out.push('>');
            if VOID.contains(&e.tag) {
                return;
            }
            for c in &e.children {
                to_html(c, out);
            }
            out.push_str("</");
            out.push_str(e.tag);
            out.push('>');
        }
    }
}

/// HTML of a list of blocks, identical to `toHtml(blocks(list, refs))` in render-core.js.
pub fn blocks_html(list: &Value, refs: &Value) -> String {
    let mut out = String::new();
    for n in blocks(list, refs, &Ctx::default()) {
        to_html(&n, &mut out);
    }
    out
}

/// Page shown after a form sent without script.
pub fn form_reply(message: &str, back: Option<&str>) -> String {
    let mut out = String::from(
        "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Formulaire</title><body style=\"font:18px/1.6 system-ui;max-width:36em;margin:18vh auto;padding:0 24px\"><p>",
    );
    esc(message, &mut out);
    out.push_str("</p>");
    if let Some(url) = back {
        out.push_str("<p><a href=\"");
        esc(url, &mut out);
        out.push_str("\">Retour à la page</a></p>");
    }
    out.push_str("</body></html>");
    out
}

// ---------------------------------------------------------------- theme (theme.js)

const FONTS: &[(&str, &str)] = &[
    (
        "grotesk",
        "system-ui, -apple-system, \"Segoe UI Variable Display\", \"Segoe UI\", \"Helvetica Neue\", Arial, sans-serif",
    ),
    (
        "serif",
        "\"Iowan Old Style\", \"Palatino Linotype\", Palatino, \"Book Antiqua\", Georgia, serif",
    ),
    (
        "didone",
        "Didot, \"Bodoni 72\", \"Bodoni MT\", \"Noto Serif Display\", \"Times New Roman\", serif",
    ),
    (
        "condensed",
        "Bahnschrift, \"DIN Alternate\", \"DIN Condensed\", \"Arial Narrow\", \"Roboto Condensed\", sans-serif",
    ),
    (
        "mono",
        "ui-monospace, \"Cascadia Code\", \"SF Mono\", Menlo, Consolas, monospace",
    ),
    (
        "rounded",
        "ui-rounded, \"SF Pro Rounded\", \"Arial Rounded MT Bold\", Nunito, \"Varela Round\", system-ui, sans-serif",
    ),
    (
        "slab",
        "Rockwell, \"Rockwell Nova\", \"Roboto Slab\", \"DejaVu Serif\", Cambria, Georgia, serif",
    ),
    (
        "humanist",
        "Optima, Candara, \"Gill Sans\", \"Noto Sans\", \"Trebuchet MS\", sans-serif",
    ),
];

const CHOICES: &[(&str, &[&str])] = &[
    ("mood", &["light", "dark"]),
    ("shape", &["soft", "sharp", "round"]),
    ("hero", &["split", "centered", "oversized", "editorial"]),
    (
        "effect",
        &["none", "aurora", "grid", "orbits", "stripes", "spotlight"],
    ),
    ("texture", &["none", "dots", "grid", "grain", "lines"]),
    (
        "cards",
        &["elevated", "outline", "filled", "brutal", "glass"],
    ),
    ("motion", &["subtle", "none", "lively", "bold"]),
    ("headings", &["normal", "uppercase", "italic"]),
    (
        "display_font",
        &[
            "grotesk",
            "serif",
            "didone",
            "condensed",
            "mono",
            "rounded",
            "slab",
            "humanist",
        ],
    ),
    (
        "body_font",
        &["grotesk", "serif", "humanist", "rounded", "mono"],
    ),
];

fn choice<'a>(theme: &'a Value, key: &str) -> &'a str {
    let allowed = CHOICES
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
        .unwrap_or(&[""]);
    theme
        .get(key)
        .and_then(Value::as_str)
        .and_then(|v| allowed.iter().find(|a| **a == v).copied())
        .unwrap_or(allowed[0])
}

fn hex(value: &Value, fallback: &str) -> String {
    let s = value.as_str().unwrap_or("");
    let Some(body) = s.strip_prefix('#') else {
        return fallback.into();
    };
    if !(body.len() == 3 || body.len() == 6) || !body.chars().all(|c| c.is_ascii_hexdigit()) {
        return fallback.into();
    }
    let full: String = if body.len() == 3 {
        body.chars().flat_map(|c| [c, c]).collect()
    } else {
        body.into()
    };
    format!("#{}", full.to_ascii_lowercase())
}

fn luminance(color: &str) -> f64 {
    let ch = |i: usize| {
        let c = u8::from_str_radix(&color[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(1) + 0.7152 * ch(3) + 0.0722 * ch(5)
}

fn on_color(color: &str) -> &'static str {
    if luminance(color) > 0.36 {
        "#111111"
    } else {
        "#ffffff"
    }
}

/// Root classes and validated custom properties of a `site_theme` global.
pub fn theme(theme: &Value) -> (String, String) {
    let mood = choice(theme, "mood");
    let defaults: [(&str, &str); 4] = if mood == "dark" {
        [
            ("background", "#0f1016"),
            ("ink", "#f2f0ea"),
            ("accent", "#8b7bff"),
            ("accent_2", "#3ee6b5"),
        ]
    } else {
        [
            ("background", "#faf8f4"),
            ("ink", "#1b1a22"),
            ("accent", "#3d5afe"),
            ("accent_2", "#ff7a59"),
        ]
    };
    let c = |k: &str| {
        let d = defaults
            .iter()
            .find(|(x, _)| *x == k)
            .map(|(_, v)| *v)
            .unwrap_or("#000000");
        hex(get(theme, k), d)
    };
    let classes = format!(
        "epic-theme t-mood-{} t-shape-{} t-hero-{} t-fx-{} t-tex-{} t-cards-{} t-motion-{} t-head-{} t-display-{}",
        mood,
        choice(theme, "shape"),
        choice(theme, "hero"),
        choice(theme, "effect"),
        choice(theme, "texture"),
        choice(theme, "cards"),
        choice(theme, "motion"),
        choice(theme, "headings"),
        choice(theme, "display_font"),
    );
    let font = |k: &str| {
        let key = choice(theme, k);
        FONTS
            .iter()
            .find(|(f, _)| *f == key)
            .map(|(_, v)| *v)
            .unwrap_or("")
    };
    let (accent, accent_2) = (c("accent"), c("accent_2"));
    let vars = format!(
        "--t-bg:{};--t-ink:{};--t-accent:{};--t-accent-2:{};--on-accent:{};--on-accent-2:{};--t-display:{};--t-body:{}",
        c("background"),
        c("ink"),
        accent,
        accent_2,
        on_color(&accent),
        on_color(&accent_2),
        font("display_font"),
        font("body_font"),
    );
    (classes, vars)
}

// ---------------------------------------------------------------- regions

pub struct Region<'a> {
    pub cms: &'a str,
    pub space: &'a str,
    /// The `data` object of a Delivery response.
    pub content: &'a Value,
    /// `content` field of the published `/globals/theme`, if any and requested.
    pub theme: Option<&'a Value>,
    pub field: &'a str,
    pub shadow: bool,
}

/// `<epic-region>` element: blocks of `field`, theme wrapper and, with `shadow`, a
/// declarative shadow root that isolates the kit's styles from the host page.
pub fn region(r: &Region) -> String {
    let data = r.content;
    let fields = get(data, "content");
    let refs = get(data, "references");
    let mut out = String::new();
    out.push_str("<epic-region");
    for (k, v) in [
        ("data-epic-space", r.space.to_string()),
        ("data-epic-content", js_string(get(data, "id"))),
        ("data-epic-locale", js_string(get(data, "locale"))),
        ("data-epic-revision", js_string(get(data, "revision"))),
        ("data-epic-field", r.field.to_string()),
    ] {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        esc(&v, &mut out);
        out.push('"');
    }
    out.push('>');
    if r.shadow {
        out.push_str("<template shadowrootmode=\"open\"><link rel=\"stylesheet\" href=\"");
        esc(
            &format!("{}/sdk/epic-region.css", r.cms.trim_end_matches('/')),
            &mut out,
        );
        out.push_str("\">");
    }
    let (classes, vars) = match r.theme {
        Some(t) => {
            let (c, v) = theme(t);
            (format!("epic-root {c}"), Some(v))
        }
        None => ("epic-root".to_string(), None),
    };
    out.push_str("<div class=\"");
    esc(&classes, &mut out);
    out.push('"');
    if let Some(v) = vars {
        out.push_str(" style=\"");
        esc(&v, &mut out);
        out.push('"');
    }
    out.push('>');
    let mut refs = refs.clone();
    if let (Some(o), Some(id)) = (refs.as_object_mut(), get(data, "id").as_str()) {
        o.insert(
            "experiments".into(),
            Value::String(format!(
                "{}/delivery/v1/{}/experiments/",
                r.cms.trim_end_matches('/'),
                r.space
            )),
        );
        o.insert(
            "forms".into(),
            serde_json::json!({
                "base": format!("{}/delivery/v1/{}/forms/{id}/", r.cms.trim_end_matches('/'), r.space),
                "query": format!("?locale={}", js_string(get(data, "locale"))),
            }),
        );
    }
    out.push_str(&blocks_html(get(fields, r.field), &refs));
    out.push_str("</div>");
    if r.shadow {
        out.push_str("</template>");
    }
    out.push_str("</epic-region>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn content_is_escaped_and_links_are_safe() {
        let list = json!([{"id":"0190a","component":"card","fields":{
            "title":"<script>alert(1)</script>",
            "link":{"kind":"url","url":"javascript:alert(1)","label":"\"x\""}}}]);
        let html = blocks_html(&list, &json!({}));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("href=\"#\""));
        assert!(html.contains("&quot;x&quot;"));
        assert!(!html.contains("<script"));
    }

    #[test]
    fn product_ids_are_checked() {
        let ok = "0123456789abcdef0123456789abcdef";
        let list = json!([
            {"id":"p1","component":"product_item","fields":{"product":{"provider":"shopware","id":ok,"label":"Bol"}}},
            {"id":"p2","component":"product_item","fields":{"product":{"provider":"shopware","id":"../x","label":"Bol"}}}
        ]);
        let html = blocks_html(&list, &json!({}));
        assert!(html.contains(&format!("href=\"/detail/{ok}\"")));
        assert!(html.contains("<slot name=\"product-p1\">"));
        assert!(html.contains("<slot name=\"product-p2\"></slot>"));
    }

    #[test]
    fn theme_values_are_validated() {
        let (classes, vars) =
            theme(&json!({"mood":"dark","accent":"red;}body{","motion":"none","display_font":"x"}));
        assert!(classes.contains("t-mood-dark") && classes.contains("t-motion-none"));
        assert!(classes.contains("t-display-grotesk"));
        assert!(vars.contains("--t-accent:#8b7bff"));
        assert!(!vars.contains("body{"));
    }

    #[test]
    fn region_wraps_in_a_shadow_root() {
        let data =
            json!({"id":"c1","locale":"fr-FR","revision":3,"content":{"body":[]},"references":{}});
        let html = region(&Region {
            cms: "https://cms.test/",
            space: "shop",
            content: &data,
            theme: None,
            field: "body",
            shadow: true,
        });
        assert!(html.starts_with("<epic-region data-epic-space=\"shop\" data-epic-content=\"c1\""));
        assert!(html.contains("<template shadowrootmode=\"open\"><link rel=\"stylesheet\" href=\"https://cms.test/sdk/epic-region.css\">"));
        assert!(html.ends_with("<div class=\"epic-root\"></div></template></epic-region>"));
    }
}
