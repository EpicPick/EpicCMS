//! Organisation of the component library: category (the folder shown in the admin),
//! icon and search tags. This is metadata of a component definition, not of a schema
//! version: moving a component to another folder never creates a new version.
use crate::ValidationIssue;
use serde::{Deserialize, Serialize};

pub const MAX_CATEGORY_CHARS: usize = 60;
pub const MAX_TAGS: usize = 12;
pub const MAX_TAG_CHARS: usize = 30;

/// Icons the admin knows how to draw.
pub const ICONS: &[&str] = &[
    "layout",
    "hero",
    "text",
    "image",
    "grid",
    "quote",
    "chart",
    "steps",
    "clock",
    "columns",
    "info",
    "star",
    "users",
    "message",
    "logo",
    "gallery",
    "megaphone",
    "price",
    "compare",
    "mail",
    "send",
    "video",
    "map",
    "link",
    "faq",
    "tabs",
    "list",
    "divider",
    "table",
    "nav",
    "toc",
    "page",
    "article",
    "footer",
    "header",
];

/// Normalised organisation of a component.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Organization {
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Organization {
    /// Trims, collapses whitespace, lowercases and deduplicates tags, and checks limits.
    pub fn normalized(&self) -> Result<Organization, Vec<ValidationIssue>> {
        let mut issues = vec![];
        let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let category = self
            .category
            .as_deref()
            .map(squash)
            .filter(|c| !c.is_empty());
        if let Some(c) = &category
            && c.chars().count() > MAX_CATEGORY_CHARS
        {
            issues.push(ValidationIssue::new(
                "/category",
                "too_long",
                format!("a category holds at most {MAX_CATEGORY_CHARS} characters"),
            ));
        }
        let icon = self
            .icon
            .as_deref()
            .map(str::trim)
            .filter(|i| !i.is_empty())
            .map(str::to_string);
        if let Some(i) = &icon
            && !ICONS.contains(&i.as_str())
        {
            issues.push(ValidationIssue::new(
                "/icon",
                "unknown_icon",
                format!("unknown icon `{i}`"),
            ));
        }
        let mut tags: Vec<String> = vec![];
        for (n, t) in self.tags.iter().enumerate() {
            let t = squash(t).to_lowercase();
            if t.is_empty() || tags.contains(&t) {
                continue;
            }
            if t.chars().count() > MAX_TAG_CHARS {
                issues.push(ValidationIssue::new(
                    format!("/tags/{n}"),
                    "too_long",
                    format!("a tag holds at most {MAX_TAG_CHARS} characters"),
                ));
            }
            tags.push(t);
        }
        if tags.len() > MAX_TAGS {
            issues.push(ValidationIssue::new(
                "/tags",
                "too_many",
                format!("at most {MAX_TAGS} tags"),
            ));
        }
        if issues.is_empty() {
            Ok(Organization {
                category,
                icon,
                tags,
            })
        } else {
            Err(issues)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_validates() {
        let o = Organization {
            category: Some("  En-têtes   de page ".into()),
            icon: Some("hero".into()),
            tags: vec![
                "Bannière".into(),
                "bannière".into(),
                " ".into(),
                "Accueil".into(),
            ],
        };
        let n = o.normalized().unwrap();
        assert_eq!(n.category.as_deref(), Some("En-têtes de page"));
        assert_eq!(n.tags, ["bannière", "accueil"]);
        let empty = Organization {
            category: Some("   ".into()),
            ..Default::default()
        };
        assert_eq!(empty.normalized().unwrap().category, None);
        let bad = Organization {
            category: Some("x".repeat(61)),
            icon: Some("rocket".into()),
            tags: (0..13).map(|i| format!("t{i}")).collect(),
        };
        let codes: Vec<_> = bad
            .normalized()
            .unwrap_err()
            .into_iter()
            .map(|i| i.code)
            .collect();
        assert_eq!(codes, ["too_long", "unknown_icon", "too_many"]);
    }
}
