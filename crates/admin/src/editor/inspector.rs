//! Contextual inspector: dynamic forms generated from the component schema, with
//! immediate validation (domain rules), asset and content pickers, SEO and metadata.
use super::model::Model;
use crate::api;
use crate::state::state;
use crate::ui::{Icon, Modal, bytes, type_initials};
use epiccms_domain::schema::{FieldDef, FieldKind};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Map, Value, json};
use uuid::Uuid;

#[component]
pub fn Inspector(model: Model, #[prop(optional)] on_close: Option<Callback<()>>) -> impl IntoView {
    view! {
        {move || {
            model.reload_key.track();
            let sel = model.selected.get();
            // A keystroke changes the document, not the inspector's identity.
            // Remounting the browser editor here would discard selection and undo history.
            let (key, version) = untrack(|| model.component_of(sel)).unwrap_or_default();
            let special = [epiccms_domain::saved::SYNCED, epiccms_domain::experiment::EXPERIMENT].contains(&key.as_str());
            let schema = model.schema_of(&key, version);
            let title = if sel.is_none() { "Page".to_string() } else { model.component_name(&key) };
            view! {
                <div class="pane-head"><span class="ftype t-blocks">{type_initials(&key)}</span><h3>{title}</h3><span class="tag">{format!("v{version}")}</span>
                    <span class="spacer"></span>
                    {on_close.map(|c| view! { <button class="btn btn-sm btn-ghost btn-icon" aria-label="Fermer l'inspecteur" title="Fermer l'inspecteur" on:click=move |_| c.run(())><Icon name="close" class="nav-icon"/></button> })}
                </div>
                <div class="pane-body" style="padding:0" data-testid="inspector">
                    <div class="insp-section">
                        {if key == epiccms_domain::saved::SYNCED && let Some(id) = sel {
                            view! { <super::saved::SyncedPanel model id/> }.into_any()
                        } else if key == epiccms_domain::experiment::EXPERIMENT && let Some(id) = sel {
                            view! { <super::experiment::ExperimentPanel model id/> }.into_any()
                        } else { match schema {
                            None => view! { <p class="muted">"Schéma introuvable pour ce bloc."</p> }.into_any(),
                            Some(s) => {
                                let fields: Vec<FieldDef> = s.fields.iter().filter(|f| !matches!(f.kind, FieldKind::Blocks { .. })).cloned().collect();
                                let nested: Vec<FieldDef> = s.fields.iter().filter(|f| matches!(f.kind, FieldKind::Blocks { .. })).cloned().collect();
                                view! {
                                    {fields.into_iter().map(|f| top_field(model, sel, f)).collect::<Vec<_>>()}
                                    {nested.into_iter().map(|f| { let key = f.key.clone(); view! {
                                        <div class="field"><span class="label">{f.label.clone().unwrap_or(f.key.clone())}<span class="key">{f.key.clone()}</span></span>
                                            <span class="help">{move || {
                                                let n = model.fields_of(sel).get(&key).and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
                                                format!("{n} bloc(s) — géré dans la structure à gauche.")
                                            }}</span></div>
                                    }}).collect::<Vec<_>>()}
                                }.into_any()
                            }
                        }}}
                    </div>
                    {(!special).then_some(sel).flatten().filter(|id| model.in_test(*id) || model.position(*id).is_some_and(|p| p.0.is_none())).map(|id| view! {
                        <super::style::StyleSection model id/>
                        {if model.in_test(id) { view! { <div class="insp-section"><super::experiment::VariantSwitch model/></div> }.into_any() } else { view! { <super::experiment::TestSection model id/> }.into_any() }}
                    })}
                    {(model.assistant.with_untracked(|a| a.enabled) && model.can("content:write") && !special).then(|| view! { <super::assistant::AssistantPanel model block=sel/> })}
                    {sel.is_none().then(|| view! { <SeoSection model/> <MetaSection model/> })}
                    {(sel.is_none() && model.assistant.with_untracked(|a| a.enabled) && model.can("content:write")
                        && model.locale.get_untracked() != model.space.with_value(|s| s.default_locale.clone())).then(|| view! {
                        <div class="insp-section"><div class="insp-title"><h3>"Traduction"</h3></div><super::assistant::TranslateAssistant model/></div>
                    })}
                    {sel.map(|id| view! { <div class="insp-section"><div class="xs muted">"ID stable "<code>{id.to_string()}</code>{format!(" · schéma {key} v{version}")}</div></div> })}
                </div>
            }
        }}
    }
}

