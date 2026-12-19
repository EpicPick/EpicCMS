//! Compile a compact editorial proposal to ordinary, validated kit documents.
use super::*;
use epiccms_domain::document::Seo;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Site {
    name: String,
    tagline: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    pages: Vec<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    path: String,
    label: String,
    title: String,
    intro: String,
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
    heading: String,
    text: Option<String>,
    #[serde(default)]
    cards: Vec<Entry>,
    #[serde(default)]
    faq: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    title: String,
    body: String,
}

fn rich(text: &str) -> Value {
    json!({"type":"doc","content":text.lines().filter(|l|!l.trim().is_empty()).map(|l|json!({"type":"paragraph","content":[{"type":"text","text":l}]})).collect::<Vec<_>>()})
}

fn block(component: &str, fields: Value) -> Value {
    json!({"component":component,"fields":fields})
}
fn link(label: &str, path: &str) -> Value {
    json!({"kind":"url","label":label,"url":path})
}

impl Site {
    fn body(&self, p: &Page) -> AppResult<Vec<Value>> {
        let mut hero = json!({"eyebrow":self.name,"title":p.title,"description":rich(&p.intro),"variant":if p.path=="/"{"dark"}else{"light"}});
        if let Some(cta) = &p.cta {
            if !self.pages.iter().any(|other| other.path == cta.path) {
                return Err(AppError::bad("CTA must link to a proposed page"));
            }
            hero["cta"] = link(&cta.label, &cta.path);
        }
        let mut body = vec![block("hero", hero)];
        for s in &p.sections {
            let fields = match (&s.text, s.cards.is_empty(), s.faq.is_empty()) {
                (Some(t), true, true) if !t.trim().is_empty() => {
                    block("text", json!({"heading":s.heading,"body":rich(t)}))
                }
                (None, false, true) => block(
                    "cards",
                    json!({"heading":s.heading,"items":s.cards.iter().map(|c|block("card",json!({"title":c.title,"body":c.body}))).collect::<Vec<_>>()}),
                ),
                (None, true, false) => block(
                    "faq",
                    json!({"heading":s.heading,"items":s.faq.iter().map(|c|block("faq_item",json!({"question":c.title,"answer":rich(&c.body)}))).collect::<Vec<_>>()}),
                ),
                _ => {
                    return Err(AppError::bad(
                        "each section needs exactly one of text, cards or faq",
                    ));
                }
            };
            body.push(fields);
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
    let site: Site =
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
    if reg.latest.is_empty() {
        access.require(Scope::SchemasWrite)?;
        for c in &crate::kits::all()[0].components {
            let mut schema = c.schema.clone();
            schema.version = 1;
            reg.latest.insert(schema.key.clone(), 1);
            reg.all.insert((schema.key.clone(), 1), schema);
        }
        actions.push(Staged::InstallKit);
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
        let missing = check_document(app, &access, &reg, &doc).await?;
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
    let preview = SitePreview {
        name: site.name,
        tagline: site.tagline,
        email: site.email,
        locale,
        pages,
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
    s.site = Some(preview);
    s.plan = actions;
    Ok(
        json!({"staged":true,"actions":s.plan.iter().map(|a|a.describe().title).collect::<Vec<_>>()}),
    )
}
