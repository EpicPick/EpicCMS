//! Left pane of the visual editor: page structure, or the library of blocks to drag onto
//! the page. The preview is a cross-origin iframe, where native drag and drop does not
//! work: pointer positions are sent to the page, which shows where the block will land.
use super::model::Model;
use super::saved::{describe, mode_icon};
use crate::state::state;
use crate::ui::{Icon, Loading};
use epiccms_domain::saved::SYNCED;
use epiccms_domain::schema::ComponentKind;
use epiccms_shared_contracts::preview::MessageType;
use epiccms_shared_contracts::{ComponentDto, SavedBlockDto};
use leptos::prelude::*;
use serde_json::{Value, json};

/// Pointer travel that turns a press into a drag, in pixels.
const THRESHOLD: f64 = 6.0;

#[component]
pub fn LeftPane(model: Model) -> impl IntoView {
    let library = RwSignal::new(false);
    view! {
        <div class="left-tabs" role="tablist" aria-label="Panneau de gauche">
            {[(false, "Structure", "tab-structure"), (true, "Blocs", "tab-library")].into_iter().map(|(v, label, id)| view! {
                <button role="tab" data-testid=id aria-selected=move || (library.get() == v).to_string() on:click=move |_| library.set(v)>{label}</button>
            }).collect::<Vec<_>>()}
        </div>
        <div class="left-panel" role="tabpanel">
            {move || if library.get() { view! { <Palette model/> }.into_any() } else { view! { <super::tree::BlockTree model/> }.into_any() }}
        </div>
    }
}

#[derive(Clone)]
struct Press {
    label: String,
    blocks: Vec<Value>,
    x: f64,
    y: f64,
    active: bool,
}

/// Position inside the page, or None outside the preview.
fn in_page(model: &Model, x: f64, y: f64) -> Option<(f64, f64)> {
    let frame = model.iframe.get_untracked()?;
    let r = frame.get_bounding_client_rect();
    if r.width() < 1.0 || x < r.left() || x > r.right() || y < r.top() || y > r.bottom() {
        return None;
    }
    // the frame can be scaled to fit the pane
    let sx = f64::from(frame.client_width()) / r.width();
    let sy = f64::from(frame.client_height()) / r.height();
    Some(((x - r.left()) * sx, (y - r.top()) * sy))
}

