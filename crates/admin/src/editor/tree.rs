//! Block tree: selection, search, drag & drop with drop indicators, keyboard alternative
//! (Alt+↑/↓ move, Ctrl+D duplicate, Suppr delete), add / duplicate / delete with confirmation.
use super::model::Model;
use crate::ui::{Confirm, Icon, Modal, type_initials};
use epiccms_domain::ops::{NewBlock, Operation};
use epiccms_domain::schema::{ComponentKind, FieldKind};
use epiccms_shared_contracts::ComponentDto;
use leptos::prelude::*;
use serde_json::Value;
use uuid::Uuid;

type AddTarget = (Option<Uuid>, String, Option<usize>);

#[derive(Clone, Copy)]
pub struct TreeUi {
    pub dragged: RwSignal<Option<Uuid>>,
    pub drop: RwSignal<Option<(Uuid, bool)>>,
    pub confirm_delete: RwSignal<Option<Uuid>>,
    pub add_target: RwSignal<Option<AddTarget>>,
    pub filter: RwSignal<String>,
}

/// Blocks fields of a component instance: (field key, label, allowed components).
fn blocks_fields(model: &Model, id: Option<Uuid>) -> Vec<(String, String, Vec<String>)> {
    let Some((key, version)) = model.component_of(id) else {
        return vec![];
    };
    let Some(schema) = model.schema_of(&key, version) else {
        return vec![];
    };
    schema
        .fields
        .iter()
        .filter_map(|f| match &f.kind {
            FieldKind::Blocks { allow, .. } => Some((
                f.key.clone(),
                f.label.clone().unwrap_or_else(|| f.key.clone()),
                allow.clone(),
            )),
            _ => None,
        })
        .collect()
}

fn allowed_in(model: &Model, parent: Option<Uuid>, field: &str) -> Vec<String> {
    blocks_fields(model, parent)
        .into_iter()
        .find(|(k, _, _)| k == field)
        .map(|(_, _, a)| a)
        .unwrap_or_default()
}

pub fn move_by(model: &Model, id: Uuid, delta: i32) {
    if let Some((parent, field, index, len)) = model.position(id) {
        let target = index as i32 + delta;
        if target < 0 || target as usize >= len {
            return;
        }
        model.apply(vec![Operation::MoveBlock {
            block_id: id,
            parent_id: parent,
            field,
            index: Some(target as usize),
        }]);
        model.select(Some(id), true);
    }
}

pub fn duplicate(model: &Model, id: Uuid) {
    if let Some(created) = model.apply(vec![Operation::DuplicateBlock { block_id: id }])
        && let Some(new_id) = created.first()
    {
        model.select(Some(*new_id), true);
    }
}