fn top_field(model: Model, block: Option<Uuid>, def: FieldDef) -> AnyView {
    let key = def.key.clone();
    let key_for_value = key.clone();
    let value = Signal::derive(move || model.fields_of(block).get(&key_for_value).cloned());
    let key_for_change = key.clone();
    let on_change = Callback::new(move |v: Value| model.set_field(block, &key_for_change, v));
    let pointer = format!("{}/{}", untrack(|| model.pointer(block)), key);
    field_editor(model, def, value, on_change, pointer)
}

fn issue_for(model: Model, pointer: String) -> impl Fn() -> Option<String> {
    move || {
        model.doc.track();
        model
            .issues()
            .into_iter()
            .find(|i| i.path == pointer || i.path.starts_with(&format!("{pointer}/")))
            .map(|i| i.message)
    }
}

/// Generic field editor. `on_change(Value::Null)` clears the field.
pub fn field_editor(
    model: Model,
    def: FieldDef,
    value: Signal<Option<Value>>,
    on_change: Callback<Value>,
    pointer: String,
) -> AnyView {
    let label = def.label.clone().unwrap_or_else(|| def.key.clone());
    let id = format!("f-{}", pointer.replace('/', "-"));
    let error = issue_for(model, pointer.clone());
    let error2 = issue_for(model, pointer.clone());
    let str_value = move || {
        value
            .get()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    };
    let set_str = move |s: String| {
        on_change.run(if s.is_empty() {
            Value::Null
        } else {
            Value::String(s)
        })
    };
    let readonly = !model.can("content:write");
    let input: AnyView = match def.kind.clone() {
        FieldKind::Text { max_length, .. } => view! {
            <input id=id.clone() class="input" readonly=readonly maxlength=max_length.map(|m| m.to_string()) aria-invalid=move || error2().is_some().to_string()
                prop:value=str_value on:input=move |ev| set_str(event_target_value(&ev))/>
            {max_length.map(|m| view! { <span class="help">{move || format!("{} / {m} caractères", str_value().chars().count())}</span> })}
        }.into_any(),
        FieldKind::Textarea { max_length, .. } => view! {
            <textarea id=id.clone() class="textarea" readonly=readonly maxlength=max_length.map(|m| m.to_string()) prop:value=str_value on:input=move |ev| set_str(event_target_value(&ev))></textarea>
        }.into_any(),
        FieldKind::Richtext { .. } => {
            let (label, id) = (label.clone(), id.clone());
            let invalid = Memo::new(move |_| error2().is_some());
            let shown = move || {
            model.rich_edits.track();
            let initial = value.get_untracked().unwrap_or_default().to_string();
            view! {
                <epic-richtext data-label=label.clone() data-id=id.clone() data-initial=initial
                    data-readonly=readonly.to_string() aria-invalid=move || invalid.get().to_string()
                    on:change=move |ev| {
                        if !readonly && let Ok(doc) = serde_json::from_str::<Value>(&event_target_value(&ev)) {
                            on_change.run(doc);
                        }
                    }
                ></epic-richtext>
            }.into_any()
            };
            view! { {shown} }.into_any()
        }
        FieldKind::Integer { min, max } => view! {
            <input id=id.clone() class="input" type="number" step="1" readonly=readonly min=min.map(|m| m.to_string()) max=max.map(|m| m.to_string())
                prop:value=move || value.get().map(|v| v.to_string()).unwrap_or_default()
                on:input=move |ev| { let s = event_target_value(&ev); on_change.run(s.parse::<i64>().map(Value::from).unwrap_or(Value::Null)); }/>
        }.into_any(),
        FieldKind::Decimal { .. } => view! {
            <input id=id.clone() class="input" type="number" step="any" readonly=readonly prop:value=move || value.get().map(|v| v.to_string()).unwrap_or_default()
                on:input=move |ev| { let s = event_target_value(&ev); on_change.run(s.parse::<f64>().ok().and_then(|f| serde_json::Number::from_f64(f).map(Value::Number)).unwrap_or(Value::Null)); }/>
        }.into_any(),
        FieldKind::Boolean {} => view! {
            <label class="check"><input id=id.clone() type="checkbox" disabled=readonly prop:checked=move || value.get().and_then(|v| v.as_bool()).unwrap_or(false)
                on:change=move |ev| on_change.run(Value::Bool(event_target_checked(&ev)))/>{"Activé"}</label>
        }.into_any(),
        FieldKind::Date {} => view! {
            <input id=id.clone() class="input" type="date" readonly=readonly prop:value=str_value on:input=move |ev| set_str(event_target_value(&ev))/>
        }.into_any(),
        FieldKind::Datetime {} => view! {
            <input id=id.clone() class="input" type="datetime-local" readonly=readonly
                prop:value=move || iso_to_local(&str_value())
                on:input=move |ev| { let s = event_target_value(&ev); on_change.run(if s.is_empty() { Value::Null } else { Value::String(local_to_iso(&s)) }); }/>
            <span class="help">"Heure locale, enregistrée en UTC."</span>
        }.into_any(),
        FieldKind::Select { options } if options.len() <= 3 => view! {
            <div class="segmented" role="radiogroup" aria-label=label.clone()>
                {options.into_iter().map(|o| { let o2 = o.clone(); let o3 = o.clone(); view! {
                    <button type="button" role="radio" disabled=readonly aria-pressed=move || (str_value() == o2).to_string() aria-checked=move || (value.get().and_then(|v| v.as_str().map(str::to_string)) == Some(o.clone())).to_string()
                        on:click=move |_| on_change.run(Value::String(o3.clone()))>{o3.clone()}</button>
                }}).collect::<Vec<_>>()}
            </div>
        }.into_any(),
        FieldKind::Select { options } => view! {
            <select id=id.clone() class="select" disabled=readonly prop:value=str_value on:change=move |ev| set_str(event_target_value(&ev))>
                <option value="">"—"</option>
                {options.into_iter().map(|o| view! { <option value=o.clone()>{o.clone()}</option> }).collect::<Vec<_>>()}
            </select>
        }.into_any(),
        FieldKind::Multiselect { options, .. } => view! {
            <div class="row-wrap">
                {options.into_iter().map(|o| { let o2 = o.clone(); let o3 = o.clone(); view! {
                    <label class="check"><input type="checkbox" disabled=readonly prop:checked=move || value.get().and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().any(|x| x.as_str() == Some(&o2))
                        on:change=move |ev| {
                            let mut list: Vec<Value> = value.get_untracked().and_then(|v| v.as_array().cloned()).unwrap_or_default();
                            list.retain(|x| x.as_str() != Some(&o3));
                            if event_target_checked(&ev) { list.push(Value::String(o3.clone())); }
                            on_change.run(if list.is_empty() { Value::Null } else { Value::Array(list) });
                        }/>{o.clone()}</label>
                }}).collect::<Vec<_>>()}
            </div>
        }.into_any(),
        FieldKind::Color {} => view! {
            <div class="row"><input type="color" class="input-color" disabled=readonly prop:value=move || { let s = str_value(); if s.len() == 7 { s } else { "#000000".into() } } on:input=move |ev| set_str(event_target_value(&ev))/>
                <input id=id.clone() class="input mono" readonly=readonly placeholder="#rrggbb" prop:value=str_value on:input=move |ev| set_str(event_target_value(&ev))/></div>
        }.into_any(),
        FieldKind::Asset { accept } => asset_field(model, value, on_change, accept, readonly),
        FieldKind::Assets { accept, .. } => assets_field(model, value, on_change, accept, readonly),
        FieldKind::Link {} => link_field(model, value, on_change, readonly),
        FieldKind::Product {} => commerce_field(model, value, on_change, readonly, false),
        FieldKind::Category {} => commerce_field(model, value, on_change, readonly, true),
        FieldKind::Relation { to } => relation_field(model, value, on_change, to, false, readonly),
        FieldKind::Relations { to, .. } => relation_field(model, value, on_change, to, true, readonly),
        FieldKind::Object { fields } => {
            view! {
                <div class="nested-box">
                    {fields.into_iter().map(|sub| {
                        let k = sub.key.clone();
                        let k2 = k.clone();
                        let sub_value = Signal::derive(move || value.get().and_then(|v| v.get(&k).cloned()));
                        let sub_change = Callback::new(move |nv: Value| {
                            let mut obj: Map<String, Value> = value.get_untracked().and_then(|v| v.as_object().cloned()).unwrap_or_default();
                            if nv.is_null() { obj.remove(&k2); } else { obj.insert(k2.clone(), nv); }
                            on_change.run(if obj.is_empty() { Value::Null } else { Value::Object(obj) });
                        });
                        let p = format!("{pointer}/{}", sub.key);
                        field_editor(model, sub, sub_value, sub_change, p)
                    }).collect::<Vec<_>>()}
                </div>
            }.into_any()
        }
        FieldKind::Custom { url, settings } => view! {
            <super::custom::CustomField model value on_change url settings key=def.key.clone() label=label.clone() readonly/>
        }.into_any(),
        FieldKind::Blocks { .. } => view! { <span class="help">"Géré dans la structure."</span> }.into_any(),
    };
    view! {
        <div class="field" data-field=def.key.clone()>
            <label class="label" for=id>{label}{def.required.then(|| view! { <span class="req">"*"</span> })}<span class="key">{def.key.clone()}</span></label>
            {input}
            {def.description.clone().map(|d| view! { <span class="help">{d}</span> })}
            {move || error().map(|e| view! { <span class="error-text" role="alert">{e}</span> })}
        </div>
    }
    .into_any()
}

