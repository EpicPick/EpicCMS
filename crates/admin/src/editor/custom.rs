//! Custom field: a page of the site edits the value in a frame (protocol `epiccms.field`
//! v1, ADR-016). The page never receives a token: only this value, its settings and locale.
use super::model::Model;
use epiccms_domain::{limits, text::url_origin};
use leptos::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;

const PROTOCOL: &str = "epiccms.field";
const VERSION: u64 = 1;

/// Full address and origin of the editing page, or why it cannot be shown.
fn resolve(model: Model, url: &str) -> Result<(String, String), String> {
    let (preview, allowed) = model
        .space
        .with_value(|s| (s.preview_url.clone(), s.preview_origins.clone()));
    let full = if url.starts_with('/') {
        let base = preview
            .as_deref()
            .and_then(url_origin)
            .ok_or("Configurez l’URL d’aperçu de l’espace pour afficher ce champ.")?;
        format!("{base}{url}")
    } else {
        url.to_string()
    };
    let origin = url_origin(&full).ok_or("Adresse de la page d’édition invalide.")?;
    let own = window().location().origin().unwrap_or_default();
    // on the CMS origin, the page could act as the signed-in person
    if origin == own {
        return Err("La page d’édition ne peut pas être hébergée sur le domaine du CMS.".into());
    }
    if !allowed.contains(&origin) {
        return Err(format!(
            "{origin} n’est pas une origine d’aperçu autorisée : ajoutez-la dans Paramètres."
        ));
    }
    Ok((full, origin))
}

#[component]
pub fn CustomField(
    model: Model,
    value: Signal<Option<Value>>,
    on_change: Callback<Value>,
    url: String,
    settings: Option<Value>,
    key: String,
    label: String,
    readonly: bool,
) -> impl IntoView {
    let (src, origin) = match resolve(model, &url) {
        Ok(found) => found,
        Err(message) => {
            return view! { <p class="help" role="status" data-testid="custom-unavailable">{message}</p> }
                .into_any();
        }
    };
    let frame = NodeRef::<leptos::html::Iframe>::new();
    let ready = RwSignal::new(false);
    let late = RwSignal::new(false);
    let height = RwSignal::new(80u32);
    // what the page already shows: only outside changes (undo, conflict…) are sent back
    let known = StoredValue::new(Value::Null);
    let target = origin.clone();
    let post = move |kind: &str, payload: Value| {
        let message =
            json!({"protocol": PROTOCOL, "version": VERSION, "type": kind, "payload": payload});
        if let Some(win) = frame.get_untracked().and_then(|f| f.content_window())
            && let Ok(js) = js_sys::JSON::parse(&message.to_string())
        {
            let _ = win.post_message(&js, &target);
        }
    };
    let send = StoredValue::new(post);
    let title = label.clone();

    let handle = window_event_listener(leptos::ev::message, move |ev: web_sys::MessageEvent| {
        let from_frame = ev.origin() == origin
            && match (
                ev.source(),
                frame.get_untracked().and_then(|f| f.content_window()),
            ) {
                (Some(source), Some(win)) => JsValue::from(source) == JsValue::from(win),
                _ => false,
            };
        if !from_frame {
            return;
        }
        let Some(data) = js_sys::JSON::stringify(&ev.data())
            .ok()
            .and_then(|s| s.as_string())
            .filter(|s| s.len() <= 2 * limits::MAX_CUSTOM_BYTES)
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .filter(|m| m["protocol"] == PROTOCOL && m["version"] == VERSION)
        else {
            return;
        };
        match data["type"].as_str() {
            Some("ready") => {
                let current = value.get_untracked().unwrap_or(Value::Null);
                known.set_value(current.clone());
                send.with_value(|s| {
                    s(
                        "init",
                        json!({"value": current, "settings": settings, "key": key, "label": label,
                            "locale": model.locale.get_untracked(), "readonly": readonly}),
                    )
                });
                ready.set(true);
            }
            Some("change") if !readonly && ready.get_untracked() => {
                let next = data["payload"]["value"].clone();
                if next != known.get_value() {
                    known.set_value(next.clone());
                    on_change.run(next);
                }
            }
            Some("resize") => {
                if let Some(h) = data["payload"]["height"].as_f64() {
                    height.set(h.clamp(40.0, 800.0) as u32);
                }
            }
            _ => {}
        }
    });
    on_cleanup(move || handle.remove());
    Effect::new(move |_| {
        let current = value.get().unwrap_or(Value::Null);
        if ready.get() && current != known.get_value() {
            known.set_value(current.clone());
            send.with_value(|s| s("value", json!({"value": current})));
        }
    });
    gloo_timers::callback::Timeout::new(8000, move || {
        late.try_set(true);
    })
    .forget();

    view! {
        <iframe class="custom-field" node_ref=frame src=src title=title style:height=move || format!("{}px", height.get())
            sandbox="allow-scripts allow-same-origin allow-forms allow-popups" referrerpolicy="strict-origin" data-testid="custom-field"></iframe>
        {move || (late.get() && !ready.get()).then(|| view! {
            <p class="help" role="status">"La page d’édition ne répond pas. La valeur enregistrée est conservée."
                {(!readonly && value.get().is_some()).then(|| view! { " " <button type="button" class="btn btn-sm btn-ghost" on:click=move |_| on_change.run(Value::Null)>"Effacer la valeur"</button> })}</p>
        })}
    }
    .into_any()
}
