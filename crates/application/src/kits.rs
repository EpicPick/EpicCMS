//! Component kits: ready-made sets of components, organised in folders, that a space
//! can install. Installing is idempotent: existing components are kept (and filed in
//! their folder when they have none), and the sections fields of existing content types
//! are extended with the new section blocks through a new, compatible schema version.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::schemas::{self, registry};
use crate::{App, SpaceAccess, audit};
use epiccms_domain::auth::Scope;
use epiccms_domain::library::Organization;
use epiccms_domain::schema::{ComponentSchema, FieldKind};
use epiccms_persistence::components as repo;
use epiccms_shared_contracts::*;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::OnceLock;

const STARTER: &str = include_str!("../kits/starter.json");

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitComponent {
    #[serde(flatten)]
    pub organization: Organization,
    pub schema: ComponentSchema,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kit {
    pub key: String,
    pub name: String,
    pub description: String,
    /// Section blocks a page's sections field should accept.
    pub sections: Vec<String>,
    /// In dependency order (nested items before the blocks that contain them).
    pub components: Vec<KitComponent>,
    /// Page templates built from the kit's components.
    #[serde(default)]
    pub templates: Vec<crate::templates::KitTemplate>,
}

/// Kits shipped with EpicCMS.
pub fn all() -> &'static [Kit] {
    static KITS: OnceLock<Vec<Kit>> = OnceLock::new();
    KITS.get_or_init(|| vec![serde_json::from_str(STARTER).expect("kits/starter.json is valid")])
}

fn find(key: &str) -> AppResult<&'static Kit> {
    all()
        .iter()
        .find(|k| k.key == key)
        .ok_or_else(|| AppError::not_found("kit"))
}

