//! Image framing: the point to keep visible and the format of one use. The original file
//! is never changed; sites apply the choice when they crop.
use crate::api;
use crate::ui::{Loading, Modal};
use epiccms_domain::document::ASSET_RATIOS;
use epiccms_shared_contracts::{AssetDto, FocusPoint};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

fn round(n: f64) -> f64 {
    (n.clamp(0.0, 1.0) * 100.0).round() / 100.0
}

const CENTRE: FocusPoint = FocusPoint { x: 0.5, y: 0.5 };

/// The whole image, with a dot to click, drag or move with the arrow keys.
#[component]
pub fn FocusPicker(
    url: String,
    focus: Signal<Option<FocusPoint>>,
    on_change: Callback<FocusPoint>,
    readonly: bool,
) -> impl IntoView {
    let frame = NodeRef::<leptos::html::Div>::new();
    let point = move || focus.get().unwrap_or(CENTRE);
    let set = move |x: f64, y: f64| {
        if !readonly {
            on_change.run(FocusPoint {
                x: round(x),
                y: round(y),
            });
        }
    };
    let place = move |ev: &web_sys::MouseEvent| {
        let Some(el) = frame.get_untracked() else {
            return;
        };
        let r = el.get_bounding_client_rect();
        if r.width() > 0.0 && r.height() > 0.0 {
            set(
                (f64::from(ev.client_x()) - r.left()) / r.width(),
                (f64::from(ev.client_y()) - r.top()) / r.height(),
            );
        }
    };
    view! {
        <div class="focus-pick" class:readonly=readonly node_ref=frame data-testid="focus-picker"
            on:pointerdown=move |ev| place(&ev)
            on:pointermove=move |ev| if ev.buttons() == 1 { place(&ev) }>
            <img src=url alt="" draggable="false"/>
            <button type="button" class="focus-dot" disabled=readonly
                style:left=move || format!("{}%", point().x * 100.0) style:top=move || format!("{}%", point().y * 100.0)
                aria-label=move || format!("Point d’intérêt : {:.0} % depuis la gauche, {:.0} % depuis le haut. Flèches pour déplacer.", point().x * 100.0, point().y * 100.0)
                on:keydown=move |ev| {
                    let p = focus.get_untracked().unwrap_or(CENTRE);
                    let by = if ev.shift_key() { 0.1 } else { 0.02 };
                    let (x, y) = match ev.key().as_str() {
                        "ArrowLeft" => (p.x - by, p.y),
                        "ArrowRight" => (p.x + by, p.y),
                        "ArrowUp" => (p.x, p.y - by),
                        "ArrowDown" => (p.x, p.y + by),
                        _ => return,
                    };
                    ev.prevent_default();
                    set(x, y);
                }></button>
        </div>
    }
}

/// Framing of one image of a page: format, and a focal point replacing the media's own.
#[component]
pub fn FramingDialog(
    slug: String,
    value: Value,
    on_save: Callback<Value>,
    on_close: Callback<()>,
) -> impl IntoView {
    let id = value["assetId"].as_str().unwrap_or_default().to_string();
    let focus = RwSignal::new(FocusPoint::deserialize(&value["focus"]).ok());
    let ratio = RwSignal::new(value["ratio"].as_str().unwrap_or_default().to_string());
    let asset = LocalResource::new(move || {
        let url = format!("spaces/{slug}/assets/{id}");
        async move { api::get::<AssetDto>(&url).await }
    });
    let save = move |_| {
        let mut next = value.clone();
        if let Some(o) = next.as_object_mut() {
            o.remove("focus");
            o.remove("ratio");
            if let Some(f) = focus.get_untracked() {
                o.insert("focus".into(), json!(f));
            }
            let r = ratio.get_untracked();
            if !r.is_empty() {
                o.insert("ratio".into(), json!(r));
            }
        }
        on_save.run(next);
    };
    view! {
        <Modal title="Cadrer l’image" on_close=on_close wide=true>
            <div class="dialog-body" data-testid="framing">
                {move || match asset.get() {
                    None => view! { <Loading/> }.into_any(),
                    Some(Err(e)) => view! { <p class="banner banner-error">{e.message()}</p> }.into_any(),
                    Some(Ok(a)) if !a.mime.as_deref().is_some_and(|m| m.starts_with("image/")) =>
                        view! { <p class="help">"Le cadrage ne concerne que les images."</p> }.into_any(),
                    Some(Ok(a)) => {
                        let shared = a.focus;
                        let shown = Signal::derive(move || focus.get().or(shared));
                        let url = a.url.clone();
                        view! {
                            <div class="field"><span class="label">"Format"</span>
                                <div class="segmented" role="group" aria-label="Format">
                                    {std::iter::once(("", "Selon le site")).chain(ASSET_RATIOS.iter().map(|r| (*r, *r))).map(|(key, label)| view! {
                                        <button type="button" aria-pressed=move || (ratio.get() == key).to_string() on:click=move |_| ratio.set(key.into())>{label}</button>
                                    }).collect_view()}
                                </div></div>
                            <div class="framing">
                                <div>
                                    <FocusPicker url=a.url.clone() focus=shown on_change=Callback::new(move |f| focus.set(Some(f))) readonly=false/>
                                    <p class="help">{move || if focus.get().is_some() { "Point d’intérêt propre à cet emplacement." } else { "Point d’intérêt du média. Cliquez pour en choisir un autre ici." }}</p>
                                    {move || focus.get().is_some().then(|| view! { <button type="button" class="btn btn-sm btn-ghost" on:click=move |_| focus.set(None)>"Reprendre celui du média"</button> })}
                                </div>
                                <div class="framing-results" aria-hidden="true">
                                    {move || {
                                        let chosen = ratio.get();
                                        let list = if chosen.is_empty() { vec!["16:9".to_string(), "1:1".into(), "4:5".into()] } else { vec![chosen] };
                                        list.into_iter().map(|r| view! {
                                            <img src=url.clone() alt="" style:aspect-ratio=r.replace(':', " / ")
                                                style:object-position=move || { let p = shown.get().unwrap_or(CENTRE); format!("{}% {}%", p.x * 100.0, p.y * 100.0) }/>
                                        }).collect_view()
                                    }}
                                </div>
                            </div>
                        }.into_any()
                    }
                }}
            </div>
            <div class="dialog-foot">
                <button type="button" class="btn" on:click=move |_| on_close.run(())>"Annuler"</button>
                <button type="button" class="btn btn-primary" on:click=save data-testid="framing-save">"Appliquer"</button>
            </div>
        </Modal>
    }
}
