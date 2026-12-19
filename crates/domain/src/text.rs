//! Normalisation of slugs, paths, keys and locales.

/// Normalises a free-form string into a URL slug segment: lowercase ASCII, digits, dashes.
/// Common Latin diacritics are folded ("Prestations éco" -> "prestations-eco").
pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_dash = true;
    for ch in input.chars() {
        let folded = fold_char(ch);
        for c in folded.chars() {
            if c.is_ascii_alphanumeric() {
                out.push(c.to_ascii_lowercase());
                last_dash = false;
            } else if !last_dash {
                out.push('-');
                last_dash = true;
            }
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn fold_char(c: char) -> String {
    let s = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "a",
        'æ' | 'Æ' => "ae",
        'ç' | 'Ç' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i",
        'ñ' | 'Ñ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => "o",
        'œ' | 'Œ' => "oe",
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "u",
        'ý' | 'ÿ' | 'Ý' => "y",
        'ß' => "ss",
        _ => return c.to_string(),
    };
    s.to_string()
}

/// Normalises a content path: leading slash, slugified segments, no trailing slash
/// (except root "/"). Returns `None` when the path is invalid (e.g. ".." segments).
pub fn normalize_path(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.len() > 512 {
        return None;
    }
    let mut segments = Vec::new();
    for raw in trimmed.split('/') {
        if raw.is_empty() {
            continue;
        }
        if raw == "." || raw == ".." {
            return None;
        }
        let seg = slugify(raw);
        if seg.is_empty() {
            return None;
        }
        segments.push(seg);
    }
    if segments.len() > 16 {
        return None;
    }
    Some(format!("/{}", segments.join("/")))
}

/// Validates a technical key (component keys, field keys): `[a-z][a-z0-9_]{0,63}`.
pub fn is_valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    key.len() <= 64 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Validates and normalises a BCP 47 language tag of the common forms
/// `ll`, `ll-RR`, `ll-Scri`, `ll-Scri-RR` (e.g. `fr`, `fr-FR`, `zh-Hant-TW`).
pub fn normalize_locale(input: &str) -> Option<String> {
    let parts: Vec<&str> = input.trim().split(['-', '_']).collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let lang = parts[0];
    if !(2..=3).contains(&lang.len()) || !lang.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut out = lang.to_ascii_lowercase();
    for (i, p) in parts.iter().enumerate().skip(1) {
        if p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()) && i == 1 {
            let mut s = p.to_ascii_lowercase();
            s[..1].make_ascii_uppercase();
            out.push('-');
            out.push_str(&s);
        } else if (p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
            || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
        {
            out.push('-');
            out.push_str(&p.to_ascii_uppercase());
        } else {
            return None;
        }
    }
    Some(out)
}

/// Normalises an e-mail address for uniqueness (trim + lowercase). Minimal syntax check.
pub fn normalize_email(input: &str) -> Option<String> {
    let e = input.trim().to_lowercase();
    let (local, domain) = e.split_once('@')?;
    if local.is_empty()
        || domain.len() < 3
        || !domain.contains('.')
        || e.len() > 254
        || e.contains(' ')
    {
        return None;
    }
    Some(e)
}

/// `scheme://host[:port]` of an absolute URL, whatever follows (path, query or fragment).
pub fn url_origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (!scheme.is_empty() && !host.is_empty()).then(|| format!("{scheme}://{host}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn url_origin_ignores_path_query_and_fragment() {
        for url in [
            "http://localhost:4200",
            "http://localhost:4200/",
            "http://localhost:4200?epic_preview=x&path=/a",
            "http://localhost:4200#top",
            "http://localhost:4200/fr/page?x=1",
        ] {
            assert_eq!(
                url_origin(url).as_deref(),
                Some("http://localhost:4200"),
                "{url}"
            );
        }
        assert_eq!(url_origin("/relative"), None);
        assert_eq!(url_origin("http://"), None);
    }

    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slugify("Nos Prestations éco !"), "nos-prestations-eco");
        assert_eq!(slugify("  --Œuvre--  "), "oeuvre");
        assert_eq!(slugify("___"), "");
    }

    #[test]
    fn paths() {
        assert_eq!(
            normalize_path("/Services/Nos Offres/").unwrap(),
            "/services/nos-offres"
        );
        assert_eq!(normalize_path("").unwrap(), "/");
        assert_eq!(normalize_path("/").unwrap(), "/");
        assert!(normalize_path("/a/../b").is_none());
        assert!(normalize_path("/%%%").is_none());
    }

    #[test]
    fn locales() {
        assert_eq!(normalize_locale("fr-fr").unwrap(), "fr-FR");
        assert_eq!(normalize_locale("en_gb").unwrap(), "en-GB");
        assert_eq!(normalize_locale("zh-hant-tw").unwrap(), "zh-Hant-TW");
        assert_eq!(normalize_locale("es-419").unwrap(), "es-419");
        assert_eq!(normalize_locale("de").unwrap(), "de");
        assert!(normalize_locale("french").is_none());
        assert!(normalize_locale("fr-FRA-x").is_none());
    }

    #[test]
    fn keys_and_emails() {
        assert!(is_valid_key("hero_title2"));
        assert!(!is_valid_key("Hero"));
        assert!(!is_valid_key("2hero"));
        assert!(!is_valid_key("he-ro"));
        assert_eq!(
            normalize_email(" Camille@Example.COM ").unwrap(),
            "camille@example.com"
        );
        assert!(normalize_email("nope").is_none());
    }
}
