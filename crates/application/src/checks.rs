//! Quality report of a draft before publication: what would block it, then what a visitor
//! would notice (dead links, images without description, missing products, SEO).
//! Nothing is fetched outside, except the products of the connected shop.
use crate::contents::{resolve_locale, validate_publication};
use crate::error::{AppError, AppResult};
use crate::{App, SpaceAccess, commerce};
use epiccms_domain::Document;
use epiccms_domain::auth::Scope;
use epiccms_domain::document::scan_references;
use epiccms_domain::text::normalize_path;
use epiccms_persistence::{assets, contents as content_repo, delivery as delivery_repo, spaces};
use epiccms_shared_contracts::*;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

/// What a walk through the document finds, with the block it belongs to.
#[derive(Default)]
struct Found {
    links: Vec<(Place, Target)>,
    images: Vec<(Place, Uuid, bool)>,
    products: Vec<(Place, String, String, String)>,
    filler: Vec<Place>,
}

#[derive(Clone, Default)]
struct Place {
    block: Option<Uuid>,
    field: Option<String>,
}

enum Target {
    Path(String),
    Content(Uuid),
    Local(String),
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn walk(v: &Value, place: &Place, out: &mut Found) {
    match v {
        Value::String(s) => {
            if s.to_lowercase().contains("lorem ipsum") {
                out.filler.push(place.clone());
            }
        }
        Value::Array(a) => a.iter().for_each(|x| walk(x, place, out)),
        Value::Object(o) => {
            if let (Some(id), Some(fields)) = (
                text(v, "id").and_then(|s| Uuid::parse_str(s).ok()),
                o.get("fields").and_then(Value::as_object),
            ) && o.contains_key("component")
            {
                for (key, value) in fields {
                    let place = Place {
                        block: Some(id),
                        field: Some(key.clone()),
                    };
                    walk(value, &place, out);
                }
                return;
            }
            let uuid = |key: &str| text(v, key).and_then(|s| Uuid::parse_str(s).ok());
            if let Some(url) = text(v, "url").or_else(|| text(v, "href")) {
                let lower = url.to_lowercase();
                if lower.starts_with("http://localhost") || lower.starts_with("http://127.0.0.1") {
                    out.links.push((place.clone(), Target::Local(url.into())));
                } else if url.starts_with('/') {
                    out.links.push((place.clone(), Target::Path(url.into())));
                }
            }
            if let Some(id) = uuid("contentId") {
                out.links.push((place.clone(), Target::Content(id)));
            }
            if let Some(id) = uuid("assetId") {
                let described = text(v, "alt").is_some_and(|a| !a.trim().is_empty());
                out.images.push((place.clone(), id, described));
            }
            if let (Some(provider), Some(id)) = (text(v, "provider"), text(v, "id"))
                && place.field.as_deref() == Some("product")
            {
                let label = text(v, "label").unwrap_or(id);
                out.products
                    .push((place.clone(), provider.into(), id.into(), label.into()));
            }
            o.values().for_each(|x| walk(x, place, out));
        }
        _ => {}
    }
}

fn check(severity: &str, code: &str, message: impl Into<String>, place: &Place) -> CheckDto {
    CheckDto {
        severity: severity.into(),
        code: code.into(),
        message: message.into(),
        block_id: place.block,
        field: place.field.clone(),
    }
}

/// Innermost block of a validation path such as `/fields/body/0/fields/title`.
fn place_of(doc: &Value, path: &str) -> Place {
    let mut place = Place::default();
    let mut v = doc;
    let mut parts = path.split('/').skip(1).peekable();
    while let Some(part) = parts.next() {
        let next = match v {
            Value::Array(a) => part.parse::<usize>().ok().and_then(|i| a.get(i)),
            Value::Object(o) => o.get(part),
            _ => None,
        };
        if v.get("component").is_some() && part == "fields" {
            place = Place {
                block: text(v, "id").and_then(|s| Uuid::parse_str(s).ok()),
                field: parts.peek().map(|f| f.to_string()),
            };
        }
        match next {
            Some(n) => v = n,
            None => break,
        }
    }
    place
}

pub async fn report(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
    locale: Option<&str>,
) -> AppResult<Vec<CheckDto>> {
    access.require(Scope::ContentRead)?;
    let space = access.id();
    let locale = resolve_locale(access, locale)?;
    let loc = content_repo::find_locale(&app.db, space, id, &locale)
        .await?
        .ok_or_else(|| AppError::not_found("content"))?;
    let rev = content_repo::find_revision(&app.db, space, loc.draft_revision_id)
        .await?
        .ok_or_else(|| AppError::not_found("revision"))?;
    let doc = Document::from_value(rev.content.clone()).map_err(AppError::Internal)?;
    let mut out = vec![];

    // 1. what the publication itself would refuse
    let mut db = app.db.acquire().await?;
    if let Err(e) = validate_publication(app, &mut db, space, &locale, rev.content.clone()).await {
        let AppError::Validation(issues) = e else {
            return Err(e);
        };
        for i in issues {
            let label = i.message.split('`').nth(1).unwrap_or("ce champ");
            let message = match i.code.as_str() {
                "required" => format!("« {label} » est vide."),
                "too_few_items" => "Il manque au moins un élément.".into(),
                _ => i.message.clone(),
            };
            out.push(check(
                "error",
                &i.code,
                message,
                &place_of(&rev.content, &i.path),
            ));
        }
    }
    drop(db);

    // 2. what a visitor would notice
    let mut found = Found::default();
    for (key, value) in &doc.fields {
        let place = Place {
            block: None,
            field: Some(key.clone()),
        };
        walk(value, &place, &mut found);
    }
    links(app, access, &found, &locale, &mut out).await?;
    images(app, space, &doc, &found, &locale, &mut out).await?;
    products(app, access, &found, &mut out).await;
    for p in &found.filler {
        out.push(check(
            "warning",
            "filler_text",
            "Il reste du faux texte (« lorem ipsum »).",
            p,
        ));
    }
    if doc.component == "page" || doc.component == "article" {
        seo(&doc, &mut out);
    }
    Ok(out)
}

async fn links(
    app: &App,
    access: &SpaceAccess,
    found: &Found,
    locale: &str,
    out: &mut Vec<CheckDto>,
) -> AppResult<()> {
    let space = access.id();
    let ids: Vec<Uuid> = found
        .links
        .iter()
        .filter_map(|(_, t)| match t {
            Target::Content(id) => Some(*id),
            _ => None,
        })
        .collect();
    let locales = [locale.to_string(), access.space.default_locale.clone()];
    let online: HashSet<Uuid> = delivery_repo::published_many(&app.db, space, &ids, &locales)
        .await?
        .into_iter()
        .map(|r| r.item_id)
        .collect();
    // a shop has pages of its own, unknown here
    let own_paths_only = epiccms_persistence::spaces::commerce(&app.db, space)
        .await?
        .is_none();
    let mut known: HashSet<String> = HashSet::new();
    if own_paths_only {
        known.extend(
            delivery_repo::sitemap(&app.db, space)
                .await?
                .into_iter()
                .map(|r| r.path),
        );
        known.extend(
            spaces::list_redirects(&app.db, space)
                .await?
                .into_iter()
                .map(|r| r.from_path),
        );
    }
    for (place, target) in &found.links {
        match target {
            Target::Content(id) if !online.contains(id) => out.push(check(
                "warning",
                "unpublished_link",
                "Un lien mène à une page qui n’est pas en ligne.",
                place,
            )),
            Target::Local(url) => out.push(check(
                "warning",
                "local_link",
                format!("Le lien {url} ne fonctionne que sur votre ordinateur."),
                place,
            )),
            Target::Path(url) if own_paths_only => {
                let path = url.split(['?', '#']).next().unwrap_or("/");
                let exists = normalize_path(path).is_some_and(|p| known.contains(&p));
                if !exists {
                    out.push(check(
                        "warning",
                        "unknown_link",
                        format!("Aucune page en ligne à l’adresse {path}."),
                        place,
                    ));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

async fn images(
    app: &App,
    space: Uuid,
    doc: &Document,
    found: &Found,
    locale: &str,
    out: &mut Vec<CheckDto>,
) -> AppResult<()> {
    let (ids, _) = scan_references(doc);
    let described: HashSet<Uuid> = assets::find_many(&app.db, space, &ids)
        .await?
        .into_iter()
        .filter(|a| {
            serde_json::from_value::<BTreeMap<String, String>>(a.alt.clone())
                .unwrap_or_default()
                .get(locale)
                .is_some_and(|t| !t.trim().is_empty())
        })
        .map(|a| a.id)
        .collect();
    for (place, id, own) in &found.images {
        if !own && !described.contains(id) {
            out.push(check(
                "warning",
                "missing_alt",
                "Une image n’a pas de description pour les personnes qui ne la voient pas.",
                place,
            ));
        }
    }
    Ok(())
}

async fn products(app: &App, access: &SpaceAccess, found: &Found, out: &mut Vec<CheckDto>) {
    let ids: Vec<&str> = found
        .products
        .iter()
        .filter(|(_, provider, ..)| provider == "shopware")
        .map(|(_, _, id, _)| id.as_str())
        .collect();
    // a shop that does not answer is not a fault of the page
    let Ok(Some(available)) = commerce::available_products(app, access, &ids).await else {
        return;
    };
    for (place, provider, id, label) in &found.products {
        if provider == "shopware" && !available.contains(id) {
            out.push(check(
                "warning",
                "missing_product",
                format!("Le produit « {label} » n’est plus en vente dans la boutique."),
                place,
            ));
        }
    }
}

fn seo(doc: &Document, out: &mut Vec<CheckDto>) {
    let page = Place::default();
    let get = |f: fn(&epiccms_domain::Seo) -> &Option<String>| {
        doc.seo
            .as_ref()
            .and_then(|s| f(s).as_deref())
            .map(str::trim)
            .unwrap_or("")
            .chars()
            .count()
    };
    let (title, description) = (get(|s| &s.title), get(|s| &s.description));
    let mut warn = |code: &str, message: &str| out.push(check("warning", code, message, &page));
    match title {
        0 => warn("seo_title", "Le titre SEO est vide."),
        61.. => warn(
            "seo_title",
            "Le titre SEO dépasse 60 caractères : il sera coupé dans les résultats.",
        ),
        _ => {}
    }
    match description {
        0 => warn("seo_description", "La description SEO est vide."),
        161.. => warn(
            "seo_description",
            "La description SEO dépasse 160 caractères : elle sera coupée.",
        ),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn findings_belong_to_the_innermost_block() {
        let (outer, inner) = (Uuid::now_v7(), Uuid::now_v7());
        let body = json!([{"id":outer,"component":"cards","schemaVersion":1,"fields":{"items":[
            {"id":inner,"component":"card","schemaVersion":1,"fields":{
                "title":"Lorem Ipsum dolor",
                "link":{"kind":"url","url":"/absent"},
                "image":{"assetId":Uuid::now_v7(),"alt":" "}}}]}}]);
        let mut found = Found::default();
        walk(&body, &Place::default(), &mut found);
        assert_eq!(found.links[0].0.block, Some(inner));
        assert_eq!(found.links[0].0.field.as_deref(), Some("link"));
        assert!(!found.images[0].2);
        assert_eq!(found.filler.len(), 1);
        let doc = json!({"component":"page","fields":{"body":body}});
        let place = place_of(&doc, "/fields/body/0/fields/items/0/fields/title");
        assert_eq!(place.block, Some(inner));
        assert_eq!(place.field.as_deref(), Some("title"));
    }
}
