//! Compile a compact editorial proposal to ordinary, validated kit documents.
//!
//! The model writes copy and picks an art direction (the `site_theme` global) and a
//! section kind per section; this module maps them to kit blocks. Every value is then
//! validated by the domain exactly like an editor's save: the model never writes
//! markup, styles or scripts, only enumerated choices, hex colours and plain text.
use super::*;
use epiccms_domain::document::Seo;

pub(crate) const THEME_PATH: &str = "/globals/theme";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Site {
    name: String,
    tagline: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    theme: Option<Map<String, Value>>,
    pages: Vec<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    path: String,
    label: String,
    eyebrow: Option<String>,
    title: String,
    intro: String,
    /// Hero image from the media library.
    image: Option<Image>,
    seo_title: String,
    description: String,
    cta: Option<Link>,
    #[serde(default)]
    sections: Vec<Section>,
    contact: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    label: String,
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    heading: Option<String>,
    text: Option<String>,
    cards: Option<Vec<Card>>,
    /// With `text`: an image beside the text.
    image: Option<Image>,
    gallery: Option<Vec<Picture>>,
    columns: Option<u8>,
    faq: Option<Vec<Entry>>,
    features: Option<Vec<Feature>>,
    stats: Option<Vec<Stat>>,
    steps: Option<Vec<Entry>>,
    timeline: Option<Vec<Dated>>,
    quote: Option<Quote>,
    marquee: Option<Vec<String>>,
    banner: Option<Banner>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    title: String,
    body: String,
}

/// An image of the space's media library, never a URL.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Image {
    asset: Uuid,
    alt: Option<String>,
}