#[component]
pub fn BlockTree(model: Model) -> impl IntoView {
    let ui = TreeUi {
        dragged: RwSignal::new(None),
        drop: RwSignal::new(None),
        confirm_delete: RwSignal::new(None),
        add_target: RwSignal::new(None),
        filter: RwSignal::new(String::new()),
    };
    let can_write = model.can("content:write");
    let add_default = move |_| {
        // insert after the selected block, or at the end of the first blocks field of the root
        let target = match model
            .selected
            .get_untracked()
            .and_then(|id| model.position(id))
        {
            Some((parent, field, index, _)) => (parent, field, Some(index + 1)),
            None => match blocks_fields(&model, None).first() {
                Some((f, _, _)) => (None, f.clone(), None),
                None => return,
            },
        };
        ui.add_target.set(Some(target));
    };
    view! {
        <div class="pane-head"><h3>"Structure"</h3><span class="spacer"></span>
            <button class="btn btn-sm btn-primary" data-testid="add-block" disabled=!can_write on:click=add_default>"＋ Bloc"</button></div>
        <div class="pane-body">
            <div class="search block-search"><Icon name="search" class="nav-icon"/>
                <input class="input" placeholder="Rechercher un bloc" aria-label="Rechercher un bloc" prop:value=move || ui.filter.get() on:input=move |ev| ui.filter.set(event_target_value(&ev))/></div>
            <div class="tree-row" class:active=move || model.selected.get().is_none() on:click=move |_| model.select(None, true) data-testid="root-node">
                <span class="ftype t-blocks">{move || model.doc.with(|d| d.as_ref().map(|d| type_initials(&d.component)).unwrap_or_default())}</span>
                <strong>{move || model.meta.with(|m| m.as_ref().map(|m| m.name.clone()).unwrap_or_default())}</strong>
                <span class="b-meta">"· page"</span>
            </div>
            {move || { model.doc.track(); render_fields(model, ui, None, 0) }}
        </div>
        <div class="pane-foot xs muted"><kbd>"Alt"</kbd>"+"<kbd>"↑"</kbd>"/"<kbd>"↓"</kbd>" déplacer · "<kbd>"Suppr"</kbd>" supprimer · "<kbd>"Ctrl"</kbd>"+"<kbd>"D"</kbd>" dupliquer"</div>
        {move || ui.confirm_delete.get().map(|id| {
            let label = model.block(id).map(|b| model.component_name(b.get("component").and_then(Value::as_str).unwrap_or(""))).unwrap_or_default();
            view! { <Confirm title="Supprimer le bloc ?" message=format!("Le bloc « {label} » et son contenu seront retirés du brouillon. Les versions publiées ne sont pas affectées.")
                confirm_label="Supprimer"
                on_confirm=Callback::new(move |_| { model.apply(vec![Operation::RemoveBlock { block_id: id }]); ui.confirm_delete.set(None); model.select(None, true); })
                on_cancel=Callback::new(move |_| ui.confirm_delete.set(None))/> }
        })}
        {move || ui.add_target.get().map(|(parent, field, index)| view! { <AddBlockDialog model ui parent field index/> })}
    }
}

fn render_fields(model: Model, ui: TreeUi, parent: Option<Uuid>, depth: usize) -> AnyView {
    let fields = blocks_fields(&model, parent);
    let values = model.fields_of(parent);
    let can_write = model.can("content:write");
    view! {
        <div>
        {fields.into_iter().map(|(key, label, _)| {
            let items: Vec<Value> = values.get(&key).and_then(Value::as_array).cloned().unwrap_or_default();
            let count = items.len();
            let key2 = key.clone();
            let key3 = key.clone();
            view! {
                <div class="block-field-label" style=format!("padding-left:{}px", 8 + depth * 4)>{label}<span class="spacer"></span>
                    <span>{format!("{count} bloc{}", if count > 1 { "s" } else { "" })}</span>
                    <button class="btn btn-ghost btn-icon btn-sm" title="Ajouter un bloc ici" aria-label=format!("Ajouter un bloc dans {key2}") disabled=!can_write on:click=move |_| ui.add_target.set(Some((parent, key3.clone(), None)))>"+"</button>
                </div>
                <ul class="blocks" role="tree"
                    on:dragover=move |ev: leptos::ev::DragEvent| { if count == 0 { ev.prevent_default(); } }
                    on:drop={ let key = key.clone(); move |ev: leptos::ev::DragEvent| {
                        if count == 0 { ev.prevent_default(); drop_into(&model, ui, parent, &key, 0); }
                    }}>
                    {items.into_iter().map(|b| render_block(model, ui, b, depth)).collect::<Vec<_>>()}
                    {(count == 0).then(|| view! { <li class="xs faint" style="padding:6px 10px;border:1px dashed var(--ec-border);border-radius:6px">"Déposez un bloc ici"</li> })}
                </ul>
            }
        }).collect::<Vec<_>>()}
        </div>
    }
    .into_any()
}

