//! A site declares exact schema versions for nested blocks, not content types.
use crate::{ValidationIssue, document::References, text::is_valid_key};
use std::collections::BTreeMap;

pub type SiteBlocks = BTreeMap<String, Vec<i32>>;

pub fn valid(blocks: &SiteBlocks) -> bool {
    blocks.len() <= 500
        && blocks.iter().all(|(key, versions)| {
            is_valid_key(key)
                && (1..=64).contains(&versions.len())
                && versions.iter().all(|v| *v > 0)
        })
}

pub fn supports(blocks: &SiteBlocks, key: &str, version: i32) -> bool {
    // resolved before reaching the site, which only receives the source block
    key == crate::saved::SYNCED
        || blocks
            .get(key)
            .is_some_and(|versions| versions.contains(&version))
}

pub fn issues(blocks: &SiteBlocks, root: &str, refs: &References) -> Vec<ValidationIssue> {
    let mut result = vec![];
    for (key, version) in &refs.schema_versions {
        if key == root || supports(blocks, key, *version) {
            continue;
        }
        let (code, reason) = if blocks.contains_key(key) {
            ("unsupported_block_version", "version non prise en charge")
        } else {
            ("unsupported_block", "bloc absent du site")
        };
        result.push(ValidationIssue::new(
            "/fields",
            code,
            format!("{key} v{version} : {reason}"),
        ));
    }
    result.sort_by(|a, b| a.message.cmp(&b.message));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_versions_and_missing_blocks() {
        let site = SiteBlocks::from([("hero".into(), vec![1, 3])]);
        let refs = References {
            schema_versions: [
                ("page".into(), 2),
                ("hero".into(), 3),
                ("hero".into(), 2),
                ("card".into(), 1),
            ]
            .into(),
            ..Default::default()
        };
        let found = issues(&site, "page", &refs);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].code, "unsupported_block");
        assert_eq!(found[1].code, "unsupported_block_version");
        assert!(valid(&site));
        assert!(!valid(&SiteBlocks::from([("hero".into(), vec![0])])));
        assert!(!valid(&SiteBlocks::from([("invalid key".into(), vec![1])])));
    }
}
