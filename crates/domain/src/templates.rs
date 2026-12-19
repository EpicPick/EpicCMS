//! Page templates: a template is a document whose blocks get fresh ids each time a
//! content is created from it, so two pages never share block ids.
use crate::document::Document;
use crate::ops::reassign_ids;
use crate::text::slugify;

/// Copy of a template document with new ids for every block.
pub fn instantiate(doc: &Document) -> Document {
    let mut d = doc.clone();
    for v in d.fields.values_mut() {
        reassign_ids(v);
    }
    d
}

/// Template key derived from a name: lowercase, `[a-z][a-z0-9_-]{0,63}`.
pub fn key_from(name: &str) -> String {
    let mut k: String = slugify(name).chars().take(60).collect();
    if !k.starts_with(|c: char| c.is_ascii_lowercase()) {
        k = format!("m-{k}");
    }
    k.trim_end_matches('-').to_string()
}

pub fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
        && key.len() <= 64
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::tests::sample_doc;
    use crate::ops::block_positions;

    #[test]
    fn instances_get_fresh_block_ids() {
        let doc = sample_doc();
        let a = instantiate(&doc);
        let b = instantiate(&doc);
        let ids = |d: &Document| {
            block_positions(d)
                .into_iter()
                .map(|p| p.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&a).len(), ids(&doc).len());
        assert!(ids(&a).iter().all(|i| !ids(&doc).contains(i)));
        assert!(ids(&a).iter().all(|i| !ids(&b).contains(i)));
        assert_eq!(a.component, doc.component);
    }

    #[test]
    fn keys() {
        assert_eq!(key_from("Page d'accueil"), "page-d-accueil");
        assert_eq!(key_from("2027 Promo"), "m-2027-promo");
        assert!(valid_key("page-accueil") && !valid_key("Page") && !valid_key("-x"));
    }
}