#[component]
fn Palette(model: Model) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let press = StoredValue::new(None::<Press>);
    let dragged = StoredValue::new(false);
    let ghost = RwSignal::new(None::<(String, f64, f64)>);
    let can_write = model.can("content:write");

    let stop = move |drop: bool| {
        let was_active = press.with_value(|p| p.as_ref().is_some_and(|p| p.active));
        press.set_value(None);
        ghost.set(None);
        if was_active {
            model.dragging.set(false);
            model.post(MessageType::DragEnd, json!({ "drop": drop }));
        }
    };
    let moved = window_event_listener(leptos::ev::pointermove, move |ev| {
        let Some(mut p) = press.get_value() else {
            return;
        };
        let (x, y) = (f64::from(ev.client_x()), f64::from(ev.client_y()));
        if !p.active {
            if (x - p.x).hypot(y - p.y) < THRESHOLD {
                return;
            }
            dragged.set_value(true);
            if !model.preview.with_value(|l| l.ready && l.editing) {
                press.set_value(None);
                state().error(
                    "Le glisser-déposer n’est pas disponible dans cet aperçu : mettez à jour le script d’aperçu du site. Un clic ajoute le bloc à la page.",
                );
                return;
            }
            p.active = true;
            model.dragging.set(true);
            model.drag_library(&p.label, p.blocks.clone());
            press.set_value(Some(p.clone()));
        }
        ev.prevent_default();
        let at = in_page(&model, x, y);
        // over the page, the page draws the label itself
        ghost.set(at.is_none().then(|| (p.label.clone(), x, y)));
        model.post(
            MessageType::DragMove,
            json!({"x": at.map(|p| p.0), "y": at.map(|p| p.1)}),
        );
    });
    let released = window_event_listener(leptos::ev::pointerup, move |ev| {
        let at = in_page(&model, f64::from(ev.client_x()), f64::from(ev.client_y()));
        stop(at.is_some());
    });
    let cancelled = window_event_listener(leptos::ev::pointercancel, move |_| stop(false));
    let escape = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            stop(false);
        }
    });
    on_cleanup(move || {
        moved.remove();
        released.remove();
        cancelled.remove();
        escape.remove();
        model.dragging.set(false);
    });

    let grab = move |ev: leptos::ev::PointerEvent, label: String, blocks: Vec<Value>| {
        dragged.set_value(false);
        if ev.button() == 0 && can_write {
            press.set_value(Some(Press {
                label,
                blocks,
                x: f64::from(ev.client_x()),
                y: f64::from(ev.client_y()),
                active: false,
            }));
        }
    };
    let add = move |blocks: Vec<Value>| {
        if dragged.get_value() {
            dragged.set_value(false);
            return;
        }
        if let Some(target) = model.insertion_point() {
            model.insert(blocks, target);
        }
    };

    let saved_item = move |s: SavedBlockDto| {
        let blocks = model.library_blocks(&s);
        let (b1, b2) = (blocks.clone(), blocks);
        let (name, label) = (s.name.clone(), s.name.clone());
        let entry = s.clone();
        view! {
            <div class="pal-row" style:display=move || if crate::library::text_matches(&name, &query.get()) { "" } else { "none" }>
                <button type="button" class="pal-item" data-saved=s.name.clone() disabled=!can_write
                    on:pointerdown=move |ev| grab(ev, label.clone(), b1.clone()) on:click=move |_| add(b2.clone())>
                    <span class="grip" aria-hidden="true">"⋮⋮"</span><Icon name=mode_icon(s.mode) class="nav-icon"/>
                    <span class="col grow" style="gap:0;min-width:0"><strong class="truncate">{s.name.clone()}</strong>
                        <span class="xs muted truncate">{describe(&model, &s)}</span></span>
                </button>
                {(can_write && model.can("content:destructive")).then(|| view! { <super::saved::DeleteSaved model entry/> })}
            </div>
        }
    };
    let component_item = move |c: ComponentDto| {
        let blocks = vec![json!({"component": c.key, "fields": {}})];
        let (b1, b2) = (blocks.clone(), blocks);
        let label = c.name.clone();
        let comp = c.clone();
        view! {
            <button type="button" class="pal-item" data-library=c.key.clone() title=c.description.clone() disabled=!can_write
                style:display=move || if crate::library::matches(&comp, &query.get()) { "" } else { "none" }
                on:pointerdown=move |ev| grab(ev, label.clone(), b1.clone()) on:click=move |_| add(b2.clone())>
                <span class="grip" aria-hidden="true">"⋮⋮"</span><crate::library::BlockIcon name=c.icon.clone()/><span class="truncate">{c.name.clone()}</span>
            </button>
        }
    };
    view! {
        <div class="pane-body" data-testid="library">
            <div class="search block-search"><Icon name="search" class="nav-icon"/>
                <input class="input" placeholder="Rechercher un bloc" aria-label="Rechercher dans la bibliothèque" prop:value=move || query.get() on:input=move |ev| query.set(event_target_value(&ev))/></div>
            <p class="help">"Glissez un bloc dans la page, ou cliquez pour l’ajouter après la sélection."</p>
            <h4 class="block-field-label">"Mes blocs"</h4>
            <div class="pal-list" data-testid="my-blocks">
                {move || {
                    let list = model.saved.get();
                    if list.is_empty() {
                        view! { <p class="help">"Sélectionnez un bloc de la page, puis « Enregistrer ce bloc » pour le retrouver ici."</p> }.into_any()
                    } else {
                        list.into_iter().map(saved_item).collect::<Vec<_>>().into_any()
                    }
                }}
            </div>
            {move || {
                model.live_blocks.track();
                if model.doc.with(Option::is_none) { return view! { <Loading/> }.into_any(); }
                // blocks that only live inside another one are added from their parent
                let sections = model.sections_field().and_then(|field| {
                    let (key, version) = untrack(|| model.component_of(None))?;
                    match model.schema_of(&key, version)?.field(&field)?.kind.clone() {
                        epiccms_domain::schema::FieldKind::Blocks { allow, .. } => Some(allow),
                        _ => None,
                    }
                }).unwrap_or_default();
                let options: Vec<ComponentDto> = model.components.with(|cs| cs.iter()
                    .filter(|c| c.kind == ComponentKind::Nested.as_str() && c.key != SYNCED && c.key != epiccms_domain::experiment::EXPERIMENT
                        && (sections.is_empty() || sections.contains(&c.key)) && model.supports(&c.key, c.latest_version))
                    .cloned().collect());
                crate::library::group(&options).into_iter().map(|(folder, list)| view! {
                    <section>
                        <h4 class="block-field-label">{folder}</h4>
                        <div class="pal-list">{list.into_iter().map(component_item).collect::<Vec<_>>()}</div>
                    </section>
                }).collect::<Vec<_>>().into_any()
            }}
        </div>
        {move || ghost.get().map(|(label, x, y)| view! {
            <div class="pal-ghost" style:left=format!("{}px", x + 14.0) style:top=format!("{}px", y + 14.0)>{label}</div>
        })}
    }
}