pub(super) fn iso_to_local(iso: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_str(iso));
    if d.get_time().is_nan() {
        return String::new();
    }
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes()
    )
}

fn local_to_iso(local: &str) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_str(local));
    d.to_iso_string().as_string().unwrap_or_default()
}

fn asset_thumb(model: Model, id: &str) -> String {
    format!("/api/v1/spaces/{}/assets/{id}/content", model.slug())
}

fn asset_field(
    model: Model,
    value: Signal<Option<Value>>,
    on_change: Callback<Value>,
    accept: Vec<String>,
    readonly: bool,
) -> AnyView {
    let open = RwSignal::new(false);
    let framing = RwSignal::new(false);
    let current = move || {
        value
            .get()
            .and_then(|v| v.get("assetId").and_then(Value::as_str).map(str::to_string))
    };
    view! {
        <div class="asset-pick">
            {move || match current() {
                Some(id) => view! { <img src=asset_thumb(model, &id) alt=""/><span class="grow small mono truncate">{id[..8].to_string()}"…"</span> }.into_any(),
                None => view! { <span class="asset-thumb-sm"></span><span class="grow small muted">"Aucun média"</span> }.into_any(),
            }}
            <button type="button" class="btn btn-sm" disabled=readonly on:click=move |_| open.set(true) data-testid="pick-asset">{move || if current().is_some() { "Changer" } else { "Choisir" }}</button>
            {move || (current().is_some() && !readonly).then(|| view! { <button type="button" class="btn btn-sm" on:click=move |_| framing.set(true) data-testid="frame-asset">"Cadrer"</button> })}
            {move || current().is_some().then(|| view! { <button type="button" class="btn btn-sm btn-ghost" disabled=readonly on:click=move |_| on_change.run(Value::Null)>"Retirer"</button> })}
        </div>
        {move || open.get().then(|| { let accept = accept.clone(); view! {
            <AssetPicker model accept on_pick=Callback::new(move |id: Uuid| {
                let mut next = json!({"assetId": id});
                // the format belongs to the place in the page, the focal point to the image
                if let Some(ratio) = value.get_untracked().and_then(|v| v.get("ratio").cloned()) { next["ratio"] = ratio; }
                on_change.run(next); open.set(false);
            }) on_close=Callback::new(move |_| open.set(false))/>
        }})}
        {move || framing.get().then(|| value.get_untracked()).flatten().map(|v| view! {
            <crate::framing::FramingDialog slug=model.slug() value=v on_close=Callback::new(move |_| framing.set(false))
                on_save=Callback::new(move |v: Value| { framing.set(false); on_change.run(v); })/>
        })}
    }
    .into_any()
}

