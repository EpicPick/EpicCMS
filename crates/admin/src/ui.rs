//! Design-system components (see crates/admin/style).
use leptos::prelude::*;
use time::OffsetDateTime;

pub fn icon_path(name: &str) -> &'static str {
    match name {
        "shop" => {
            "M4 10v10h16V10 M2 9l2-6h16l2 6a3 3 0 0 1-5 2 3 3 0 0 1-5 0 3 3 0 0 1-5 0 3 3 0 0 1-5-2z M9 20v-6h6v6"
        }
        "home" => "M3 11l9-7 9 7v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z",
        "content" => "M4 4h16v16H4z M8 9h8 M8 13h8 M8 17h5",
        "schema" => "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M17.5 14v7 M14 17.5h7",
        "media" => "M3 4h18v16H3z M21 16l-5-5-9 9 M9 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4",
        "agents" => "M5 8h14v11H5z M12 4v4 M9 13h.01 M15 13h.01 M9.5 16h5",
        "settings" => {
            "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6 M4 12h2 M18 12h2 M12 4v2 M12 18v2 M6.3 6.3l1.4 1.4 M16.3 16.3l1.4 1.4 M6.3 17.7l1.4-1.4 M16.3 7.7l1.4-1.4"
        }
        "audit" => "M12 8v4l3 2 M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18",
        "api" => "M8 8l-4 4 4 4 M16 8l4 4-4 4 M13.5 5l-3 14",
        "search" => "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14 M20 20l-3.5-3.5",
        "plus" => "M12 5v14 M5 12h14",
        "close" => "M6 6l12 12 M18 6L6 18",
        "copy" => "M8 8h12v12H8z M4 16V4h12",
        "inbox" => "M3 13l3-9h12l3 9v7H3z M3 13h5l1 3h6l1-3h5",
        "split" => "M4 4h7v16H4z M13 4h7v16h-7z M7 9v0.01 M16 9v6",
        "calendar" => "M4 5h16v15H4z M4 10h16 M8 3v4 M16 3v4",
        "bookmark" => "M6 3h12v18l-6-4-6 4z",
        "undo" => "M4 9h10a6 6 0 0 1 0 12H8 M8 5L4 9l4 4",
        "redo" => "M20 9H10a6 6 0 0 0 0 12h6 M16 5l4 4-4 4",
        "layout" => "M4 4h16v5H4z M4 13h7v7H4z M15 13h5v7h-5z",
        "trash" => "M4 7h16 M9 7V4h6v3 M6 7l1 13h10l1-13",
        "up" => "M12 19V5 M6 11l6-6 6 6",
        "down" => "M12 5v14 M6 13l6 6 6-6",
        "back" => "M15 6l-6 6 6 6",
        "reload" => "M20 11a8 8 0 1 0-2.3 5.7 M20 5v6h-6",
        "external" => "M14 4h6v6 M20 4l-9 9 M18 14v6H4V6h6",
        "folder" => "M3 6h6l2 2h10v11H3z",
        "moon" => "M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z",
        "sun" => {
            "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8 M12 2v2 M12 20v2 M4 12H2 M22 12h-2 M5 5l1.5 1.5 M17.5 17.5L19 19 M5 19l1.5-1.5 M17.5 6.5L19 5"
        }
        "logout" => "M15 4h4v16h-4 M10 16l4-4-4-4 M14 12H4",
        "eye" => "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6",
        "panel" => "M3 4h18v16H3z M15 4v16",
        _ => "M12 12h.01",
    }
}

/// The EpicCMS mark at small sizes (docs/brand, favicon variant): an E of blocks,
/// the missing one being placed.
#[component]
pub fn BrandMark() -> impl IntoView {
    const E: [&str; 5] = ["111", "100", "110", "100", "111"];
    let blocks = E
        .iter()
        .enumerate()
        .flat_map(|(i, row)| {
            row.chars()
                .enumerate()
                .filter(|&(_, cell)| cell == '1')
                .map(move |(j, _)| {
                    view! { <rect class="bm-block" x=31 + j * 21 y=10 + i * 21 width="16" height="16" rx="4"></rect> }
                })
        })
        .collect::<Vec<_>>();
    view! {
        <svg class="brand-mark" viewBox="0 0 120 120" aria-hidden="true">
            <rect class="bm-bg" x="1" y="1" width="118" height="118" rx="22"></rect>
            {blocks}
            <rect class="bm-move" x="92" y="44" width="16" height="16" rx="4" transform="rotate(12 100 52)"></rect>
        </svg>
    }
}