impl Image {
    fn value(&self) -> Value {
        let mut v = json!({"assetId": self.asset});
        if let Some(alt) = self.alt.as_deref().filter(|a| !a.trim().is_empty()) {
            v["alt"] = json!(alt);
        }
        v
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Card {
    title: String,
    body: String,
    image: Option<Image>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Picture {
    image: Image,
    caption: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feature {
    icon: Option<String>,
    title: String,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stat {
    value: String,
    label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dated {
    date: String,
    title: String,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Quote {
    text: String,
    author: Option<String>,
    role: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Banner {
    text: Option<String>,
    primary: Link,
    secondary: Option<Link>,
    tone: Option<String>,
}

/// Section kinds, in the order the tool schema documents them.
const KINDS: &str =
    "text, cards, faq, features, stats, steps, timeline, quote, marquee, gallery or banner";

fn rich(text: &str) -> Value {
    json!({"type":"doc","content":text.lines().filter(|l|!l.trim().is_empty()).map(|l|json!({"type":"paragraph","content":[{"type":"text","text":l}]})).collect::<Vec<_>>()})
}

fn block(component: &str, fields: Value) -> Value {
    json!({"component":component,"fields":fields})
}
fn link(label: &str, path: &str) -> Value {
    json!({"kind":"url","label":label,"url":path})
}
fn items<T>(list: &[T], child: &str, f: impl Fn(&T) -> Value) -> Value {
    json!(list.iter().map(|x| block(child, f(x))).collect::<Vec<_>>())
}

/// Whether a proposed theme can apply to the space's website. Without a connected
/// site (no preview URL, no declaration) the theme drives the preview and the HTML
/// export. A connected site keeps its own design unless it declares `site_theme`
/// in its `siteBlocks`, at the version the theme would be written with.
pub(crate) fn theme_applies(space: &epiccms_persistence::spaces::SpaceRow, version: i32) -> bool {
    match &space.site_blocks {
        Some(blocks) => epiccms_domain::compatibility::supports(&blocks.0, "site_theme", version),
        None => space.preview_url.is_none(),
    }
}

/// JSON Schema of the `theme` argument, derived from the kit's `site_theme` so the
/// tool and the validation can never disagree.
pub fn theme_schema() -> Value {
    let theme = crate::kits::all()[0]
        .components
        .iter()
        .find(|c| c.schema.key == "site_theme")
        .expect("the starter kit has site_theme");
    let mut props = Map::new();
    for f in &theme.schema.fields {
        let p = match &f.kind {
            FieldKind::Select { options, .. } => {
                json!({"type":"string","enum":options,"description":f.label})
            }
            _ => {
                json!({"type":"string","pattern":"^#[0-9a-fA-F]{6}$","description":f.label})
            }
        };
        props.insert(f.key.clone(), p);
    }
    json!({"type":"object","additionalProperties":false,"properties":props,
        "description":"Art direction of the whole site: pick values that express this brand, not the defaults. Omit it when the context says the connected site keeps its own design."})
}

impl Site {
    /// Section blocks and nested items (or globals) this proposal compiles to.
    fn blocks(&self) -> (Vec<&'static str>, Vec<&'static str>) {
        let mut sections = vec!["hero"];
        let mut items = vec!["link_item", "site_header", "footer"];
        for p in &self.pages {
            if p.path != "/" && p.cta.is_none() && p.image.is_none() {
                sections.push("page_header");
            }
            if p.contact == Some(true) {
                sections.push("contact");
            }
            for s in &p.sections {
                let (section, item): (&str, Option<&str>) = if s.text.is_some() {
                    (
                        if s.image.is_some() {
                            "text_image"
                        } else {
                            "text"
                        },
                        None,
                    )
                } else if s.cards.is_some() {
                    ("cards", Some("card"))
                } else if s.faq.is_some() {
                    ("faq", Some("faq_item"))
                } else if s.features.is_some() {
                    ("features", Some("feature_item"))
                } else if s.stats.is_some() {
                    ("stats", Some("stat_item"))
                } else if s.steps.is_some() {
                    ("steps", Some("step_item"))
                } else if s.timeline.is_some() {
                    ("timeline", Some("timeline_item"))
                } else if s.quote.is_some() {
                    ("quote", None)
                } else if s.marquee.is_some() {
                    ("marquee", None)
                } else if s.gallery.is_some() {
                    ("gallery", Some("gallery_item"))
                } else if s.banner.is_some() {
                    ("cta_banner", None)
                } else {
                    continue;
                };
                sections.push(section);
                items.extend(item);
            }
        }
        sections.sort_unstable();
        sections.dedup();
        items.sort_unstable();
        items.dedup();
        (sections, items)
    }

    fn known(&self, path: &str) -> AppResult<()> {
        if self.pages.iter().any(|other| other.path == path) {
            Ok(())
        } else {
            Err(AppError::bad(format!(
                "link {path} must target a proposed page"
            )))
        }
    }

    fn header(&self, p: &Page) -> AppResult<Value> {
        let eyebrow = p.eyebrow.as_deref().unwrap_or(&self.name);
        // Home and pages with a call to action open with a hero; the others with a
        // lighter page header, which gives the site a rhythm.
        if p.path != "/" && p.cta.is_none() && p.image.is_none() {
            return Ok(block(
                "page_header",
                json!({"eyebrow":eyebrow,"title":p.title,"intro":p.intro,"tone":"tinted"}),
            ));
        }
        let mut hero = json!({"eyebrow":eyebrow,"title":p.title,"description":rich(&p.intro),"variant":if p.path=="/"{"dark"}else{"light"}});
        if let Some(cta) = &p.cta {
            self.known(&cta.path)?;
            hero["cta"] = link(&cta.label, &cta.path);
        }
        if let Some(image) = &p.image {
            hero["image"] = image.value();
        }
        Ok(block("hero", hero))
    }

    fn section(&self, s: &Section) -> AppResult<Value> {
        let given = [
            s.text.is_some(),
            s.cards.is_some(),
            s.faq.is_some(),
            s.features.is_some(),
            s.stats.is_some(),
            s.steps.is_some(),
            s.timeline.is_some(),
            s.quote.is_some(),
            s.marquee.is_some(),
            s.banner.is_some(),
            s.gallery.is_some(),
        ];
        if s.image.is_some() && s.text.is_none() {
            return Err(AppError::bad(
                "a section image goes with text (use gallery for pictures alone)",
            ));
        }
        if given.iter().filter(|g| **g).count() != 1 {
            return Err(AppError::bad(format!(
                "each section needs exactly one of {KINDS}"
            )));
        }
        let heading = || {
            s.heading
                .as_deref()
                .filter(|h| !h.trim().is_empty())
                .ok_or_else(|| AppError::bad("this section kind needs a heading"))
        };
        let nonempty = |n: usize| {
            if n == 0 {
                Err(AppError::bad("a section list cannot be empty"))
            } else {
                Ok(())
            }
        };
        Ok(if let Some(t) = &s.text {
            if t.trim().is_empty() {
                return Err(AppError::bad("text cannot be empty"));
            }
            match &s.image {
                Some(image) => block(
                    "text_image",
                    json!({"heading":heading()?,"body":rich(t),"image":image.value(),"image_side":"right"}),
                ),
                None => block("text", json!({"heading":heading()?,"body":rich(t)})),
            }
        } else if let Some(list) = &s.cards {
            nonempty(list.len())?;
            let columns = match s.columns {
                Some(2) => "2",
                Some(3) | None => "3",
                _ => return Err(AppError::bad("columns must be 2 or 3")),
            };
            block(
                "cards",
                json!({"heading":heading()?,"columns":columns,"items":items(list,"card",|c|{
                    let mut f = json!({"title":c.title,"body":c.body});
                    if let Some(image) = &c.image { f["image"] = image.value(); }
                    f
                })}),
            )
        } else if let Some(list) = &s.faq {
            nonempty(list.len())?;
            block(
                "faq",
                json!({"heading":heading()?,"items":items(list,"faq_item",|c|json!({"question":c.title,"answer":rich(&c.body)}))}),
            )
        } else if let Some(list) = &s.features {
            nonempty(list.len())?;
            block(
                "features",
                json!({"heading":heading()?,"items":items(list,"feature_item",|c|{
                    let mut f = json!({"title":c.title,"body":c.body});
                    if let Some(icon) = &c.icon { f["icon"] = json!(icon); }
                    f
                })}),
            )
        } else if let Some(list) = &s.stats {
            nonempty(list.len())?;
            block(
                "stats",
                json!({"heading":heading()?,"items":items(list,"stat_item",|c|json!({"value":c.value,"label":c.label}))}),
            )
        } else if let Some(list) = &s.steps {
            nonempty(list.len())?;
            block(
                "steps",
                json!({"heading":heading()?,"items":items(list,"step_item",|c|json!({"title":c.title,"body":c.body}))}),
            )
        } else if let Some(list) = &s.timeline {
            nonempty(list.len())?;
            block(
                "timeline",
                json!({"heading":heading()?,"items":items(list,"timeline_item",|c|json!({"date":c.date,"title":c.title,"body":c.body}))}),
            )
        } else if let Some(q) = &s.quote {
            let mut f = json!({"quote":q.text});
            if let Some(a) = &q.author {
                f["author"] = json!(a);
            }
            if let Some(r) = &q.role {
                f["role"] = json!(r);
            }
            block("quote", f)
        } else if let Some(list) = &s.marquee {
            let words: Vec<&str> = list
                .iter()
                .map(|w| w.trim())
                .filter(|w| !w.is_empty())
                .collect();
            nonempty(words.len())?;
            block("marquee", json!({"items":words.join("\n")}))
        } else if let Some(list) = &s.gallery {
            nonempty(list.len())?;
            let columns = match list.len() {
                1 | 2 | 4 => list.len().max(2).to_string(),
                _ => "3".to_string(),
            };
            block(
                "gallery",
                json!({"heading":heading()?,"columns":columns,"items":items(list,"gallery_item",|g|{
                    let mut f = json!({"image":g.image.value()});
                    if let Some(c) = g.caption.as_deref().filter(|c| !c.trim().is_empty()) { f["caption"] = json!(c); }
                    f
                })}),
            )
        } else if let Some(b) = &s.banner {
            self.known(&b.primary.path)?;
            let mut f =
                json!({"title":heading()?,"primary":link(&b.primary.label,&b.primary.path)});
            if let Some(t) = &b.text {
                f["text"] = json!(t);
            }
            if let Some(second) = &b.secondary {
                self.known(&second.path)?;
                f["secondary"] = link(&second.label, &second.path);
            }
            if let Some(tone) = &b.tone {
                f["tone"] = json!(tone);
            }
            block("cta_banner", f)
        } else {
            unreachable!("exactly one kind is set")
        })
    }

    fn body(&self, p: &Page) -> AppResult<Vec<Value>> {
        let mut body = vec![self.header(p)?];
        for s in &p.sections {
            body.push(self.section(s)?);
        }
        if p.contact == Some(true) {
            let mut fields = json!({"heading":p.label});
            for (k, v) in [
                ("email", &self.email),
                ("phone", &self.phone),
                ("address", &self.address),
            ] {
                if let Some(value) = v {
                    fields[k] = json!(value);
                }
            }
            if self.email.is_some() || self.phone.is_some() || self.address.is_some() {
                body.push(block("contact", fields));
            }
        }
        Ok(body)
    }
}

/// Adds to `reg`, in memory, what installing the starter kit would add: missing
/// components at version 1 and, for content types whose sections field accepts kit
/// sections, one new version accepting the missing ones (as `kits::install` does).
/// Returns whether installing would change anything.
fn simulate_kit(reg: &mut Registry) -> bool {
    let kit = &crate::kits::all()[0];
    let mut changed = false;
    for c in &kit.components {
        if !reg.latest.contains_key(&c.schema.key) {
            let mut schema = c.schema.clone();
            schema.version = 1;
            reg.latest.insert(schema.key.clone(), 1);
            reg.all.insert((schema.key.clone(), 1), schema);
            changed = true;
        }
    }
    let types: Vec<(String, i32)> = reg.latest.iter().map(|(k, v)| (k.clone(), *v)).collect();
    for (key, version) in types {
        let Some(schema) = reg.all.get(&(key.clone(), version)) else {
            continue;
        };
        if !schema.kind.is_content_type() {
            continue;
        }
        let mut next = schema.clone();
        let mut extended = false;
        for f in &mut next.fields {
            if let FieldKind::Blocks { allow, .. } = &mut f.kind
                && !allow.is_empty()
                && allow.iter().any(|a| kit.sections.contains(a))
            {
                for k in &kit.sections {
                    if !allow.contains(k) {
                        allow.push(k.clone());
                        extended = true;
                    }
                }
            }
        }
        if extended {
            next.version = version + 1;
            reg.latest.insert(key.clone(), version + 1);
            reg.all.insert((key, version + 1), next);
            changed = true;
        }
    }
    changed
}

/// Asset ids referenced anywhere in `value` (`{"assetId": …}`).
fn asset_ids(value: &Value, out: &mut std::collections::BTreeSet<Uuid>) {
    match value {
        Value::Object(o) => {
            if let Some(id) = o
                .get("assetId")
                .and_then(Value::as_str)
                .and_then(|s| s.parse().ok())
            {
                out.insert(id);
            }
            o.values().for_each(|v| asset_ids(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| asset_ids(v, out)),
        _ => {}
    }
}

/// Signed URLs (one hour) of the images a preview shows, keyed by asset id. Only
/// images of this space are accepted: the model picks them with list_assets.
pub(crate) async fn preview_assets(
    app: &App,
    access: &SpaceAccess,
    values: &[&Value],
    locale: &str,
) -> AppResult<Option<Value>> {
    let mut ids = std::collections::BTreeSet::new();
    values.iter().for_each(|v| asset_ids(v, &mut ids));
    if ids.is_empty() {
        return Ok(None);
    }
    let mut map = Map::new();
    for id in ids {
        let a = crate::assets::get(app, access, id)
            .await
            .map_err(|_| AppError::bad(format!("asset {id} is not in the media library")))?;
        if !a.mime.as_deref().is_some_and(|m| m.starts_with("image/")) {
            return Err(AppError::bad(format!("asset {id} is not an image")));
        }
        map.insert(
            id.to_string(),
            json!({
                "url": crate::delivery::signed_asset_url(app, &access.space.slug, id, &a.filename),
                "alt": a.alt.get(locale).cloned().unwrap_or_default(),
                "width": a.width, "height": a.height,
            }),
        );
    }
    Ok(Some(Value::Object(map)))
}

/// A small revision of the staged proposal: only what changes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    name: Option<String>,
    tagline: Option<String>,
    /// Theme keys to change; the others are kept.
    theme: Option<Map<String, Value>>,
    /// Whole pages to replace (same path) or add.
    #[serde(default)]
    pages: Vec<Value>,
    /// Paths of pages to remove.
    #[serde(default)]
    remove: Vec<String>,
}

/// Applies a revision to the previous proposal and stages the result, validated
/// exactly like propose_site. The model sends a few keys instead of the whole site.
pub async fn revise(app: &App, session: Uuid, rev: Revision) -> AppResult<Value> {
    let mut site = {
        let map = app.agent.lock();
        map.get(&session)
            .and_then(|s| s.previous_site.clone())
            .ok_or_else(|| AppError::bad("no site proposal to revise: use propose_site"))?
    };
    if let Some(name) = rev.name {
        site["name"] = json!(name);
    }
    if let Some(tagline) = rev.tagline {
        site["tagline"] = json!(tagline);
    }
    if let Some(theme) = rev.theme {
        let current = site
            .get_mut("theme")
            .filter(|t| t.is_object())
            .map(Value::take)
            .unwrap_or_else(|| json!({}));
        let mut merged = current.as_object().cloned().unwrap_or_default();
        merged.extend(theme);
        site["theme"] = Value::Object(merged);
    }
    let pages = site["pages"]
        .as_array_mut()
        .ok_or_else(|| AppError::bad("the previous proposal has no pages"))?;
    pages.retain(|p| !rev.remove.iter().any(|r| p["path"] == r.as_str()));
    for page in rev.pages {
        let path = page["path"].clone();
        match pages.iter_mut().find(|p| p["path"] == path) {
            Some(old) => *old = page,
            None => pages.push(page),
        }
    }
    stage(app, session, site).await
}

pub fn get(app: &App, session: Uuid) -> AppResult<Value> {
    let map = app.agent.lock();
    let s = map
        .get(&session)
        .ok_or_else(|| AppError::not_found("assistant session"))?;
    Ok(s.previous_site.clone().unwrap_or(Value::Null))
}

pub async fn stage(app: &App, session: Uuid, input: Value) -> AppResult<Value> {
    let (_, access) = session_access(app, session).await?;
    access.require(Scope::ContentWrite)?;
    access.require(Scope::ContentRead)?;
    if input.to_string().len() > 64000 {
        return Err(AppError::bad("site exceeds 64 KB"));
    }
    let mut site: Site =
        serde_json::from_value(input.clone()).map_err(|e| AppError::bad(e.to_string()))?;
    if !(2..=8).contains(&site.pages.len())
        || site.pages[0].path != "/"
        || site.name.trim().is_empty()
    {
        return Err(AppError::bad(
            "provide a site name and 2–8 pages starting with /",
        ));
    }
    let mut reg = registry(&app.db, access.id()).await?;
    let mut actions = vec![];
    let mut notes = vec![];
    let theme_version = reg.latest("site_theme").map_or(1, |s| s.version);
    if site.theme.is_some() && !theme_applies(&access.space, theme_version) {
        site.theme = None;
        notes.push("theme skipped: the connected site keeps its own design (it does not declare site_theme)");
    }
    // The kit is (re)installed when the site needs a block or the theme it lacks.
    // The kit is (re)installed when the site needs a block, a nested item or the theme
    // that the space lacks, or a section its pages do not accept yet.
    let (sections, items) = site.blocks();
    let page_allows = |reg: &Registry, key: &str| {
        reg.latest("page")
            .and_then(|s| s.field("body"))
            .is_some_and(|f| matches!(&f.kind, FieldKind::Blocks { allow, .. } if allow.is_empty() || allow.iter().any(|a| a == key)))
            && reg.latest.contains_key(key)
    };
    let needs_kit = reg.latest.is_empty()
        || sections.iter().any(|k| !page_allows(&reg, k))
        || items.iter().any(|k| !reg.latest.contains_key(*k))
        || (site.theme.is_some() && reg.latest("site_theme").is_none());
    if needs_kit {
        if access.can(Scope::SchemasWrite) {
            if simulate_kit(&mut reg) {
                actions.push(Staged::InstallKit);
            }
        } else if reg.latest.is_empty() {
            access.require(Scope::SchemasWrite)?;
        } else if site.theme.is_some() && reg.latest("site_theme").is_none() {
            site.theme = None;
            notes.push(
                "theme skipped: installing the theme component needs the schemas:write right",
            );
        }
    }
    let locale = access.space.default_locale.clone();
    let mut pages = vec![];
    let mut docs = vec![];
    let mut paths = std::collections::HashSet::new();
    let mut menu = vec![];
    for p in &site.pages {
        if normalize_path(&p.path).as_ref() != Some(&p.path)
            || p.path.starts_with("/globals/")
            || !paths.insert(&p.path)
            || [&p.label, &p.title, &p.intro, &p.seo_title, &p.description]
                .iter()
                .any(|v| v.trim().is_empty())
        {
            return Err(AppError::bad(
                "use unique canonical page paths outside /globals/ and nonempty copy",
            ));
        }
        menu.push(block("link_item", json!({"link":link(&p.label,&p.path)})));
        let seo = Seo {
            title: Some(p.seo_title.clone()),
            description: Some(p.description.clone()),
            ..Default::default()
        };
        docs.push((
            "page",
            p.label.as_str(),
            p.path.as_str(),
            json!({"title":p.title,"body":site.body(p)?}),
            Some(seo),
        ));
    }
    docs.push((
        "site_header",
        "Navigation",
        "/globals/header",
        json!({"site_name":site.name,"items":menu}),
        None,
    ));
    let mut footer = json!({"tagline":site.tagline});
    if reg
        .latest("footer")
        .is_some_and(|s| s.field("links").is_some())
    {
        footer["links"] = json!(menu);
    }
    if let Some(email) = &site.email {
        footer["contact_email"] = json!(email);
    }
    docs.push(("footer", "Pied de page", "/globals/footer", footer, None));
    if let Some(theme) = &site.theme {
        docs.push((
            "site_theme",
            "Thème du site",
            THEME_PATH,
            Value::Object(theme.clone()),
            None,
        ));
    }
    let mut theme_fields = None;
    for (kind, name, path, fields, seo) in docs {
        let schema = reg
            .latest(kind)
            .ok_or_else(|| AppError::bad("install the starter kit first"))?;
        let (mut doc, blocks) = build_document(
            &reg,
            schema,
            name,
            fields.as_object().unwrap().clone(),
            None,
        )?;
        doc.seo = seo;
        let missing = check_document(app, session, &access, &reg, &doc).await?;
        if !missing.is_empty() {
            return Err(AppError::bad(missing.join("; ")));
        }
        if kind == "page" {
            pages.push(PageSample {
                key: path.into(),
                name: name.into(),
                fields: json!(doc.fields),
            });
        }
        if kind == "site_theme" {
            theme_fields = Some(json!(doc.fields));
        }
        let action = if let Some((id, version)) =
            repo::active_path(&app.db, access.id(), &locale, path).await?
        {
            access.require(Scope::ContentDestructive)?;
            let old = contents::get(app, &access, id, Some(&locale)).await?;
            if old.document.component != kind {
                return Err(AppError::conflict(format!(
                    "incompatible content at {path}"
                )));
            }
            Staged::Replace {
                id,
                version,
                path: path.into(),
                locale: locale.clone(),
                document: Box::new(doc),
            }
        } else {
            Staged::Page {
                content_type: kind.into(),
                name: name.into(),
                path: Some(path.into()),
                locale: locale.clone(),
                document: Box::new(doc),
                blocks,
            }
        };
        actions.push(action);
    }
    let assets = preview_assets(
        app,
        &access,
        &pages.iter().map(|p| &p.fields).collect::<Vec<_>>(),
        &locale,
    )
    .await?;
    let preview = SitePreview {
        name: site.name,
        tagline: site.tagline,
        email: site.email,
        locale,
        pages,
        theme: theme_fields,
        assets,
    };
    let mut map = app.agent.lock();
    let s = map
        .get_mut(&session)
        .ok_or_else(|| AppError::not_found("assistant session"))?;
    if s.site.is_none() && !s.plan.is_empty() {
        return Err(AppError::bad(
            "site plans cannot be mixed with other actions",
        ));
    }
    s.previous_site = Some(input);
    s.site = Some(preview.clone());
    s.plan = actions;
    drop(map);
    app.agent
        .emit(session, json!({"type":"site","site":preview}));
    let map = app.agent.lock();
    let s = map
        .get(&session)
        .ok_or_else(|| AppError::not_found("assistant session"))?;
    Ok(
        json!({"staged":true,"actions":s.plan.iter().map(|a|a.describe().title).collect::<Vec<_>>(),"notes":notes}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kit_registry() -> Registry {
        let mut reg = Registry::default();
        for c in &crate::kits::all()[0].components {
            let mut s = c.schema.clone();
            s.version = 1;
            reg.latest.insert(s.key.clone(), 1);
            reg.all.insert((s.key.clone(), 1), s);
        }
        reg
    }

    #[test]
    fn simulated_install_matches_an_older_kit() {
        let mut reg = kit_registry();
        assert!(!simulate_kit(&mut reg), "a current kit needs nothing");
        // A space installed before the marquee and the theme existed.
        let mut reg = kit_registry();
        reg.latest.remove("marquee");
        reg.latest.remove("site_theme");
        let page = reg.all.get_mut(&("page".into(), 1)).unwrap();
        if let FieldKind::Blocks { allow, .. } = &mut page.fields[1].kind {
            allow.retain(|k| k != "marquee");
        }
        assert!(simulate_kit(&mut reg));
        assert_eq!(reg.latest["page"], 2);
        assert_eq!(reg.latest["site_theme"], 1);
        let FieldKind::Blocks { allow, .. } = &reg.all[&("page".into(), 2)].fields[1].kind else {
            panic!("page body is a blocks field")
        };
        assert!(allow.iter().any(|k| k == "marquee"));
    }

    #[test]
    fn theme_schema_follows_the_kit() {
        let schema = theme_schema();
        assert_eq!(schema["properties"]["motion"]["enum"][0], "subtle");
        assert!(schema["properties"]["accent"]["pattern"].is_string());
        assert_eq!(schema["properties"].as_object().unwrap().len(), 14);
    }
}