pub async fn list(app: &App, access: &SpaceAccess) -> AppResult<Vec<KitDto>> {
    access.require(Scope::SchemasRead)?;
    let reg = registry(&app.db, access.id()).await?;
    Ok(all()
        .iter()
        .map(|k| KitDto {
            key: k.key.clone(),
            name: k.name.clone(),
            description: k.description.clone(),
            components: k.components.len(),
            templates: k.templates.len(),
            installed: k
                .components
                .iter()
                .filter(|c| reg.latest.contains_key(&c.schema.key))
                .count(),
            categories: k
                .components
                .iter()
                .filter_map(|c| c.organization.category.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        })
        .collect())
}

pub async fn install(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    key: &str,
) -> AppResult<KitInstallResult> {
    access.require(Scope::SchemasWrite)?;
    let kit = find(key)?;
    let existing = repo::list_definitions(&app.db, access.id()).await?;
    let mut result = KitInstallResult {
        created: vec![],
        skipped: vec![],
        extended: vec![],
        templates: vec![],
    };
    for c in &kit.components {
        match existing.iter().find(|d| d.key == c.schema.key) {
            Some(d) => {
                result.skipped.push(c.schema.key.clone());
                if d.category.is_none() {
                    schemas::organize(app, actor, access, &d.key, c.organization.clone()).await?;
                }
            }
            None => {
                schemas::create(
                    app,
                    actor,
                    access,
                    CreateComponentRequest {
                        schema: c.schema.clone(),
                        organization: c.organization.clone(),
                    },
                )
                .await
                .map_err(|e| match e {
                    AppError::Validation(issues) => AppError::Validation(
                        issues
                            .into_iter()
                            .map(|mut i| {
                                i.path = format!("/components/{}{}", c.schema.key, i.path);
                                i
                            })
                            .collect(),
                    ),
                    other => other,
                })?;
                result.created.push(c.schema.key.clone());
            }
        }
    }
    // Let existing content types use the new sections.
    let reg = registry(&app.db, access.id()).await?;
    let available: Vec<&String> = kit
        .sections
        .iter()
        .filter(|k| reg.latest.contains_key(*k))
        .collect();
    for d in &existing {
        let Some(schema) = reg.all.get(&(d.key.clone(), d.latest_version)) else {
            continue;
        };
        if !schema.kind.is_content_type() {
            continue;
        }
        let mut next = schema.clone();
        let mut changed = false;
        for f in &mut next.fields {
            if let FieldKind::Blocks { allow, .. } = &mut f.kind
                && !allow.is_empty()
                && allow.iter().any(|a| kit.sections.contains(a))
            {
                for k in &available {
                    if !allow.contains(k) {
                        allow.push((*k).clone());
                        changed = true;
                    }
                }
            }
        }
        if changed {
            schemas::new_version(
                app,
                actor,
                access,
                &d.key,
                NewVersionRequest {
                    schema: next,
                    dry_run: false,
                },
            )
            .await?;
            result.extended.push(d.key.clone());
        }
    }
    // Page templates whose content type exists and whose key is free.
    let existing_templates: Vec<String> =
        epiccms_persistence::templates::list(&app.db, access.id())
            .await?
            .into_iter()
            .map(|t| t.key)
            .collect();
    let reg = registry(&app.db, access.id()).await?;
    for t in &kit.templates {
        if existing_templates.contains(&t.key) || !reg.latest.contains_key(&t.content_type) {
            continue;
        }
        crate::templates::insert_described(app, actor, access, t).await?;
        result.templates.push(t.key.clone());
    }
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "kit.installed",
        None,
        json!({"kit": kit.key, "created": result.created.len(), "skipped": result.skipped.len(), "extended": result.extended}),
    )
    .await?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use epiccms_domain::schema::ComponentKind;
    use std::collections::HashSet;

    #[test]
    fn starter_kit_is_consistent() {
        let kit = &all()[0];
        assert!(kit.sections.len() >= 30, "{}", kit.sections.len());
        let mut seen: HashSet<&str> = HashSet::new();
        for c in &kit.components {
            let mut s = c.schema.clone();
            s.version = 1;
            assert!(s.validate().is_empty(), "{}: {:?}", s.key, s.validate());
            c.organization
                .normalized()
                .unwrap_or_else(|e| panic!("{}: {e:?}", s.key));
            assert!(c.organization.category.is_some(), "{} has no folder", s.key);
            // dependencies come first
            for dep in s.referenced_components() {
                if dep != s.key && !matches!(s.kind, ComponentKind::Root | ComponentKind::Global) {
                    assert!(seen.contains(dep.as_str()), "{} needs {dep} earlier", s.key);
                }
            }
            assert!(
                seen.insert(Box::leak(s.key.clone().into_boxed_str())),
                "duplicate {}",
                s.key
            );
        }
        for k in &kit.sections {
            assert!(seen.contains(k.as_str()), "unknown section {k}");
        }
    }

    #[test]
    fn starter_templates_build_and_validate() {
        let kit = &all()[0];
        let mut reg = crate::schemas::Registry::default();
        for c in &kit.components {
            let mut s = c.schema.clone();
            s.version = 1;
            reg.latest.insert(s.key.clone(), 1);
            reg.all.insert((s.key.clone(), 1), s);
        }
        assert!(kit.templates.len() >= 6);
        for t in &kit.templates {
            let schema = reg.all.get(&(t.content_type.clone(), 1)).unwrap().clone();
            let (doc, sections) =
                crate::agent::build_document(&reg, &schema, &t.name, t.fields.clone(), None)
                    .unwrap_or_else(|e| panic!("{}: {e:?}", t.key));
            assert!(
                !sections.is_empty() || t.content_type == "article",
                "{} has no sections",
                t.key
            );
            let (issues, _) = epiccms_domain::document::validate_document(&doc, &reg);
            let blocking: Vec<_> = issues
                .iter()
                .filter(|i| i.code != "required" && i.code != "too_few_items")
                .collect();
            assert!(blocking.is_empty(), "{}: {blocking:?}", t.key);
            assert!(epiccms_domain::templates::valid_key(&t.key), "{}", t.key);
        }
    }
}