fn assets_field(
    model: Model,
    value: Signal<Option<Value>>,
    on_change: Callback<Value>,
    accept: Vec<String>,
    readonly: bool,
) -> AnyView {
    let open = RwSignal::new(false);
    let framing = RwSignal::new(None::<usize>);
    let list = move || {
        value
            .get()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    };
    view! {
        <div class="row-wrap">
            {move || list().into_iter().enumerate().map(|(i, v)| { let id = v.get("assetId").and_then(Value::as_str).unwrap_or("").to_string(); view! {
                <span class="asset-pick"><img src=asset_thumb(model, &id) alt=""/>
                    {(!readonly).then(|| view! { <button type="button" class="btn btn-sm" on:click=move |_| framing.set(Some(i))>"Cadrer"</button> })}
                    <button type="button" class="btn btn-sm btn-ghost btn-icon" aria-label="Retirer" disabled=readonly on:click=move |_| {
                        let mut l = list(); l.remove(i); on_change.run(if l.is_empty() { Value::Null } else { Value::Array(l) });
                    }><Icon name="close" class="nav-icon"/></button></span>
            }}).collect::<Vec<_>>()}
            <button type="button" class="btn btn-sm" disabled=readonly on:click=move |_| open.set(true)>"＋ Ajouter"</button>
        </div>
        {move || open.get().then(|| { let accept = accept.clone(); view! {
            <AssetPicker model accept on_pick=Callback::new(move |id: Uuid| { let mut l = list(); l.push(json!({"assetId": id})); on_change.run(Value::Array(l)); open.set(false); }) on_close=Callback::new(move |_| open.set(false))/>
        }})}
        {move || framing.get().and_then(|i| untrack(list).into_iter().nth(i).map(|v| view! {
            <crate::framing::FramingDialog slug=model.slug() value=v on_close=Callback::new(move |_| framing.set(None))
                on_save=Callback::new(move |v: Value| {
                    framing.set(None);
                    let mut l = untrack(list);
                    if let Some(x) = l.get_mut(i) { *x = v; on_change.run(Value::Array(l)); }
                })/>
        }))}
    }
    .into_any()
}

