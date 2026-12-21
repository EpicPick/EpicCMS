//! Schema builder: components by kind, field list editing, field properties,
//! compatibility analysis (dry-run) and immutable versions.
use crate::api;
use crate::app::{TopBar, current_space, space_slug};
use crate::state::{can, state};
use crate::ui::{Empty, Loading, Modal};
use epiccms_domain::schema::{ComponentKind, ComponentSchema, FieldDef, FieldKind};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::Value;

fn type_class(t: &str) -> &'static str {
    match t {
        "text" | "textarea" => "ftype t-text",
        "richtext" => "ftype t-rich",
        "asset" | "assets" => "ftype t-asset",
        "blocks" => "ftype t-blocks",
        "relation" | "relations" | "link" => "ftype t-rel",
        _ => "ftype",
    }
}

fn type_short(t: &str) -> &'static str {
    match t {
        "text" => "TXT",
        "textarea" => "TXA",
        "richtext" => "RTE",
        "integer" => "INT",
        "decimal" => "DEC",
        "boolean" => "BOO",
        "date" => "DAT",
        "datetime" => "DTM",
        "select" => "SEL",
        "multiselect" => "MSL",
        "color" => "COL",
        "product" => "PRD",
        "category" => "CAT",
        "asset" => "IMG",
        "assets" => "IMGS",
        "link" => "LNK",
        "relation" => "REL",
        "relations" => "RELS",
        "blocks" => "BLK",
        "object" => "OBJ",
        "custom" => "EXT",
        _ => "?",
    }
}

fn new_field(key: &str, ty: &str) -> FieldDef {
    let kind_json = match ty {
        "select" | "multiselect" => {
            serde_json::json!({"type": ty, "options": ["option-a", "option-b"]})
        }
        "object" => serde_json::json!({"type": ty, "fields": []}),
        "custom" => serde_json::json!({"type": ty, "url": format!("/epic-fields/{key}.html")}),
        _ => serde_json::json!({"type": ty}),
    };
    let mut v = kind_json;
    v["key"] = Value::String(key.to_string());
    serde_json::from_value(v).expect("valid field")
}