#[component]
pub fn Icon(
    #[prop(into)] name: String,
    #[prop(optional, into)] class: Option<String>,
) -> impl IntoView {
    view! {
        <svg class=class.unwrap_or_else(|| "nav-icon".into()) viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d=icon_path(&name)></path>
        </svg>
    }
}

pub fn state_badge(state: &str) -> AnyView {
    let (class, label) = match state {
        "published" => ("badge badge-published", "Publié"),
        "changed" => ("badge badge-changed", "Publié · modifié"),
        "archived" => ("badge", "Archivé"),
        _ => ("badge badge-draft", "Brouillon"),
    };
    view! { <span class=class>{label}</span> }.into_any()
}

pub fn relative(ts: &OffsetDateTime) -> String {
    let secs = (OffsetDateTime::now_utc() - *ts).whole_seconds();
    match secs {
        s if s < 45 => "à l'instant".into(),
        s if s < 3600 => format!("il y a {} min", (s / 60).max(1)),
        s if s < 86_400 => format!("il y a {} h", s / 3600),
        s if s < 7 * 86_400 => format!("il y a {} j", s / 86_400),
        _ => ts
            .format(time::macros::format_description!("[day]/[month]/[year]"))
            .unwrap_or_default(),
    }
}

pub fn bytes(n: Option<i64>) -> String {
    match n {
        None => "—".into(),
        Some(n) if n < 1024 => format!("{n} o"),
        Some(n) if n < 1024 * 1024 => format!("{:.0} Ko", n as f64 / 1024.0),
        Some(n) => format!("{:.1} Mo", n as f64 / 1024.0 / 1024.0),
    }
}

pub fn type_initials(key: &str) -> String {
    key.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

#[component]
pub fn Toasts() -> impl IntoView {
    let st = crate::state::state();
    view! {
        <div class="toasts" role="status" aria-live="polite">
            <For each=move || st.toasts.get() key=|t| t.id children=move |t| {
                view! { <div class="toast" class:error=t.error data-testid="toast">{t.text.clone()}</div> }
            } />
        </div>
    }
}

/// Modal dialog: Escape and backdrop click close it.
#[component]
pub fn Modal(
    #[prop(into)] title: String,
    on_close: Callback<()>,
    #[prop(optional)] wide: bool,
    children: Children,
) -> impl IntoView {
    let close = move || on_close.run(());
    let handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            close();
        }
    });
    on_cleanup(move || handle.remove());
    view! {
        <div class="backdrop" on:click=move |ev| {
            if event_target::<web_sys::HtmlElement>(&ev).class_list().contains("backdrop") { close() }
        }>
            <div class="dialog" class:dialog-wide=wide role="dialog" aria-modal="true" aria-label=title.clone()>
                <div class="dialog-head row"><h2 class="grow">{title.clone()}</h2>
                    <button class="btn btn-ghost btn-icon btn-sm" aria-label="Fermer" on:click=move |_| close()><Icon name="close" class="nav-icon"/></button>
                </div>
                {children()}
            </div>
        </div>
    }
}

#[component]
pub fn Confirm(
    #[prop(into)] title: String,
    #[prop(into)] message: String,
    #[prop(into)] confirm_label: String,
    on_confirm: Callback<()>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let btn = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if let Some(b) = btn.get() {
            let _ = b.focus();
        }
    });
    view! {
        <Modal title=title on_close=on_cancel>
            <div class="dialog-body"><p>{message}</p></div>
            <div class="dialog-foot">
                <button class="btn" on:click=move |_| on_cancel.run(())>"Annuler"</button>
                <button class="btn btn-danger-solid" node_ref=btn on:click=move |_| on_confirm.run(()) data-testid="confirm">{confirm_label}</button>
            </div>
        </Modal>
    }
}

#[component]
pub fn Empty(
    #[prop(into)] title: String,
    #[prop(into)] text: String,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class="empty"><div class="empty-art"></div><h3>{title}</h3><p>{text}</p>
            <div style="margin-top:14px">{children.map(|c| c())}</div>
        </div>
    }
}

#[component]
pub fn Loading() -> impl IntoView {
    view! { <div class="col" style="padding:20px;gap:10px" aria-busy="true"><div class="skeleton" style="width:40%"></div><div class="skeleton"></div><div class="skeleton" style="width:70%"></div></div> }
}

pub fn copy_to_clipboard(text: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(text);
    }
}