#[component]
pub fn AssetPicker(
    model: Model,
    accept: Vec<String>,
    on_pick: Callback<Uuid>,
    on_close: Callback<()>,
) -> impl IntoView {
    let slug = model.slug();
    let mime = if accept.iter().all(|a| a.starts_with("image/")) && !accept.is_empty() {
        "&mime=image/".to_string()
    } else {
        String::new()
    };
    let reload = RwSignal::new(0);
    let q = RwSignal::new(String::new());
    let slug2 = slug.clone();
    let assets = LocalResource::new(move || {
        reload.track();
        let url = format!(
            "spaces/{slug2}/assets?limit=60{mime}&q={}",
            api::enc(&q.get())
        );
        async move {
            api::get::<Page<AssetDto>>(&url)
                .await
                .map(|p| p.data)
                .unwrap_or_default()
        }
    });
    let uploading = RwSignal::new(false);
    let on_file = move |ev: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file) = input.files().and_then(|f| f.get(0)) else {
            return;
        };
        uploading.set(true);
        let slug = slug.clone();
        spawn_local(async move {
            match super::super::pages::media::upload_file(&slug, &file).await {
                Ok(a) => {
                    uploading.set(false);
                    on_pick.run(a.id);
                }
                Err(e) => {
                    uploading.set(false);
                    state().error(e);
                    reload.update(|n| *n += 1);
                }
            }
        });
    };
    view! {
        <Modal title="Choisir un média" on_close=on_close wide=true>
            <div class="dialog-body">
                <div class="row" style="margin-bottom:12px">
                    <div class="search grow"><Icon name="search" class="nav-icon"/><input class="input" placeholder="Rechercher" prop:value=move || q.get() on:input=move |ev| q.set(event_target_value(&ev))/></div>
                    <label class="btn btn-primary">{move || if uploading.get() { "Téléversement…" } else { "⇪ Téléverser" }}
                        <input type="file" class="sr-only" accept="image/jpeg,image/png,image/webp,image/gif,image/avif,application/pdf" on:change=on_file data-testid="picker-upload"/></label>
                </div>
                <Suspense fallback=|| view! { <crate::ui::Loading/> }>
                    {move || assets.get().map(|list| if list.is_empty() { view! { <crate::ui::Empty title="Aucun média" text="Téléversez un premier fichier."/> }.into_any() } else { view! {
                        <div class="media-grid" style="padding:0">
                            {list.into_iter().map(|a| { let id = a.id; let url = a.url.clone(); view! {
                                <button class="media-card" on:click=move |_| on_pick.run(id) data-testid="picker-asset">
                                    <div class="media-thumb">{if a.mime.as_deref().is_some_and(|m| m.starts_with("image/")) { view! { <img src=url.clone() alt=""/> }.into_any() } else { view! { <span class="tag">"PDF"</span> }.into_any() }}</div>
                                    <div class="media-meta"><div class="small truncate"><strong>{a.filename.clone()}</strong></div><div class="xs muted">{bytes(a.size)}</div></div>
                                </button>
                            }}).collect::<Vec<_>>()}
                        </div>
                    }.into_any() })}
                </Suspense>
            </div>
        </Modal>
    }
}

