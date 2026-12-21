//! Preview stage: iframe of the real client site + postMessage protocol (origin, source,
//! session and schema checks), viewports, handshake timeout and form fallback.
use super::model::{Model, PreviewLink};
use crate::api;
use crate::state::state;
use crate::ui::Icon;
use epiccms_shared_contracts::preview::{BridgeCapabilities, Envelope, MessageType};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_navigate;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Loading,
    NoPreviewUrl,
    Connecting,
    Ready { incremental: bool },
    Failed(String),
}

fn uuid_at(v: &Value, key: &str) -> Option<uuid::Uuid> {
    v.get(key)
        .and_then(Value::as_str)
        .and_then(|s| uuid::Uuid::parse_str(s).ok())
}

#[component]
pub fn PreviewStage(
    model: Model,
    viewport: RwSignal<String>,
    on_form_mode: Callback<()>,
) -> impl IntoView {
    let stage = RwSignal::new(Stage::Loading);
    let src = RwSignal::new(None::<String>);
    let navigate = use_navigate();
    let channels = model.space.with_value(|s| {
        let url = s.preview_url.as_deref()?;
        let origin = epiccms_domain::text::url_origin(url)?;
        let relative = url.strip_prefix(&origin)?;
        let (path, query) = relative.split_once('?').unwrap_or((relative, ""));
        let presta = path.ends_with("/index.php")
            && ["fc=module", "module=epiccms", "controller=preview"]
                .iter()
                .all(|param| query.split('&').any(|value| value == *param));
        ((presta || path.ends_with("/epiccms/preview")) && s.preview_origins.len() > 1).then(|| {
            (
                origin,
                s.preview_origins.clone(),
                presta || path.ends_with("/module/epiccms/preview"),
            )
        })
    });
    // The preview stage is remounted when a translation loads.
    let channel = RwSignal::new(channels.as_ref().map(|(origin, allowed, _)| {
        model
            .preview
            .with_value(|link| link.origin.clone())
            .filter(|previous| allowed.contains(previous))
            .unwrap_or_else(|| origin.clone())
    }));
    let generation = RwSignal::new(0u64);

    // 1. preview session (short-lived token, never in the URL)
    let start = move || {
        model.live_blocks.set(None);
        stage.set(Stage::Loading);
        let slug = model.slug();
        generation.update(|n| *n += 1);
        let serial = generation.get_untracked();
        let selected = channel.get_untracked();
        spawn_local(async move {
            let req = CreatePreviewSessionRequest {
                content_id: model.content_id,
                locale: Some(model.locale.get_untracked()),
                campaign_id: model.campaign,
            };
            let result =
                api::post::<_, PreviewSessionDto>(&format!("spaces/{slug}/preview-sessions"), &req)
                    .await;
            if generation.try_get_untracked() != Some(serial) {
                return;
            }
            match result {
                Ok(s) => match s.preview_url.clone() {
                    None => stage.set(Stage::NoPreviewUrl),
                    Some(mut url) => {
                        if let Some(selected) = selected.filter(|o| s.allowed_origins.contains(o))
                            && let Some(base) = epiccms_domain::text::url_origin(&url)
                        {
                            url.replace_range(..base.len(), &selected);
                        }
                        let origin = epiccms_domain::text::url_origin(&url).unwrap_or_default();
                        model.preview.set_value(PreviewLink {
                            session: Some(s),
                            origin: Some(origin),
                            ready: false,
                            incremental: false,
                            editing: false,
                        });
                        src.set(Some(url));
                        stage.set(Stage::Connecting);
                        // handshake timeout -> visible fallback
                        gloo_timers::callback::Timeout::new(8000, move || {
                            if generation.try_get_untracked()==Some(serial) && stage.get_untracked() == Stage::Connecting {
                                stage.set(Stage::Failed("Le site n'a pas répondu (bridge absent, iframe refusée ou site hors ligne).".into()));
                            }
                        })
                        .forget();
                    }
                },
                Err(e) => stage.set(Stage::Failed(e.message())),
            }
        });
    };
    Effect::new(move |prev: Option<(String, Option<String>)>| {
        let loc = (model.locale.get(), channel.get());
        if prev.as_ref() != Some(&loc) {
            start();
        }
        loc
    });

    // 2. message listener: strict checks before reading anything
    let handle = window_event_listener(leptos::ev::message, move |ev: web_sys::MessageEvent| {
        let link = model.preview.get_value();
        let (Some(session), Some(origin)) = (link.session.clone(), link.origin.clone()) else {
            return;
        };
        let allowed_origin = ev.origin() == origin
            && model
                .space
                .with_value(|s| s.preview_origins.contains(&origin));
        let frame_window = model
            .iframe
            .get_untracked()
            .and_then(|f| f.content_window());
        let same_source = match (ev.source(), frame_window) {
            (Some(src), Some(win)) => {
                wasm_bindgen::JsValue::from(src) == wasm_bindgen::JsValue::from(win)
            }
            _ => false,
        };
        let data = js_sys::JSON::stringify(&ev.data())
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default();
        let envelope: Option<Envelope> = serde_json::from_str(&data).ok();
        let valid = envelope
            .as_ref()
            .is_some_and(|e| e.is_valid_for(&session.session_id.to_string()));
        if !(allowed_origin && same_source && valid) {
            if data.contains("epiccms.preview") || !allowed_origin {
                model.rejected_messages.update(|n| *n += 1);
            }
            return;
        }
        let msg = envelope.expect("validated");
        match msg.kind {
            MessageType::BridgeReady => {
                let caps: BridgeCapabilities =
                    serde_json::from_value(msg.payload.clone()).unwrap_or_default();
                if caps.space.as_ref().is_some_and(|s| s != &session.space) {
                    stage.set(Stage::Failed(
                        "Le site déclare un autre espace EpicCMS.".into(),
                    ));
                    return;
                }
                model.live_blocks.set(
                    caps.site_blocks
                        .filter(epiccms_domain::compatibility::valid),
                );
                model.preview.update_value(|p| {
                    p.ready = true;
                    p.incremental = caps.incremental;
                    p.editing = caps.features.iter().any(|f| f == "editing");
                });
                stage.set(Stage::Ready {
                    incremental: caps.incremental,
                });
                model.send_init();
            }
            MessageType::BlockSelected => {
                let id = msg
                    .payload
                    .get("blockId")
                    .and_then(Value::as_str)
                    .and_then(|s| uuid::Uuid::parse_str(s).ok());
                if let Some(id) = id
                    && model.block(id).is_some()
                {
                    model.select(Some(id), false);
                    let sel = format!("[data-block-id=\"{id}\"]");
                    if let Some(el) = web_sys::window()
                        .and_then(|w| w.document())
                        .and_then(|d| d.query_selector(&sel).ok().flatten())
                    {
                        el.scroll_into_view_with_bool(false);
                    }
                }
            }
            MessageType::RenderComplete => {
                model.note_render_complete();
                // the page starts from the saved draft: show the texts still to be written
                if msg.payload.get("phase").and_then(Value::as_str) == Some("init")
                    && model.preview.with_value(|p| p.incremental)
                {
                    model.push_preview(false);
                }
            }
            MessageType::DragStarted => {
                if let Some(id) = uuid_at(&msg.payload, "blockId") {
                    model.drag_block(id);
                }
            }
            MessageType::BlockDropped => {
                let p = &msg.payload;
                if let (Some(field), Some(index)) = (
                    p.get("field").and_then(Value::as_str),
                    p.get("index").and_then(Value::as_u64),
                ) {
                    model.dropped(
                        uuid_at(p, "blockId"),
                        uuid_at(p, "parentId"),
                        field.to_string(),
                        index as usize,
                    );
                }
            }
            MessageType::TextEdited => {
                let p = &msg.payload;
                if let (Some(id), Some(field), Some(value)) = (
                    uuid_at(p, "blockId"),
                    p.get("field").and_then(Value::as_str),
                    p.get("value"),
                ) {
                    model.text_edited(id, field, value);
                }
            }
            MessageType::BlockCommand if model.can("content:write") => {
                let id =
                    uuid_at(&msg.payload, "blockId").filter(|id| model.position(*id).is_some());
                match (msg.payload.get("command").and_then(Value::as_str), id) {
                    (Some("undo"), _) => model.undo(),
                    (Some("redo"), _) => model.redo(),
                    (Some("duplicate"), Some(id)) => super::tree::duplicate(&model, id),
                    (Some("delete"), Some(id)) if model.can("content:destructive") => {
                        model.confirm_delete.set(Some(id))
                    }
                    (Some("save"), Some(id)) => model.save_target.set(Some(Some(id))),
                    (Some("insert_after"), Some(id)) => {
                        if let Some((parent, field, index, _)) = model.position(id) {
                            model.add_target.set(Some((parent, field, Some(index + 1))));
                        }
                    }
                    _ => {}
                }
            }
            MessageType::RenderError => {
                let m = msg
                    .payload
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("erreur inconnue")
                    .to_string();
                state().error(format!("Erreur de rendu du site : {m}"));
            }
            MessageType::Navigate => {
                let path = msg
                    .payload
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("/")
                    .to_string();
                let slug = model.slug();
                let locale = model.locale.get_untracked();
                let navigate = navigate.clone();
                spawn_local(async move {
                    let url = format!(
                        "spaces/{slug}/contents?locale={}&path={}&limit=5",
                        api::enc(&locale),
                        api::enc(&path)
                    );
                    match api::get::<Page<ContentSummaryDto>>(&url)
                        .await
                        .ok()
                        .and_then(|p| p.data.into_iter().find(|c| c.path == path))
                    {
                        Some(c) if c.id != model.content_id => navigate(
                            &format!("/s/{slug}/edit/{}?locale={locale}", c.id),
                            Default::default(),
                        ),
                        Some(_) => {}
                        None => state().toast(format!("Aucun contenu pour {path}")),
                    }
                });
            }
            _ => {}
        }
    });
    on_cleanup(move || handle.remove());

    Effect::new(move |_| {
        let v = viewport.get();
        let (w, h) = match v.as_str() {
            "mobile" => (390, 844),
            "tablet" => (820, 1180),
            _ => (1280, 800),
        };
        model.post(
            MessageType::ViewportChanged,
            serde_json::json!({"width": w, "height": h, "device": v}),
        );
    });

    let reload = move |_| {
        model.preview.update_value(|p| p.ready = false);
        start();
    };
    view! {
        <section class="stage" data-testid="stage" data-rejected-messages=move || model.rejected_messages.get().to_string()>
            <div class="stage-bar">
                <div class="segmented" role="group" aria-label="Aperçu">
                    {[("desktop", "Bureau"), ("tablet", "Tablette"), ("mobile", "Mobile")].into_iter().map(|(k, l)| view! {
                        <button aria-pressed=move || (viewport.get() == k).to_string() on:click=move |_| {viewport.set(k.to_string());model.screen_styles.set(true);} data-viewport=k>{l}</button>
                    }).collect::<Vec<_>>()}
                </div>
                {channels.map(|(_,origins,presta)|view!{
                    <select class="input shop-channel" aria-label=if presta {"Boutique"} else {"Canal de vente"} prop:value=move ||channel.get().unwrap_or_default()
                        on:change=move |ev|channel.set(Some(event_target_value(&ev)))>
                        {origins.into_iter().map(|origin|view!{<option value=origin.clone()>{origin.clone()}</option>}).collect::<Vec<_>>()}
                    </select>
                })}
                <div class="url-pill"><span class="truncate">{move || if channel.get().is_some() {model.locale.get()} else {src.get().map(|s| s.split('?').next().unwrap_or("").to_string()).unwrap_or_else(|| "—".into())}}</span><span class="spacer"></span>
                    {move || match stage.get() {
                        Stage::Ready { incremental: true } => view! { <span class="badge badge-published plain" data-testid="bridge-status">"bridge v1 · incrémental"</span> }.into_any(),
                        Stage::Ready { incremental: false } => view! { <span class="badge badge-info plain" data-testid="bridge-status">"bridge v1 · rechargement"</span> }.into_any(),
                        Stage::Connecting => view! { <span class="badge plain">"connexion…"</span> }.into_any(),
                        _ => view! { <span class="badge badge-error plain">"hors ligne"</span> }.into_any(),
                    }}
                    {move || model.last_render_ms.get().map(|ms| view! { <span class="xs muted" title="Délai édition → rendu">{format!("{ms:.0} ms")}</span> })}
                </div>
                <button class="btn btn-sm btn-ghost btn-icon" title="Recharger l'aperçu" aria-label="Recharger l'aperçu" on:click=reload><Icon name="reload" class="nav-icon"/></button>
            </div>
            <div class="stage-canvas">
                {move || match stage.get() {
                    Stage::NoPreviewUrl => view! { <div class="stage-fallback card card-body"><h3>"Aucune URL d'aperçu"</h3><p class="muted" style="margin:8px 0 14px">"Configurez l'URL d'aperçu du site dans les paramètres de l'espace. Le mode formulaire reste disponible."</p>
                        <button class="btn btn-primary" on:click=move |_| on_form_mode.run(())>"Passer en mode formulaire"</button></div> }.into_any(),
                    Stage::Failed(m) => view! { <div class="stage-fallback card card-body" data-testid="preview-failed"><h3>"Aperçu indisponible"</h3><p class="muted" style="margin:8px 0 14px">{m}</p>
                        <div class="row" style="justify-content:center"><button class="btn" on:click=reload>"Réessayer"</button><button class="btn btn-primary" on:click=move |_| on_form_mode.run(())>"Mode formulaire"</button></div></div> }.into_any(),
                    _ => ().into_any(),
                }}
                <div class="device" class:fixed-screen=move || model.screen_styles.get() class:library-drag=move || model.dragging.get() data-viewport=move || viewport.get() style:display=move || if matches!(stage.get(), Stage::Connecting | Stage::Ready { .. }) { "flex" } else { "none" }>
                    <iframe node_ref=model.iframe title="Aperçu du site" src=move || src.get()
                        sandbox="allow-scripts allow-same-origin allow-forms allow-popups" referrerpolicy="strict-origin" data-testid="preview-frame"></iframe>
                </div>
            </div>
        </section>
    }
}
