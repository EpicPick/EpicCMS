//! Global UI state: session, toasts, theme.
use epiccms_shared_contracts::{SessionInfo, SpaceDto};
use leptos::prelude::*;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub error: bool,
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub session: RwSignal<Option<SessionInfo>>,
    pub toasts: RwSignal<Vec<Toast>>,
    pub theme: RwSignal<String>,
    /// Incremented when contents change outside the editor (e.g. an applied Epic plan).
    pub content_epoch: RwSignal<u32>,
    /// Request prepared by a screen for Epic: opens the panel with it, sends nothing.
    pub epic_prompt: RwSignal<Option<String>>,
}

impl AppState {
    pub fn new() -> Self {
        let theme = local_get("epiccms-theme").unwrap_or_else(|| {
            let dark = web_sys::window()
                .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
                .is_some_and(|m| m.matches());
            if dark { "dark".into() } else { "light".into() }
        });
        apply_theme(&theme);
        Self {
            session: RwSignal::new(None),
            toasts: RwSignal::new(vec![]),
            theme: RwSignal::new(theme),
            content_epoch: RwSignal::new(0),
            epic_prompt: RwSignal::new(None),
        }
    }

    pub fn toast(&self, text: impl Into<String>) {
        self.push(text.into(), false);
    }

    pub fn error(&self, text: impl Into<String>) {
        self.push(text.into(), true);
    }

    fn push(&self, text: String, error: bool) {
        let id = (js_sys::Math::random() * 1e12) as u64;
        self.toasts.update(|t| {
            t.push(Toast { id, text, error });
            if t.len() > 4 {
                t.remove(0);
            }
        });
        let toasts = self.toasts;
        set_timeout(
            move || toasts.update(|t| t.retain(|x| x.id != id)),
            Duration::from_millis(if error { 7000 } else { 3500 }),
        );
    }

    pub fn toggle_theme(&self) {
        let next = if self.theme.get_untracked() == "dark" {
            "light"
        } else {
            "dark"
        };
        self.theme.set(next.into());
        local_set("epiccms-theme", next);
        apply_theme(next);
    }

    pub fn space(&self, slug: &str) -> Option<SpaceDto> {
        self.session.with_untracked(|s| {
            s.as_ref()
                .and_then(|s| s.spaces.iter().find(|x| x.slug == slug).cloned())
        })
    }
}

thread_local! {
    static APP_STATE: std::cell::OnceCell<AppState> = const { std::cell::OnceCell::new() };
}

/// Global UI state. Usable anywhere, including inside async tasks after an `.await`
/// (where the reactive context is no longer available).
pub fn state() -> AppState {
    APP_STATE.with(|s| *s.get().expect("AppState initialised in App"))
}

pub fn install(st: AppState) {
    APP_STATE.with(|s| {
        let _ = s.set(st);
    });
}

fn apply_theme(theme: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = el.set_attribute("data-theme", theme);
    }
}

pub fn local_get(key: &str) -> Option<String> {
    web_sys::window()?
        .local_storage()
        .ok()??
        .get_item(key)
        .ok()?
}

pub fn local_set(key: &str, value: &str) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(key, value);
    }
}

/// Session expired: go back to the login page.
pub fn on_unauthorized() {
    if let Some(w) = web_sys::window() {
        let path = w.location().pathname().unwrap_or_default();
        let _ = w
            .location()
            .set_href(&format!("/login?next={}", crate::api::enc(&path)));
    }
}

/// Space scope check helper for the UI (the server enforces it anyway).
pub fn can(space: &Option<SpaceDto>, scope: &str) -> bool {
    space
        .as_ref()
        .is_some_and(|s| s.scopes.iter().any(|x| x == scope))
}