fn link_field(
    model: Model,
    value: Signal<Option<Value>>,
    on_change: Callback<Value>,
    readonly: bool,
) -> AnyView {
    let get = move |k: &str| {
        value
            .get()
            .and_then(|v| v.get(k).and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default()
    };
    let kind = move || {
        let k = get("kind");
        if k.is_empty() { "url".to_string() } else { k }
    };
    let update = move |k: &str, v: Value| {
        let mut obj: Map<String, Value> = value
            .get_untracked()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        if !obj.contains_key("kind") {
            obj.insert("kind".into(), json!("url"));
        }
        if v.is_null() || v.as_str() == Some("") {
            obj.remove(k);
        } else {
            obj.insert(k.into(), v);
        }
        if k == "kind" {
            obj.remove("url");
            obj.remove("contentId");
        }
        let empty = !obj.contains_key("url")
            && !obj.contains_key("contentId")
            && !obj.contains_key("label");
        on_change.run(if empty && k != "kind" {
            Value::Null
        } else {
            Value::Object(obj)
        });
    };
    let picking = RwSignal::new(false);
    view! {
        <div class="nested-box col">
            <div class="segmented"><button type="button" disabled=readonly aria-pressed=move || (kind() == "url").to_string() on:click=move |_| update("kind", json!("url"))>"URL"</button>
                <button type="button" disabled=readonly aria-pressed=move || (kind() == "content").to_string() on:click=move |_| update("kind", json!("content"))>"Contenu interne"</button></div>
            {move || if kind() == "url" { view! {
                <input class="input mono" readonly=readonly placeholder="https://… ou /chemin" prop:value=move || get("url") on:input=move |ev| update("url", json!(event_target_value(&ev)))/>
            }.into_any() } else { view! {
                <div class="row"><span class="grow small mono truncate">{move || { let c = get("contentId"); if c.is_empty() { "Aucun contenu".into() } else { c } }}</span>
                    <button type="button" class="btn btn-sm" disabled=readonly on:click=move |_| picking.set(true)>"Choisir"</button></div>
            }.into_any() }}
            <input class="input" readonly=readonly placeholder="Libellé" prop:value=move || get("label") on:input=move |ev| update("label", json!(event_target_value(&ev)))/>
        </div>
        {move || picking.get().then(|| view! { <ContentPicker model types=vec![] on_pick=Callback::new(move |id: Uuid| { update("contentId", json!(id)); picking.set(false); }) on_close=Callback::new(move |_| picking.set(false))/> })}
    }
    .into_any()
}

fn relation_field(
    model: Model,
    value: Signal<Option<Value>>,
    on_change: Callback<Value>,
    to: Vec<String>,
    many: bool,
    readonly: bool,
) -> AnyView {
    let picking = RwSignal::new(false);
    let ids = move || -> Vec<String> {
        match value.get() {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| {
                    v.get("contentId")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect(),
            Some(v) => v
                .get("contentId")
                .and_then(Value::as_str)
                .map(|s| vec![s.to_string()])
                .unwrap_or_default(),
            None => vec![],
        }
    };
    view! {
        <div class="col">
            {move || ids().into_iter().map(|id| { let id2 = id.clone(); view! {
                <div class="row nested-box"><span class="grow small mono truncate">{id.clone()}</span>
                    <button type="button" class="btn btn-sm btn-ghost btn-icon" aria-label="Retirer" disabled=readonly on:click=move |_| {
                        let rest: Vec<Value> = ids().into_iter().filter(|x| x != &id2).map(|x| json!({"contentId": x})).collect();
                        on_change.run(if !many || rest.is_empty() { if many && !rest.is_empty() { Value::Array(rest) } else { Value::Null } } else { Value::Array(rest) });
                    }><Icon name="close" class="nav-icon"/></button></div>
            }}).collect::<Vec<_>>()}
            <button type="button" class="btn btn-sm" disabled=readonly on:click=move |_| picking.set(true)>{if many { "＋ Ajouter un contenu" } else { "Choisir un contenu" }}</button>
        </div>
        {move || picking.get().then(|| { let to = to.clone(); view! {
            <ContentPicker model types=to on_pick=Callback::new(move |id: Uuid| {
                if many { let mut l: Vec<Value> = ids().into_iter().map(|x| json!({"contentId": x})).collect(); l.push(json!({"contentId": id})); on_change.run(Value::Array(l)); }
                else { on_change.run(json!({"contentId": id})); }
                picking.set(false);
            }) on_close=Callback::new(move |_| picking.set(false))/>
        }})}
    }
    .into_any()
}

/// Only the reference is stored; merchandising details stay in the picker.
fn commerce_field(
    model: Model,
    value: Signal<Option<Value>>,
    on_change: Callback<Value>,
    readonly: bool,
    category: bool,
) -> AnyView {
    let title = if category {
        "Choisir une catégorie"
    } else {
        "Choisir un produit"
    };
    let picking = RwSignal::new(false);
    let label = move || {
        value.get().and_then(|v| {
            let id = v.get("id").and_then(Value::as_str)?.to_string();
            let name = v
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some((name, id))
        })
    };
    view! {
        <div class="col" data-testid=if category {"category-field"} else {"product-field"}>
            {move || label().map(|(name, id)| view! {
                <div class="row nested-box"><span class="grow"><strong>{name}</strong><div class="xs muted mono truncate">{id}</div></span>
                    <button type="button" class="btn btn-sm btn-ghost btn-icon" aria-label=if category {"Retirer la catégorie"} else {"Retirer le produit"} disabled=readonly on:click=move |_| on_change.run(Value::Null)><Icon name="close" class="nav-icon"/></button></div>
            })}
            <button type="button" class="btn btn-sm" disabled=readonly on:click=move |_| picking.set(true)>{move || match (label().is_some(),category) { (true,true)=> "Changer de catégorie", (true,false)=>"Changer de produit", _=>title }}</button>
        </div>
        {move || picking.get().then(|| view! {
            <CommercePicker model category title on_pick=Callback::new(move |reference| {
                on_change.run(reference);
                picking.set(false);
            }) on_close=Callback::new(move |_| picking.set(false))/>
        })}
    }
    .into_any()
}

#[component]
fn CommercePicker(
    model: Model,
    category: bool,
    title: &'static str,
    on_pick: Callback<Value>,
    on_close: Callback<()>,
) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let slug = model.slug();
    let results = LocalResource::new(move || {
        let endpoint = if category { "categories" } else { "products" };
        let url = format!(
            "spaces/{slug}/commerce/{endpoint}?limit=24&q={}",
            api::enc(&q.get())
        );
        async move {
            if category {
                api::get::<Vec<CommerceCategoryDto>>(&url)
                    .await
                    .map(|list| {
                        list.into_iter()
                            .map(|c| {
                                (
                                    json!({"provider":c.provider,"id":c.id,"label":c.name}),
                                    c.name,
                                    c.path,
                                    None,
                                )
                            })
                            .collect::<Vec<_>>()
                    })
            } else {
                api::get::<Vec<CommerceProductDto>>(&url).await.map(|list| {
                    list.into_iter()
                        .map(|p| {
                            let details = [
                                p.product_number,
                                p.price.map(|v| format!("Prix : {v:.2}")),
                                if p.available {
                                    p.stock.map(|n| format!("Stock : {n}"))
                                } else {
                                    Some("Indisponible".into())
                                },
                                (p.variants > 1).then(|| format!("{} déclinaisons", p.variants)),
                            ]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" · ");
                            (
                                json!({"provider":p.provider,"id":p.id,"label":p.name}),
                                p.name,
                                details,
                                p.image_url,
                            )
                        })
                        .collect()
                })
            }
        }
    });
    view! {
        <Modal title=title on_close=on_close>
            <div class="dialog-body">
                <div class="search" style="margin-bottom:12px"><Icon name="search" class="nav-icon"/><input class="input" placeholder="Rechercher dans la boutique" autofocus prop:value=move || q.get() on:input=move |ev| q.set(event_target_value(&ev))/></div>
                {move || match results.get() {
                    None => view! { <p class="muted small">"Recherche dans la boutique…"</p> }.into_any(),
                    Some(r) => match r {
                    Err(e) if e.status == 404 => view! { <div class="banner">"Aucune boutique connectée : Paramètres → Boutique."</div> }.into_any(),
                    Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
                    Ok(list) if list.is_empty() => view! { <p class="muted small">"Aucun résultat."</p> }.into_any(),
                    Ok(list) => view! { <ul class="list">
                        {list.into_iter().map(|(pick,name,details,image)| view! {
                            <li class="list-item" style="padding:8px 4px">
                                {image.map(|src|view!{<img src=src width="48" height="48" loading="lazy" referrerpolicy="no-referrer" alt=""/>})}
                                <span class="grow"><strong>{name}</strong><div class="xs muted">{details}</div></span>
                                <button class="btn btn-sm" on:click=move |_| on_pick.run(pick.clone())>"Choisir"</button></li>
                        }).collect::<Vec<_>>()}
                    </ul> }.into_any(),
                }}}
            </div>
        </Modal>
    }
}

