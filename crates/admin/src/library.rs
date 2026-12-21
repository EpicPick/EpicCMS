//! Component library helpers shared by the Components page and the block picker:
//! folders (categories) in a stable order, search over name, key, folder and tags, and
//! the library icons.
use epiccms_shared_contracts::ComponentDto;
use leptos::prelude::*;

pub const UNSORTED: &str = "Sans dossier";

/// Folders of the starter kit first, in reading order; then the space's own folders.
const ORDER: &[&str] = &[
    "En-têtes",
    "Contenu",
    "Grilles",
    "Conversion",
    "Médias",
    "Structure",
    "Navigation",
    "Types de contenu",
];

fn rank(category: &str) -> (usize, String) {
    let i = ORDER
        .iter()
        .position(|c| *c == category)
        .unwrap_or(if category == UNSORTED {
            usize::MAX
        } else {
            ORDER.len()
        });
    (i, category.to_lowercase())
}

pub fn folder(c: &ComponentDto) -> String {
    c.category.clone().unwrap_or_else(|| UNSORTED.to_string())
}

/// Components grouped by folder, folders in a stable order, components by name.
pub fn group(items: &[ComponentDto]) -> Vec<(String, Vec<ComponentDto>)> {
    let mut folders: Vec<(String, Vec<ComponentDto>)> = vec![];
    for c in items {
        let f = folder(c);
        match folders.iter_mut().find(|(name, _)| *name == f) {
            Some((_, list)) => list.push(c.clone()),
            None => folders.push((f, vec![c.clone()])),
        }
    }
    folders.sort_by_key(|(name, _)| rank(name));
    for (_, list) in &mut folders {
        list.sort_by_key(|c| c.name.to_lowercase());
    }
    folders
}

fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// Accent-insensitive search in a single text.
pub fn text_matches(text: &str, query: &str) -> bool {
    let hay = fold(text);
    fold(query.trim())
        .split_whitespace()
        .all(|w| hay.contains(w))
}

/// Accent-insensitive search over name, key, folder, tags and description.
pub fn matches(c: &ComponentDto, query: &str) -> bool {
    let q = fold(query.trim());
    if q.is_empty() {
        return true;
    }
    let hay = fold(&format!(
        "{} {} {} {} {}",
        c.name,
        c.key,
        c.category.clone().unwrap_or_default(),
        c.tags.join(" "),
        c.description.clone().unwrap_or_default()
    ));
    q.split_whitespace().all(|w| hay.contains(w))
}

pub fn icon_path(name: &str) -> &'static str {
    match name {
        "hero" => "M3 5h18v10H3z M7 19h10",
        "header" => "M3 4h18v6H3z M6 14h12 M6 18h8",
        "text" => "M5 6h14 M5 10h14 M5 14h10 M5 18h12",
        "image" => "M3 5h18v14H3z M3 15l5-5 4 4 3-3 6 6",
        "grid" => "M4 4h7v7H4z M13 4h7v7h-7z M4 13h7v7H4z M13 13h7v7h-7z",
        "quote" => "M6 17c2 0 3-1.5 3-4V7H4v6h3 M15 17c2 0 3-1.5 3-4V7h-5v6h3",
        "chart" => "M4 20V10 M10 20V4 M16 20v-7 M22 20H2",
        "steps" => "M4 18h5v-4h5v-4h5V6",
        "clock" => "M12 3a9 9 0 100 18 9 9 0 000-18z M12 7v5l3 2",
        "columns" => "M4 4h7v16H4z M13 4h7v16h-7z",
        "info" => "M12 3a9 9 0 100 18 9 9 0 000-18z M12 11v6 M12 7.5v.5",
        "star" => "M12 3l2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2L3 9.6l6.2-.9z",
        "users" => {
            "M9 11a3 3 0 100-6 3 3 0 000 6z M3 20c0-3 3-5 6-5s6 2 6 5 M17 12a2.5 2.5 0 100-5 M17 15c2.5 0 4 1.6 4 4"
        }
        "message" => "M4 5h16v11H9l-5 4z",
        "logo" => "M12 3l8 4.5v9L12 21l-8-4.5v-9z",
        "gallery" => "M3 6h13v13H3z M8 3h13v13",
        "megaphone" => "M3 10v4h4l8 5V5L7 10z M18 9a3 3 0 010 6",
        "price" => "M3 12l9-9h9v9l-9 9z M16.5 7.5h.01",
        "compare" => "M4 6h7v12H4z M13 6h7v12h-7z M4 10h7 M13 10h7",
        "mail" => "M3 6h18v12H3z M3 6l9 7 9-7",
        "send" => "M3 11l18-8-8 18-2-8z",
        "video" => "M3 6h13v12H3z M16 10l5-3v10l-5-3",
        "map" => "M12 21s-6-5.5-6-11a6 6 0 0112 0c0 5.5-6 11-6 11z M12 12a2 2 0 100-4 2 2 0 000 4z",
        "link" => {
            "M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7l-1 1 M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7l1-1"
        }
        "faq" => {
            "M12 3a9 9 0 100 18 9 9 0 000-18z M9.5 9.5a2.5 2.5 0 114 2c-.9.6-1.5 1.2-1.5 2.5 M12 17h.01"
        }
        "tabs" => "M3 8h18v12H3z M3 8V4h6v4 M9 8V4h6v4",
        "list" => "M8 6h13 M8 12h13 M8 18h13 M3 6h.01 M3 12h.01 M3 18h.01",
        "divider" => "M3 12h18 M7 7h10 M7 17h10",
        "table" => "M3 5h18v14H3z M3 10h18 M3 15h18 M9 5v14",
        "nav" => "M4 12h4l3-3 3 3h6",
        "toc" => "M4 5h16 M7 10h13 M7 15h13 M4 20h16",
        "page" => "M6 3h9l4 4v14H6z M14 3v5h5",
        "article" => "M5 4h14v16H5z M8 8h8 M8 12h8 M8 16h5",
        "footer" => "M3 4h18v16H3z M3 15h18",
        _ => "M4 4h16v16H4z",
    }
}

#[component]
pub fn BlockIcon(#[prop(into)] name: Option<String>) -> impl IntoView {
    let d = icon_path(name.as_deref().unwrap_or(""));
    view! {
        <span class="block-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d=d></path></svg>
        </span>
    }
}