fn drop_into(model: &Model, ui: TreeUi, parent: Option<Uuid>, field: &str, index: usize) {
    let Some(dragged) = ui.dragged.get_untracked() else {
        return;
    };
    ui.dragged.set(None);
    ui.drop.set(None);
    let component = model
        .block(dragged)
        .and_then(|b| {
            b.get("component")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_default();
    let allowed = allowed_in(model, parent, field);
    if !allowed.is_empty() && !allowed.contains(&component) {
        crate::state::state().error(format!(
            "Le composant « {} » n'est pas autorisé ici.",
            model.component_name(&component)
        ));
        return;
    }
    if Some(dragged) == parent {
        return;
    }
    let mut target = index;
    if let Some((p, f, i, _)) = model.position(dragged)
        && p == parent
        && f == field
        && i < index
    {
        target -= 1;
    }
    model.apply(vec![Operation::MoveBlock {
        block_id: dragged,
        parent_id: parent,
        field: field.to_string(),
        index: Some(target),
    }]);
    model.select(Some(dragged), true);
}

fn render_block(model: Model, ui: TreeUi, b: Value, depth: usize) -> AnyView {
    let Some(id) = b
        .get("id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return ().into_any();
    };
    let component = b
        .get("component")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let name = model.component_name(&component);
    let label = model.block_label(&b);
    let filter_hit = {
        let name = name.clone();
        let label = label.clone();
        move || {
            let f = ui.filter.get().to_lowercase();
            f.is_empty() || name.to_lowercase().contains(&f) || label.to_lowercase().contains(&f)
        }
    };
    let can_write = model.can("content:write");
    let on_key = move |ev: leptos::ev::KeyboardEvent| {
        let key = ev.key();
        if ev.alt_key() && (key == "ArrowUp" || key == "ArrowDown") && can_write {
            ev.prevent_default();
            move_by(&model, id, if key == "ArrowUp" { -1 } else { 1 });
            focus_block(id);
        } else if (key == "Delete" || key == "Backspace") && can_write {
            ev.prevent_default();
            ui.confirm_delete.set(Some(id));
        } else if (ev.ctrl_key() || ev.meta_key()) && key.eq_ignore_ascii_case("d") && can_write {
            ev.prevent_default();
            duplicate(&model, id);
        } else if key == "Enter" || key == " " {
            ev.prevent_default();
            model.select(Some(id), true);
        }
    };
    view! {
        <li style:display=move || if filter_hit() { "" } else { "none" }>
            <div class="block-item" tabindex="0" role="treeitem" data-block-id=id.to_string() data-testid="block-item"
                aria-selected=move || (model.selected.get() == Some(id)).to_string()
                class:selected=move || model.selected.get() == Some(id)
                class:dragging=move || ui.dragged.get() == Some(id)
                class:drop-before=move || ui.drop.get() == Some((id, true))
                class:drop-after=move || ui.drop.get() == Some((id, false))
                draggable=if can_write { "true" } else { "false" }
                on:click=move |_| model.select(Some(id), true)
                on:keydown=on_key
                on:mouseenter=move |_| model.post(epiccms_shared_contracts::preview::MessageType::HighlightBlock, serde_json::json!({"blockId": id}))
                on:mouseleave=move |_| model.post(epiccms_shared_contracts::preview::MessageType::HighlightBlock, serde_json::json!({"blockId": null}))
                on:dragstart=move |ev: leptos::ev::DragEvent| {
                    ui.dragged.set(Some(id));
                    if let Some(dt) = ev.data_transfer() { let _ = dt.set_data("text/plain", &id.to_string()); dt.set_effect_allowed("move"); }
                }
                on:dragend=move |_| { ui.dragged.set(None); ui.drop.set(None); }
                on:dragover=move |ev: leptos::ev::DragEvent| {
                    if ui.dragged.get_untracked().is_none() || ui.dragged.get_untracked() == Some(id) { return; }
                    ev.prevent_default();
                    let el = event_target::<web_sys::Element>(&ev);
                    let item = el.closest(".block-item").ok().flatten().unwrap_or(el);
                    let r = item.get_bounding_client_rect();
                    let before = (ev.client_y() as f64) < r.top() + r.height() / 2.0;
                    ui.drop.set(Some((id, before)));
                }
                on:drop=move |ev: leptos::ev::DragEvent| {
                    ev.prevent_default();
                    ev.stop_propagation();
                    let before = ui.drop.get_untracked().map(|(_, b)| b).unwrap_or(true);
                    if let Some((parent, field, index, _)) = model.position(id) {
                        drop_into(&model, ui, parent, &field, if before { index } else { index + 1 });
                    }
                }>
                <span class="grip" aria-hidden="true">"⋮⋮"</span>
                <span class="ftype">{type_initials(&component)}</span>
                <span class="col grow" style="gap:0;min-width:0"><span class="b-name truncate">{name.clone()}</span>
                    {(!label.is_empty()).then(|| view! { <span class="b-meta truncate">{label.clone()}</span> })}</span>
                <span class="b-actions">
                    <button class="btn btn-sm btn-ghost btn-icon" title="Monter (Alt+↑)" aria-label="Monter" disabled=!can_write on:click=move |ev| { ev.stop_propagation(); move_by(&model, id, -1); }><Icon name="up" class="nav-icon"/></button>
                    <button class="btn btn-sm btn-ghost btn-icon" title="Descendre (Alt+↓)" aria-label="Descendre" disabled=!can_write on:click=move |ev| { ev.stop_propagation(); move_by(&model, id, 1); }><Icon name="down" class="nav-icon"/></button>
                    <button class="btn btn-sm btn-ghost btn-icon" title="Dupliquer (Ctrl+D)" aria-label="Dupliquer" disabled=!can_write on:click=move |ev| { ev.stop_propagation(); duplicate(&model, id); }><Icon name="copy" class="nav-icon"/></button>
                    <button class="btn btn-sm btn-ghost btn-icon" title="Supprimer (Suppr)" aria-label="Supprimer" data-testid="delete-block" disabled=!can_write on:click=move |ev| { ev.stop_propagation(); ui.confirm_delete.set(Some(id)); }><Icon name="trash" class="nav-icon"/></button>
                </span>
            </div>
            {render_fields(model, ui, Some(id), depth + 1)}
        </li>
    }
    .into_any()
}

fn focus_block(id: Uuid) {
    let sel = format!("[data-block-id=\"{id}\"]");
    gloo_timers::callback::Timeout::new(30, move || {
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector(&sel).ok().flatten())
            && let Ok(h) = wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(el)
        {
            let _ = h.focus();
        }
    })
    .forget();
}

#[component]
fn AddBlockDialog(
    model: Model,
    ui: TreeUi,
    parent: Option<Uuid>,
    field: String,
    index: Option<usize>,
) -> impl IntoView {
    let allowed = allowed_in(&model, parent, &field);
    let query = RwSignal::new(String::new());
    let folder_filter = RwSignal::new(None::<String>);
    let focused = RwSignal::new(None::<String>);
    let mut options: Vec<ComponentDto> = model.components.with_untracked(|cs| {
        cs.iter()
            .filter(|c| {
                c.kind == ComponentKind::Nested.as_str()
                    && (allowed.is_empty() || allowed.contains(&c.key))
            })
            .cloned()
            .collect()
    });
    let before = options.len();
    options.retain(|c| model.supports(&c.key, c.latest_version));
    let hidden = before - options.len();
    let folders = crate::library::group(&options);
    let preview_origin = model.space.with_value(|s| {
        let origin = s
            .preview_url
            .as_deref()?
            .split('/')
            .take(3)
            .collect::<Vec<_>>()
            .join("/");
        s.preview_origins.contains(&origin).then_some(origin)
    });
    let close = Callback::new(move |_| ui.add_target.set(None));
    let field2 = field.clone();
    let add = move |key: String| {
        if !model.components.with_untracked(|cs| {
            cs.iter()
                .any(|c| c.key == key && model.supports(&key, c.latest_version))
        }) {
            return;
        }
        let op = Operation::AddBlock {
            parent_id: parent,
            field: field2.clone(),
            index,
            block: NewBlock {
                component: key,
                schema_version: None,
                fields: Default::default(),
                id: None,
            },
        };
        if let Some(created) = model.apply(vec![op])
            && let Some(id) = created.first()
        {
            model.select(Some(*id), true);
        }
        ui.add_target.set(None);
    };
    let total = options.len();
    let folder_names: Vec<(String, usize)> =
        folders.iter().map(|(f, l)| (f.clone(), l.len())).collect();
    view! {
        <Modal title="Ajouter un bloc" on_close=close wide=true>
            <div class="dialog-body block-picker" data-testid="block-picker">
                <nav class="bp-folders" aria-label="Dossiers de blocs">
                    <button type="button" aria-pressed=move || folder_filter.get().is_none().to_string() on:click=move |_| folder_filter.set(None)>
                        "Tous"<span class="tag">{total}</span></button>
                    {folder_names.into_iter().map(|(name, n)| { let n1 = name.clone(); let n2 = name.clone(); view! {
                        <button type="button" data-folder=name.clone() aria-pressed=move || (folder_filter.get().as_deref() == Some(n1.as_str())).to_string()
                            on:click=move |_| folder_filter.set(Some(n2.clone()))>{name.clone()}<span class="tag">{n}</span></button>
                    }}).collect::<Vec<_>>()}
                </nav>
                <div class="bp-main">
                    {(hidden>0).then(||view!{<span class="help">{format!("{hidden} bloc(s) masqué(s) : absents ou incompatibles avec le site.")}</span>})}
                    <div class="search"><Icon name="search" class="nav-icon"/>
                        <input class="input" placeholder="Rechercher : tarifs, équipe, vidéo…" aria-label="Rechercher un bloc" autofocus prop:value=move || query.get() on:input=move |ev| query.set(event_target_value(&ev))/></div>
                    <div class="bp-scroll">
                        {folders.into_iter().map(|(name, list)| {
                            let n1 = name.clone();
                            let visible_list = list.clone();
                            view! {
                                <section class="bp-folder" style:display=move || {
                                    let q = query.get();
                                    let in_folder = folder_filter.get().is_none_or(|f| f == n1);
                                    if in_folder && visible_list.iter().any(|c| crate::library::matches(c, &q)) { "" } else { "none" }
                                }>
                                    <h4 class="block-field-label">{name.clone()}</h4>
                                    <div class="picker" role="listbox" aria-label=name.clone()>
                                        {list.into_iter().map(|c| {
                                            let key = c.key.clone();
                                            let k_focus = key.clone();
                                            let k_hover = key.clone();
                                            let comp = c.clone();
                                            let add = add.clone();
                                            view! {
                                                <button role="option" data-component=key.clone()
                                                    style:display=move || if crate::library::matches(&comp, &query.get()) { "" } else { "none" }
                                                    on:mouseenter=move |_| focused.set(Some(k_hover.clone()))
                                                    on:focus=move |_| focused.set(Some(k_focus.clone()))
                                                    on:click=move |_| add(key.clone())>
                                                    <div class="row"><crate::library::BlockIcon name=c.icon.clone()/><strong>{c.name.clone()}</strong></div>
                                                    <div class="xs muted" style="margin-top:4px">{c.description.clone().unwrap_or_else(|| c.tags.join(" · "))}</div>
                                                </button>
                                            }
                                        }).collect::<Vec<_>>()}
                                    </div>
                                </section>
                            }
                        }).collect::<Vec<_>>()}
                    </div>
                </div>
                <aside class="bp-preview" aria-label="Aperçu du bloc">
                    {move || match (focused.get(), preview_origin.clone()) {
                        (Some(key), Some(origin)) => view! {
                            <div class="help">"Aperçu rendu par le site"</div>
                            <epic-component-preview data-origin=origin data-key=key.clone()>
                                <p class="help">{format!("Pas d'exemple fourni par le site pour « {key} ».")}</p>
                            </epic-component-preview>
                        }.into_any(),
                        (Some(_), None) => view! { <p class="help">"Configurez l'URL d'aperçu de l'espace pour voir le rendu du site."</p> }.into_any(),
                        _ => view! { <p class="help">"Survolez un bloc pour voir son aperçu."</p> }.into_any(),
                    }}
                </aside>
            </div>
            <div class="dialog-foot"><button class="btn" on:click=move |_| close.run(())>"Annuler"</button></div>
        </Modal>
    }
}