#[component]
pub fn ContentPicker(
    model: Model,
    types: Vec<String>,
    on_pick: Callback<Uuid>,
    on_close: Callback<()>,
) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let slug = model.slug();
    let locale = model.locale.get_untracked();
    let type_q = types
        .first()
        .map(|t| format!("&type={}", api::enc(t)))
        .unwrap_or_default();
    let results = LocalResource::new(move || {
        let url = format!(
            "spaces/{slug}/contents?locale={}&limit=30&q={}{type_q}",
            api::enc(&locale),
            api::enc(&q.get())
        );
        async move {
            api::get::<Page<ContentSummaryDto>>(&url)
                .await
                .map(|p| p.data)
                .unwrap_or_default()
        }
    });
    view! {
        <Modal title="Choisir un contenu" on_close=on_close>
            <div class="dialog-body">
                <div class="search" style="margin-bottom:12px"><Icon name="search" class="nav-icon"/><input class="input" placeholder="Rechercher" autofocus prop:value=move || q.get() on:input=move |ev| q.set(event_target_value(&ev))/></div>
                <ul class="list">
                    {move || results.get().map(|list| list.into_iter().filter(|c| c.id != model.content_id).map(|c| { let id = c.id; view! {
                        <li class="list-item" style="padding:8px 4px"><span class="tag">{c.content_type.clone()}</span><span class="grow"><strong>{c.name.clone()}</strong><div class="xs muted mono">{c.path.clone()}</div></span>
                            <button class="btn btn-sm" on:click=move |_| on_pick.run(id)>"Choisir"</button></li>
                    }}).collect::<Vec<_>>())}
                </ul>
            </div>
        </Modal>
    }
}