#[component]
pub fn Components() -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let space = current_space();
    let reload = RwSignal::new(0);
    let list = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move { api::get::<Vec<ComponentDto>>(&format!("spaces/{s}/components")).await }
    });
    let selected_key =
        RwSignal::new(leptos_router::hooks::use_query_map().with_untracked(|q| q.get("component")));
    let draft = RwSignal::new(None::<ComponentSchema>);
    let selected_field = RwSignal::new(None::<usize>);
    let report = RwSignal::new(None::<NewVersionResult>);
    let show_new = RwSignal::new(false);
    let show_add_field = RwSignal::new(false);
    let json_mode = RwSignal::new(false);
    let json_text = RwSignal::new(String::new());
    let filter = RwSignal::new(String::new());
    let kits = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move { api::get::<Vec<KitDto>>(&format!("spaces/{s}/kits")).await }
    });
    let installing = RwSignal::new(false);
    let install_kit = move |key: String| {
        let s = slug.get_untracked();
        installing.set(true);
        spawn_local(async move {
            match api::post::<_, KitInstallResult>(
                &format!("spaces/{s}/kits/{key}/install"),
                &serde_json::json!({}),
            )
            .await
            {
                Ok(r) => {
                    st.toast(format!(
                        "{} composant(s) et {} modèle(s) ajouté(s)",
                        r.created.len(),
                        r.templates.len()
                    ));
                    reload.update(|n| *n += 1);
                }
                Err(e) => st.error(e.message()),
            }
            installing.set(false);
        });
    };
    // folder, icon and tags of the selected component (no new schema version)
    let org_category = RwSignal::new(String::new());
    let org_icon = RwSignal::new(String::new());
    let org_tags = RwSignal::new(String::new());

    Effect::new(move |_| {
        if let Some(Ok(list)) = list.get() {
            if selected_key.get_untracked().is_none() {
                selected_key.set(list.first().map(|c| c.key.clone()));
            }
            if let Some(k) = selected_key.get() {
                let comp = list.iter().find(|c| c.key == k);
                org_category.set(comp.and_then(|c| c.category.clone()).unwrap_or_default());
                org_icon.set(comp.and_then(|c| c.icon.clone()).unwrap_or_default());
                org_tags.set(comp.map(|c| c.tags.join(", ")).unwrap_or_default());
                let found = comp.map(|c| c.schema.clone());
                draft.set(found);
                selected_field.set(None);
                report.set(None);
            }
        }
    });
    let current = move || {
        list.get().and_then(|r| r.ok()).and_then(|l| {
            l.into_iter()
                .find(|c| Some(&c.key) == selected_key.get().as_ref())
        })
    };
    let writable = move || can(&space.get(), "schemas:write");
    let save_organization = move |_| {
        let Some(key) = selected_key.get_untracked() else {
            return;
        };
        let req = OrganizeComponentRequest {
            category: Some(org_category.get_untracked()).filter(|c| !c.trim().is_empty()),
            icon: Some(org_icon.get_untracked()).filter(|c| !c.is_empty()),
            tags: org_tags
                .get_untracked()
                .split(',')
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect(),
        };
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::patch::<_, ComponentDto>(&format!("spaces/{s}/components/{key}"), &req).await
            {
                Ok(c) => {
                    st.toast(format!(
                        "Rangé dans « {} »",
                        c.category
                            .unwrap_or_else(|| crate::library::UNSORTED.into())
                    ));
                    reload.update(|n| *n += 1);
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    let submit_version = move |dry_run: bool| {
        let Some(mut schema) = draft.get_untracked() else {
            return;
        };
        if json_mode.get_untracked() {
            match serde_json::from_str::<ComponentSchema>(&json_text.get_untracked()) {
                Ok(s) => schema = s,
                Err(e) => {
                    st.error(format!("JSON invalide : {e}"));
                    return;
                }
            }
        }
        let key = schema.key.clone();
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::post::<_, NewVersionResult>(
                &format!("spaces/{s}/components/{key}/versions"),
                &NewVersionRequest { schema, dry_run },
            )
            .await
            {
                Ok(r) => {
                    if let Some(v) = r.version {
                        st.toast(format!("Version {v} créée"));
                        reload.update(|n| *n += 1);
                    } else if !dry_run {
                        st.toast("Aucune modification à versionner");
                    }
                    report.set(Some(r));
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    view! {
        <TopBar title="Composants">
            <crate::templates::ManageTemplates/>
            <a class="btn" data-testid="download-types" title="Types de la dernière version de chaque composant, pour le site"
                href=move || format!("/api/v1/spaces/{}/typescript", slug.get()) download>"Types TypeScript"</a>
            {move || current().map(|c| view! { <span class="badge badge-info plain">{format!("{} · v{}", c.kind, c.latest_version)}</span> })}
            <button class="btn" disabled=move || !writable() || draft.get().is_none() on:click=move |_| submit_version(true) data-testid="analyze">"Analyser la compatibilité"</button>
            <button class="btn btn-primary" disabled=move || !writable() || draft.get().is_none() on:click=move |_| submit_version(false) data-testid="create-version">
                {move || current().map(|c| format!("Créer la version {}", c.latest_version + 1)).unwrap_or_else(|| "Créer la version".into())}</button>
        </TopBar>
        <div class="page"><div class="schema-layout">
            <aside class="card" aria-label="Liste des composants">
                {move || kits.get().and_then(|r| r.ok()).unwrap_or_default().into_iter().map(|k| { let key = k.key.clone(); let complete=k.installed==k.components; view! {
                    <div class="kit-banner" data-testid="kit-banner">
                        <strong>{k.name.clone()}</strong>
                        <span class="xs muted">{format!("{} blocs prêts à l'emploi, rangés par dossier ({} déjà présents)", k.components, k.installed)}</span>
                        <button class="btn btn-sm btn-primary" data-testid="install-kit" disabled=move || !writable() || installing.get() on:click=move |_| install_kit(key.clone())>
                            {move || if installing.get() { "Installation…" } else if complete { "Réinstaller les modèles manquants" } else { "Installer le kit" }}</button>
                    </div>
                }}).collect::<Vec<_>>()}
                <div class="toolbar"><input class="input" placeholder="Rechercher : tarifs, équipe…" aria-label="Filtrer les composants" prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
                    <button class="btn btn-sm btn-primary" aria-label="Créer un composant" disabled=move || !writable() on:click=move |_| show_new.set(true) data-testid="new-component">"＋"</button></div>
                <div class="card-body" style="padding:8px">
                <Suspense fallback=|| view! { <Loading/> }>
                    {move || list.get().map(|r| match r {
                        Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
                        Ok(items) => view! {
                            {crate::library::group(&items).into_iter().map(|(folder, group)| {
                                let all = group.clone();
                                let count = group.len();
                                view! {
                                    <details class="comp-folder" open=true data-folder=folder.clone()
                                        style:display=move || { let f = filter.get(); if all.iter().any(|c| crate::library::matches(c, &f)) { "" } else { "none" } }>
                                        <summary class="block-field-label">{folder.clone()}<span class="tag">{count}</span></summary>
                                        {group.into_iter().map(|c| { let k = c.key.clone(); let k2 = k.clone(); let comp = c.clone(); view! {
                                            <button type="button" class="tree-row" aria-pressed=move || (selected_key.get().as_ref() == Some(&k)).to_string() data-component=k2.clone()
                                                style:display=move || if crate::library::matches(&comp, &filter.get()) { "" } else { "none" }
                                                on:click=move |_| { selected_key.set(Some(k2.clone())); json_mode.set(false); }>
                                                <crate::library::BlockIcon name=c.icon.clone()/>{c.name.clone()}<span class="spacer"></span>
                                                <span class="tag" title=c.kind.clone()>{match c.kind.as_str() { "root" => "type".to_string(), "global" => "global".into(), _ => format!("v{}", c.latest_version) }}</span></button>
                                        }}).collect::<Vec<_>>()}
                                    </details>
                                }
                            }).collect::<Vec<_>>()}
                        }.into_any(),
                    })}
                </Suspense>
                </div>
            </aside>
            <div class="schema-main">
            <section class="card">
                {move || match draft.get() {
                    None => view! { <Empty title="Aucun composant" text="Créez un composant racine (page, article) puis des blocs imbriqués."/> }.into_any(),
                    Some(schema) => view! {
                        <div class="card-head"><div><h3>{schema.name.clone()}" "<span class="tag">{schema.key.clone()}</span></h3>
                            <div class="xs muted">{format!("{} · clé immuable · {} champ(s)", schema.kind.as_str(), schema.fields.len())}</div></div>
                            <span class="spacer"></span>
                            <div class="segmented"><button aria-pressed=move || (!json_mode.get()).to_string() on:click=move |_| json_mode.set(false)>"Champs"</button>
                                <button aria-pressed=move || json_mode.get().to_string() on:click=move |_| { json_text.set(serde_json::to_string_pretty(&draft.get_untracked()).unwrap_or_default()); json_mode.set(true); }>"JSON"</button></div>
                            <button class="btn btn-sm" disabled=move || !writable() on:click=move |_| show_add_field.set(true) data-testid="add-field">"＋ Champ"</button></div>
                        {move || if json_mode.get() { view! {
                            <div class="card-body"><textarea class="textarea code" style="min-height:420px" prop:value=move || json_text.get() on:input=move |ev| json_text.set(event_target_value(&ev)) aria-label="Schéma JSON"></textarea>
                                <p class="help" style="margin-top:6px">"Édition avancée : validée par le serveur à la création de version."</p></div>
                        }.into_any() } else { view! {
                            <div data-testid="field-rows">
                            {draft.get().map(|s| s.fields).unwrap_or_default().into_iter().enumerate().map(|(i, f)| { let t = f.kind.type_name(); view! {
                                <div class="field-row" class:selected=move || selected_field.get() == Some(i) data-field=f.key.clone()>
                                    <span class="grip" aria-hidden="true">"⋮⋮"</span><span class=type_class(t) aria-hidden="true">{type_short(t)}</span>
                                    <button type="button" class="field-select" aria-pressed=move || (selected_field.get() == Some(i)).to_string() on:click=move |_| selected_field.set(Some(i))>
                                        <strong>{f.label.clone().unwrap_or(f.key.clone())}</strong>" "<span class="tag">{f.key.clone()}</span>
                                        <span class="xs muted">{format!("{t}{}{}", if f.required { " · requis" } else { "" }, if f.translatable { " · traduisible" } else { "" })}</span></button>
                                    {f.required.then(|| view! { <span class="badge plain">"requis"</span> })}
                                    <div class="row">
                                        <button class="btn btn-sm btn-ghost btn-icon" aria-label=format!("Monter le champ {}", f.key) disabled=move || !writable() || i == 0 on:click=move |_| {
                                            draft.update(|d| if let Some(d) = d { d.fields.swap(i, i - 1); });
                                            selected_field.update(|sel| {
                                                if *sel == Some(i) { *sel = Some(i - 1); }
                                                else if *sel == Some(i - 1) { *sel = Some(i); }
                                            });
                                        }>"↑"</button>
                                        <button class="btn btn-sm btn-ghost btn-icon" aria-label=format!("Retirer le champ {}", f.key) disabled=move || !writable() on:click=move |_| { draft.update(|d| if let Some(d) = d { d.fields.remove(i); }); selected_field.set(None); }>"✕"</button>
                                    </div>
                                </div>
                            }}).collect::<Vec<_>>()}
                            </div>
                        }.into_any() }}
                        {move || report.get().map(|r| view! {
                            <div class="card-body" style="border-top:1px solid var(--ec-border)" data-testid="compat-report">
                                <div class=if r.compatible { "banner banner-ok" } else { "banner banner-warn" }>
                                    {if r.compatible { "Changements compatibles." } else { "Changements incompatibles : une migration explicite des contenus sera nécessaire." }}
                                    {format!(" {} contenu(s) utilisent ce composant.", r.affected_contents)}</div>
                                {r.changes.iter().map(|c| view! { <div class=if c.compatible { "diff-line diff-add" } else { "diff-line diff-del" }>{format!("{} — {}", c.field, c.message)}</div> }).collect::<Vec<_>>()}
                            </div>
                        })}
                    }.into_any(),
                }}
            </section>
            {move || selected_key.get().map(|key| {
                let origin = space.get().and_then(|s| {
                    let origin = epiccms_domain::text::url_origin(&s.preview_url?)?;
                    s.preview_origins.contains(&origin).then_some(origin)
                }).unwrap_or_default();
                view! {
                    <section class="card" aria-label="Aperçu du composant" data-testid="component-preview">
                        <div class="card-head"><h3>"Aperçu"</h3>
                            <span class="tag">{key.clone()}</span><span class="spacer"></span>
                            <span class="help">"Exemple de rendu"</span>
                        </div>
                        <epic-component-preview data-origin=origin data-key=key>
                            {move || draft.get().map(|s| view! {
                                <div class="schema-sample">
                                    <div class="help">"Maquette du schéma · rendu du site indisponible"</div>
                                    <h3>{s.name}</h3>
                                    {s.fields.into_iter().map(|f| {
                                        let label = f.label.unwrap_or(f.key);
                                        view! { <div class="sample-field" data-type=f.kind.type_name()>{label}</div> }
                                    }).collect::<Vec<_>>()}
                                </div>
                            })}
                        </epic-component-preview>
                    </section>
                }
            })}
            </div>
            <aside class="card"><div class="card-head"><h3>"Propriétés"</h3></div><div class="card-body">
                {move || match (draft.get(), selected_field.get()) {
                    (Some(s), Some(i)) if i < s.fields.len() => field_props(draft, i, s.fields[i].clone(), list.get().and_then(|r| r.ok()).unwrap_or_default()),
                    (Some(s), _) => view! {
                        <div class="field"><label class="label">"Nom du composant"</label><input class="input" prop:value=s.name.clone() on:input=move |ev| { let v = event_target_value(&ev); draft.update(|d| if let Some(d) = d { d.name = v; }); }/></div>
                        <div class="field"><label class="label">"Description"</label><textarea class="textarea" style="min-height:60px" prop:value=s.description.clone().unwrap_or_default() on:input=move |ev| { let v = event_target_value(&ev); draft.update(|d| if let Some(d) = d { d.description = Some(v).filter(|x| !x.is_empty()); }); }></textarea></div>
                        <div class="field"><label class="label">"Champ d'aperçu (arbre)"</label>
                            <select class="select" on:change=move |ev| { let v = event_target_value(&ev); draft.update(|d| if let Some(d) = d { d.preview_field = Some(v).filter(|x| !x.is_empty()); }); }>
                                <option value="">"—"</option>
                                {s.fields.iter().map(|f| view! { <option value=f.key.clone() selected=s.preview_field.as_ref() == Some(&f.key)>{f.key.clone()}</option> }).collect::<Vec<_>>()}
                            </select></div>
                        <p class="help" style="margin-top:12px">"Sélectionnez un champ pour modifier ses contraintes."</p>
                        <div class="org-box" data-testid="organize">
                            <h4 class="block-field-label">"Rangement"</h4>
                            <div class="field"><label class="label" for="org-folder">"Dossier"</label>
                                <input id="org-folder" class="input" list="org-folders" placeholder=crate::library::UNSORTED prop:value=move || org_category.get() on:input=move |ev| org_category.set(event_target_value(&ev))/>
                                <datalist id="org-folders">{move || list.get().and_then(|r| r.ok()).map(|l| crate::library::group(&l).into_iter().map(|(f, _)| view! { <option value=f></option> }).collect::<Vec<_>>())}</datalist></div>
                            <div class="field"><label class="label" for="org-icon">"Icône"</label>
                                <select id="org-icon" class="select" on:change=move |ev| org_icon.set(event_target_value(&ev))>
                                    <option value="" selected=move || org_icon.get().is_empty()>"—"</option>
                                    {epiccms_domain::library::ICONS.iter().map(|i| view! { <option value=*i selected=move || org_icon.get() == *i>{*i}</option> }).collect::<Vec<_>>()}
                                </select></div>
                            <div class="field"><label class="label" for="org-tags">"Mots-clés"</label>
                                <input id="org-tags" class="input" placeholder="prix, offres" prop:value=move || org_tags.get() on:input=move |ev| org_tags.set(event_target_value(&ev))/>
                                <span class="help">"Séparés par des virgules. Ranger un composant ne crée pas de nouvelle version."</span></div>
                            <button class="btn btn-sm" data-testid="save-organization" disabled=move || !writable() on:click=save_organization>"Ranger"</button>
                        </div>
                    }.into_any(),
                    _ => ().into_any(),
                }}
            </div></aside>
        </div></div>
        {move || show_new.get().then(|| view! { <NewComponentDialog on_close=Callback::new(move |_| show_new.set(false)) on_created=Callback::new(move |k: String| { show_new.set(false); selected_key.set(Some(k)); reload.update(|n| *n += 1); st.toast("Composant créé"); })/> })}
        {move || show_add_field.get().then(|| view! { <AddFieldDialog on_close=Callback::new(move |_| show_add_field.set(false)) on_add=Callback::new(move |f: FieldDef| {
            draft.update(|d| if let Some(d) = d { d.fields.push(f); });
            selected_field.set(draft.with_untracked(|d| d.as_ref().map(|d| d.fields.len() - 1)));
            show_add_field.set(false);
        })/> })}
    }
}

fn field_props(
    draft: RwSignal<Option<ComponentSchema>>,
    i: usize,
    f: FieldDef,
    components: Vec<ComponentDto>,
) -> AnyView {
    let upd = move |m: Box<dyn Fn(&mut FieldDef)>| {
        draft.update(|d| {
            if let Some(d) = d
                && let Some(x) = d.fields.get_mut(i)
            {
                m(x);
            }
        })
    };
    let kind = f.kind.clone();
    let extra: AnyView = match kind {
        FieldKind::Text { max_length, .. } | FieldKind::Textarea { max_length, .. } => view! {
            <div class="field"><label class="label">"Longueur maximale"</label><input class="input" type="number" min="1" prop:value=max_length.map(|m| m.to_string()).unwrap_or_default()
                on:input=move |ev| { let v = event_target_value(&ev).parse::<usize>().ok(); upd(Box::new(move |x| match &mut x.kind { FieldKind::Text { max_length, .. } | FieldKind::Textarea { max_length, .. } => *max_length = v, _ => {} })); }/></div>
        }.into_any(),
        FieldKind::Select { options } | FieldKind::Multiselect { options, .. } => view! {
            <div class="field"><label class="label">"Options (une par ligne)"</label><textarea class="textarea" prop:value=options.join("\n")
                on:input=move |ev| { let v: Vec<String> = event_target_value(&ev).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(); upd(Box::new(move |x| match &mut x.kind { FieldKind::Select { options } | FieldKind::Multiselect { options, .. } => *options = v.clone(), _ => {} })); }></textarea></div>
        }.into_any(),
        FieldKind::Asset { accept } | FieldKind::Assets { accept, .. } => view! {
            <div class="field"><label class="label">"Types acceptés"</label><input class="input mono" placeholder="image/*" prop:value=accept.join(", ")
                on:input=move |ev| { let v: Vec<String> = event_target_value(&ev).split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(); upd(Box::new(move |x| match &mut x.kind { FieldKind::Asset { accept } | FieldKind::Assets { accept, .. } => *accept = v.clone(), _ => {} })); }/></div>
        }.into_any(),
        FieldKind::Blocks { allow, max_items, .. } => {
            let nested: Vec<ComponentDto> = components.into_iter().filter(|c| c.kind == "nested").collect();
            view! {
                <div class="field"><span class="label">"Blocs autorisés"</span>
                    {nested.into_iter().map(|c| { let k = c.key.clone(); let checked = allow.contains(&k); view! {
                        <label class="check"><input type="checkbox" prop:checked=checked on:change=move |ev| { let on = event_target_checked(&ev); let k = k.clone(); upd(Box::new(move |x| if let FieldKind::Blocks { allow, .. } = &mut x.kind { allow.retain(|a| a != &k); if on { allow.push(k.clone()); } })); }/>{c.name.clone()}</label>
                    }}).collect::<Vec<_>>()}
                    <span class="help">"Aucun coché = tous les composants imbriqués."</span></div>
                <div class="field"><label class="label">"Nombre maximal"</label><input class="input" type="number" min="1" prop:value=max_items.map(|m| m.to_string()).unwrap_or_default()
                    on:input=move |ev| { let v = event_target_value(&ev).parse::<usize>().ok(); upd(Box::new(move |x| if let FieldKind::Blocks { max_items, .. } = &mut x.kind { *max_items = v; })); }/></div>
            }.into_any()
        }
        FieldKind::Relation { to } | FieldKind::Relations { to, .. } => view! {
            <div class="field"><label class="label">"Types de contenus cibles"</label><input class="input mono" placeholder="page, article" prop:value=to.join(", ")
                on:input=move |ev| { let v: Vec<String> = event_target_value(&ev).split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(); upd(Box::new(move |x| match &mut x.kind { FieldKind::Relation { to } | FieldKind::Relations { to, .. } => *to = v.clone(), _ => {} })); }/></div>
        }.into_any(),
        FieldKind::Custom { url, settings } => {
            let invalid = RwSignal::new(false);
            view! {
                <div class="field"><label class="label" for="custom-url">"Page d’édition"</label><input id="custom-url" class="input mono" prop:value=url
                    on:input=move |ev| { let v = event_target_value(&ev).trim().to_string(); upd(Box::new(move |x| if let FieldKind::Custom { url, .. } = &mut x.kind { *url = v.clone(); })); }/>
                    <span class="help">"Chemin sur votre site ou URL complète. Son origine doit figurer dans les origines d’aperçu de l’espace."</span></div>
                <div class="field"><label class="label" for="custom-settings">"Réglages (JSON, facultatif)"</label><textarea id="custom-settings" class="textarea mono" placeholder="{\"max\": 5}" prop:value=settings.map(|s| s.to_string()).unwrap_or_default() aria-invalid=move || invalid.get().to_string()
                    on:input=move |ev| {
                        let text = event_target_value(&ev);
                        let parsed = if text.trim().is_empty() { Ok(None) } else { serde_json::from_str::<Value>(&text).map(Some) };
                        invalid.set(parsed.is_err());
                        if let Ok(v) = parsed { upd(Box::new(move |x| if let FieldKind::Custom { settings, .. } = &mut x.kind { *settings = v.clone(); })); }
                    }></textarea>
                    {move || invalid.get().then(|| view! { <span class="error-text" role="alert">"JSON incomplet : la dernière version correcte est conservée."</span> })}</div>
            }.into_any()
        }
        _ => ().into_any(),
    };
    view! {
        <div data-testid="field-props">
            <div class="field"><label class="label">"Libellé"</label><input class="input" prop:value=f.label.clone().unwrap_or_default() on:input=move |ev| { let v = event_target_value(&ev); upd(Box::new(move |x| x.label = Some(v.clone()).filter(|s| !s.is_empty()))); }/></div>
            <div class="field"><label class="label">"Clé technique"</label><input class="input mono" prop:value=f.key.clone() disabled/><span class="help">"Immuable une fois versionnée (renommer = nouveau champ)."</span></div>
            <div class="field"><label class="label">"Type"</label><input class="input mono" prop:value=f.kind.type_name() disabled/></div>
            <div class="field">
                <label class="check"><input type="checkbox" prop:checked=f.required on:change=move |ev| { let v = event_target_checked(&ev); upd(Box::new(move |x| x.required = v)); }/>"Requis (bloquant à la publication)"</label>
                <label class="check"><input type="checkbox" prop:checked=f.translatable on:change=move |ev| { let v = event_target_checked(&ev); upd(Box::new(move |x| x.translatable = v)); }/>"Traduisible"</label>
            </div>
            {extra}
            <div class="field"><label class="label">"Aide"</label><textarea class="textarea" style="min-height:60px" prop:value=f.description.clone().unwrap_or_default() on:input=move |ev| { let v = event_target_value(&ev); upd(Box::new(move |x| x.description = Some(v.clone()).filter(|s| !s.is_empty()))); }></textarea></div>
        </div>
    }
    .into_any()
}

#[component]
fn AddFieldDialog(on_close: Callback<()>, on_add: Callback<FieldDef>) -> impl IntoView {
    let key = RwSignal::new(String::new());
    let ty = RwSignal::new("text".to_string());
    let label = RwSignal::new(String::new());
    let valid = move || epiccms_domain::text::is_valid_key(&key.get());
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let mut f = new_field(&key.get_untracked(), &ty.get_untracked());
        f.label = Some(label.get_untracked()).filter(|s| !s.is_empty());
        on_add.run(f);
    };
    view! {
        <Modal title="Ajouter un champ" on_close=on_close>
            <form on:submit=submit>
                <div class="dialog-body">
                    <div class="field"><label class="label" for="af-label">"Libellé"</label><input id="af-label" class="input" prop:value=move || label.get() on:input=move |ev| { let v = event_target_value(&ev); if key.get_untracked().is_empty() || key.get_untracked() == epiccms_domain::text::slugify(&label.get_untracked()).replace('-', "_") { key.set(epiccms_domain::text::slugify(&v).replace('-', "_")); } label.set(v); }/></div>
                    <div class="field"><label class="label" for="af-key">"Clé technique"</label><input id="af-key" class="input mono" prop:value=move || key.get() on:input=move |ev| key.set(event_target_value(&ev)) aria-invalid=move || (!valid()).to_string()/>
                        <span class="help">"Minuscules, chiffres et _ ; commence par une lettre."</span></div>
                    <div class="field"><label class="label" for="af-type">"Type"</label>
                        <select id="af-type" class="select" on:change=move |ev| ty.set(event_target_value(&ev))>
                            {FieldKind::TYPE_NAMES.iter().map(|t| view! { <option value=*t>{*t}</option> }).collect::<Vec<_>>()}
                        </select></div>
                </div>
                <div class="dialog-foot"><button type="button" class="btn" on:click=move |_| on_close.run(())>"Annuler"</button><button class="btn btn-primary" type="submit" disabled=move || !valid()>"Ajouter"</button></div>
            </form>
        </Modal>
    }
}

#[component]
fn NewComponentDialog(on_close: Callback<()>, on_created: Callback<String>) -> impl IntoView {
    let slug = space_slug();
    let key = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let kind = RwSignal::new("nested".to_string());
    let error = RwSignal::new(None::<String>);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let k: ComponentKind = kind
            .get_untracked()
            .parse()
            .unwrap_or(ComponentKind::Nested);
        let mut fields = vec![];
        if k != ComponentKind::Nested {
            let mut t = new_field("title", "text");
            t.label = Some("Titre".into());
            t.required = true;
            fields.push(t);
        }
        let schema = ComponentSchema {
            key: key.get_untracked(),
            version: 1,
            kind: k,
            name: name.get_untracked(),
            description: None,
            preview_field: None,
            fields,
        };
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::post::<_, ComponentDto>(
                &format!("spaces/{s}/components"),
                &CreateComponentRequest {
                    schema,
                    organization: Default::default(),
                },
            )
            .await
            {
                Ok(c) => on_created.run(c.key),
                Err(e) => error.set(Some(e.message())),
            }
        });
    };
    view! {
        <Modal title="Nouveau composant" on_close=on_close>
            <form on:submit=submit>
                <div class="dialog-body">
                    {move || error.get().map(|e| view! { <div class="banner banner-error" style="margin-bottom:12px">{e}</div> })}
                    <div class="field"><label class="label" for="nc-cname">"Nom"</label><input id="nc-cname" class="input" required prop:value=move || name.get() on:input=move |ev| { let v = event_target_value(&ev); key.set(epiccms_domain::text::slugify(&v).replace('-', "_")); name.set(v); }/></div>
                    <div class="field"><label class="label" for="nc-ckey">"Clé (immuable)"</label><input id="nc-ckey" class="input mono" required prop:value=move || key.get() on:input=move |ev| key.set(event_target_value(&ev))/></div>
                    <div class="field"><label class="label">"Nature"</label>
                        <div class="segmented">
                            {[("root", "Racine (type de contenu)"), ("nested", "Imbriqué (bloc)"), ("global", "Global")].into_iter().map(|(k, l)| view! {
                                <button type="button" aria-pressed=move || (kind.get() == k).to_string() on:click=move |_| kind.set(k.to_string())>{l}</button>
                            }).collect::<Vec<_>>()}
                        </div></div>
                </div>
                <div class="dialog-foot"><button type="button" class="btn" on:click=move |_| on_close.run(())>"Annuler"</button><button class="btn btn-primary" type="submit">"Créer (v1)"</button></div>
            </form>
        </Modal>
    }
}