#[component]
fn SeoSection(model: Model) -> impl IntoView {
    let seo = Signal::derive(move || {
        model
            .doc
            .with(|d| d.as_ref().and_then(|d| d.seo.clone()).unwrap_or_default())
    });
    let set = move |f: &dyn Fn(&mut Seo)| {
        let mut s = seo.get_untracked();
        f(&mut s);
        model.set_seo(s);
    };
    let opt = |s: String| if s.trim().is_empty() { None } else { Some(s) };
    let readonly = !model.can("content:write");
    view! {
        <div class="insp-section">
            <div class="insp-title"><h3>"SEO"</h3><span class="help">"Le site reste responsable du rendu des balises."</span></div>
            <div class="field"><label class="label" for="seo-title">"Titre SEO"</label>
                <input id="seo-title" class="input" readonly=readonly maxlength="200" prop:value=move || seo.get().title.unwrap_or_default() on:input=move |ev| { let v = opt(event_target_value(&ev)); set(&|s| s.title = v.clone()) }/></div>
            <div class="field"><label class="label" for="seo-desc">"Description"</label>
                <textarea id="seo-desc" class="textarea" readonly=readonly maxlength="400" style="min-height:64px" prop:value=move || seo.get().description.unwrap_or_default() on:input=move |ev| { let v = opt(event_target_value(&ev)); set(&|s| s.description = v.clone()) }></textarea></div>
            {(model.assistant.with_untracked(|a| a.enabled) && model.can("content:write")).then(|| view! { <super::assistant::SeoAssistant model/> })}
            <div class="form-grid">
                <div class="field"><label class="label" for="seo-canonical">"URL canonique"</label>
                    <input id="seo-canonical" class="input mono" readonly=readonly prop:value=move || seo.get().canonical.unwrap_or_default() on:input=move |ev| { let v = opt(event_target_value(&ev)); set(&|s| s.canonical = v.clone()) }/></div>
                <div class="field"><label class="label" for="seo-robots">"Robots"</label>
                    <input id="seo-robots" class="input mono" readonly=readonly placeholder="index, follow" prop:value=move || seo.get().robots.unwrap_or_default() on:input=move |ev| { let v = opt(event_target_value(&ev)); set(&|s| s.robots = v.clone()) }/></div>
            </div>
        </div>
    }
}

#[component]
fn MetaSection(model: Model) -> impl IntoView {
    let name = RwSignal::new(
        model
            .meta
            .get_untracked()
            .map(|m| m.name)
            .unwrap_or_default(),
    );
    let path = RwSignal::new(
        model
            .meta
            .get_untracked()
            .map(|m| m.path)
            .unwrap_or_default(),
    );
    let save = move |_| {
        let slug = model.slug();
        let req = UpdateContentRequest {
            name: Some(name.get_untracked()),
            path: Some(path.get_untracked()),
            locale: Some(model.locale.get_untracked()),
            ..Default::default()
        };
        spawn_local(async move {
            match api::patch::<_, ContentDto>(
                &format!("spaces/{slug}/contents/{}", model.content_id),
                &req,
            )
            .await
            {
                Ok(c) => {
                    model.meta.set(Some(c));
                    state().toast("Métadonnées enregistrées");
                }
                Err(e) => state().error(e.message()),
            }
        });
    };
    view! {
        <div class="insp-section">
            <div class="insp-title"><h3>"Métadonnées"</h3></div>
            <div class="field"><label class="label" for="meta-name">"Nom interne"</label><input id="meta-name" class="input" prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></div>
            <div class="field"><label class="label" for="meta-path">{move || format!("Chemin ({})", model.locale.get())}</label><input id="meta-path" class="input mono" prop:value=move || path.get() on:input=move |ev| path.set(event_target_value(&ev))/></div>
            <button class="btn btn-sm" style="margin-top:12px" disabled=!model.can("content:write") on:click=save>"Enregistrer les métadonnées"</button>
        </div>
    }
}
