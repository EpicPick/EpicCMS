//! Content explorer: folder tree, search, filters, table, creation.
use crate::api;
use crate::app::{TopBar, current_space, space_slug};
use crate::state::{can, state};
use crate::ui::{Empty, Icon, Loading, Modal, relative, state_badge};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::{use_navigate, use_query_map};
use uuid::Uuid;

#[component]
pub fn Contents() -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let space = current_space();
    let query = use_query_map();
    let navigate = use_navigate();
    let locale = RwSignal::new(String::new());
    let folder = RwSignal::new(None::<Uuid>);
    let search = RwSignal::new(String::new());
    let type_filter = RwSignal::new(String::new());
    let status = RwSignal::new(String::new());
    let cursor_stack = RwSignal::new(Vec::<Option<String>>::new());
    let cursor = RwSignal::new(None::<String>);
    let show_new = RwSignal::new(query.with_untracked(|q| q.get("new").is_some()));
    let show_folder = RwSignal::new(false);
    let reload = RwSignal::new(0u32);

    Effect::new(move |_| {
        if let Some(s) = space.get()
            && locale.get_untracked().is_empty()
        {
            locale.set(s.default_locale.clone());
        }
    });
    let folders = LocalResource::new(move || {
        let s = slug.get();
        reload.track();
        async move {
            api::get::<Vec<FolderDto>>(&format!("spaces/{s}/folders"))
                .await
                .unwrap_or_default()
        }
    });
    let components = LocalResource::new(move || {
        let s = slug.get();
        async move {
            api::get::<Vec<ComponentDto>>(&format!("spaces/{s}/components"))
                .await
                .unwrap_or_default()
        }
    });
    let list = LocalResource::new(move || {
        let s = slug.get();
        let mut q = vec![format!("locale={}", api::enc(&locale.get()))];
        if let Some(f) = folder.get() {
            q.push(format!("folder={f}"));
        }
        if !search.get().trim().is_empty() {
            q.push(format!("q={}", api::enc(search.get().trim())));
        }
        if !type_filter.get().is_empty() {
            q.push(format!("type={}", api::enc(&type_filter.get())));
        }
        if !status.get().is_empty() {
            q.push(format!("status={}", status.get()));
        }
        if let Some(c) = cursor.get() {
            q.push(format!("cursor={}", api::enc(&c)));
        }
        q.push("limit=25".into());
        reload.track();
        st.content_epoch.track();
        let loc = locale.get();
        async move {
            if loc.is_empty() {
                return Ok(Page {
                    data: vec![],
                    next_cursor: None,
                });
            }
            api::get::<Page<ContentSummaryDto>>(&format!("spaces/{s}/contents?{}", q.join("&")))
                .await
        }
    });
    let reset_page = move || {
        cursor.set(None);
        cursor_stack.set(vec![]);
    };

    view! {
        <TopBar title="Contenus">
            <div class="segmented" role="group" aria-label="Locale">
                {move || space.get().map(|s| s.locales.into_iter().map(|l| { let l2 = l.clone(); let l3 = l.clone(); view! {
                    <button aria-pressed=move || (locale.get() == l2).to_string() on:click=move |_| { locale.set(l3.clone()); reset_page(); }>{l.clone()}</button>
                }}).collect::<Vec<_>>())}
            </div>
            <button class="btn" on:click=move |_| show_folder.set(true) disabled=move || !can(&space.get(), "content:write")>"＋ Dossier"</button>
            <button class="btn btn-primary" data-testid="new-content" on:click=move |_| show_new.set(true) disabled=move || !can(&space.get(), "content:write")>"＋ Nouveau contenu"</button>
        </TopBar>
        <div class="page"><div class="explorer">
            <aside class="card"><div class="card-head"><h3>"Arborescence"</h3></div>
                <div class="card-body" style="padding:10px">
                    <ul class="tree" role="tree" aria-label="Dossiers">
                        <li role="treeitem" aria-selected=move || folder.get().is_none().to_string()>
                            <div class="tree-row" class:active=move || folder.get().is_none() on:click=move |_| { folder.set(None); reset_page(); }>
                                <span class="tree-caret">"▾"</span><Icon name="folder" class="nav-icon"/><span>"Tous les contenus"</span></div>
                            <Suspense fallback=|| ()>
                                {move || folders.get().map(|fs| folder_tree(fs, None, folder, reset_page))}
                            </Suspense>
                        </li>
                    </ul>
                </div>
            </aside>
            <section class="card">
                <div class="toolbar">
                    <div class="search grow"><Icon name="search" class="nav-icon"/>
                        <input class="input" placeholder="Filtrer par titre ou chemin" aria-label="Rechercher" prop:value=move || search.get() on:input=move |ev| { search.set(event_target_value(&ev)); reset_page(); }/></div>
                    <select class="select" style="width:170px" aria-label="Type" on:change=move |ev| { type_filter.set(event_target_value(&ev)); reset_page(); }>
                        <option value="">"Tous les types"</option>
                        {move || components.get().map(|cs| cs.into_iter().filter(|c| c.kind != "nested").map(|c| view! { <option value=c.key.clone()>{c.name.clone()}</option> }).collect::<Vec<_>>())}
                    </select>
                    <select class="select" style="width:170px" aria-label="État" on:change=move |ev| { status.set(event_target_value(&ev)); reset_page(); }>
                        <option value="">"Tous les états"</option><option value="draft">"Brouillon"</option><option value="published">"Publié"</option><option value="changed">"Publié · modifié"</option>
                    </select>
                </div>
                <Transition fallback=|| view! { <Loading/> }>
                {move || list.get().map(|r| match r {
                    Err(e) => view! { <div class="banner banner-error" style="margin:16px">{e.message()}</div> }.into_any(),
                    Ok(page) if page.data.is_empty() => view! { <Empty title="Aucun contenu" text="Aucun contenu ne correspond à ces critères."/> }.into_any(),
                    Ok(page) => {
                        let s = slug.get();
                        let next = page.next_cursor.clone();
                        view! {
                            <table class="table" data-testid="contents-table"><thead><tr><th>"Titre"</th><th>"Type"</th><th>"Chemin"</th><th>"État"</th><th>"Modifié"</th><th></th></tr></thead><tbody>
                            {page.data.into_iter().map(|c| { let href = format!("/s/{s}/edit/{}?locale={}", c.id, c.locale); view! {
                                <tr><td><a href=href.clone()><strong>{c.name.clone()}</strong></a></td><td><span class="tag">{c.content_type.clone()}</span></td>
                                    <td class="mono small">{c.path.clone()}</td><td>{state_badge(&c.state)}</td>
                                    <td class="small muted">{format!("{} · {}", relative(&c.updated_at), c.last_author)}</td>
                                    <td><a class="btn btn-sm btn-ghost" href=href>"Ouvrir"</a></td></tr>
                            }}).collect::<Vec<_>>()}
                            </tbody></table>
                            <div class="toolbar" style="border-top:1px solid var(--ec-border);border-bottom:none">
                                <span class="spacer"></span>
                                <button class="btn btn-sm" disabled=move || cursor_stack.with(|s| s.is_empty()) on:click=move |_| { let prev = cursor_stack.try_update(|s| s.pop()).flatten().flatten(); cursor.set(prev); }>"Précédent"</button>
                                <button class="btn btn-sm" disabled=next.is_none() on:click=move |_| { let n = next.clone(); cursor_stack.update(|s| s.push(cursor.get_untracked())); cursor.set(n); }>"Suivant"</button>
                            </div>
                        }.into_any()
                    }
                })}
                </Transition>
            </section>
        </div></div>
        {move || show_new.get().then(|| view! {
            <NewContentDialog
                components=components.get().unwrap_or_default()
                folders=folders.get().unwrap_or_default()
                folder=folder.get_untracked()
                locale=locale.get_untracked()
                on_close=Callback::new(move |_| show_new.set(false))
                on_created=Callback::new({ let navigate = navigate.clone(); move |c: ContentDto| { show_new.set(false); st.toast("Contenu créé"); navigate(&format!("/s/{}/edit/{}?locale={}", slug.get_untracked(), c.id, c.locale), Default::default()); }})
            />
        })}
        {move || show_folder.get().then(|| view! {
            <NewFolderDialog parent=folder.get_untracked() on_close=Callback::new(move |_| show_folder.set(false)) on_created=Callback::new(move |_| { show_folder.set(false); reload.update(|n| *n += 1); st.toast("Dossier créé"); })/>
        })}
    }
}

fn folder_tree(
    all: Vec<FolderDto>,
    parent: Option<Uuid>,
    selected: RwSignal<Option<Uuid>>,
    reset: impl Fn() + Copy + 'static,
) -> AnyView {
    let children: Vec<FolderDto> = all
        .iter()
        .filter(|f| f.parent_id == parent)
        .cloned()
        .collect();
    if children.is_empty() {
        return ().into_any();
    }
    view! {
        <ul class="tree" role="group">
            {children.into_iter().map(|f| { let id = f.id; let all2 = all.clone(); view! {
                <li role="treeitem" aria-selected=move || (selected.get() == Some(id)).to_string()>
                    <div class="tree-row" class:active=move || selected.get() == Some(id) on:click=move |_| { selected.set(Some(id)); reset(); }>
                        <span class="tree-caret">"▸"</span><Icon name="folder" class="nav-icon"/><span>{f.name.clone()}</span></div>
                    {folder_tree(all2, Some(id), selected, reset)}
                </li>
            }}).collect::<Vec<_>>()}
        </ul>
    }
    .into_any()
}

#[component]
fn NewContentDialog(
    components: Vec<ComponentDto>,
    folders: Vec<FolderDto>,
    folder: Option<Uuid>,
    locale: String,
    on_close: Callback<()>,
    on_created: Callback<ContentDto>,
) -> impl IntoView {
    let slug = space_slug();
    let types: Vec<ComponentDto> = components
        .into_iter()
        .filter(|c| c.kind != "nested")
        .collect();
    let ctype = RwSignal::new(
        types
            .iter()
            .find(|c| c.key == "page")
            .or(types.first())
            .map(|c| c.key.clone())
            .unwrap_or_default(),
    );
    let name = RwSignal::new(String::new());
    let path = RwSignal::new(String::new());
    let folder_sel = RwSignal::new(folder.map(|f| f.to_string()).unwrap_or_default());
    let template = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        busy.set(true);
        let req = CreateContentRequest {
            content_type: ctype.get_untracked(),
            template: template.get_untracked(),
            name: name.get_untracked(),
            locale: Some(locale.clone()),
            path: Some(path.get_untracked()).filter(|p| !p.trim().is_empty()),
            folder_id: Uuid::parse_str(&folder_sel.get_untracked()).ok(),
            ..Default::default()
        };
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::post::<_, ContentDto>(&format!("spaces/{s}/contents"), &req).await {
                Ok(c) => on_created.run(c),
                Err(e) => {
                    error.set(Some(e.message()));
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <Modal title="Nouveau contenu" wide=true on_close=on_close>
            <form class="template-form" on:submit=submit>
                <div class="dialog-body">
                    {move || error.get().map(|e| view! { <div class="banner banner-error" style="margin-bottom:12px">{e}</div> })}
                    <div class="field"><label class="label" for="nc-type">"Type de contenu"</label>
                        <select id="nc-type" class="select" prop:value=move || ctype.get() on:change=move |ev| {template.set(None);ctype.set(event_target_value(&ev))}>
                            {types.iter().map(|c| view! { <option value=c.key.clone()>{format!("{} ({})", c.name, c.kind)}</option> }).collect::<Vec<_>>()}
                        </select></div>
                    <crate::templates::Gallery ctype=ctype selected=template/>
                    <div class="field"><label class="label" for="nc-name">"Nom"<span class="req">"*"</span></label>
                        <input id="nc-name" class="input" required maxlength="200" prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></div>
                    <div class="form-grid" style="margin-top:16px">
                        <div class="field"><label class="label" for="nc-folder">"Dossier"</label>
                            <select id="nc-folder" class="select" prop:value=move || folder_sel.get() on:change=move |ev| folder_sel.set(event_target_value(&ev))>
                                <option value="">"Racine"</option>
                                {folders.iter().map(|f| view! { <option value=f.id.to_string()>{f.path.clone()}</option> }).collect::<Vec<_>>()}
                            </select></div>
                        <div class="field"><label class="label" for="nc-path">"Chemin (optionnel)"</label>
                            <input id="nc-path" class="input mono" placeholder="/mon-contenu" prop:value=move || path.get() on:input=move |ev| path.set(event_target_value(&ev))/>
                            <span class="help">"Déduit du dossier et du nom si vide."</span></div>
                    </div>
                </div>
                <div class="dialog-foot"><button type="button" class="btn" on:click=move |_| on_close.run(())>"Annuler"</button>
                    <button class="btn btn-primary" type="submit" disabled=move || busy.get() || name.get().trim().is_empty()>"Créer le brouillon"</button></div>
            </form>
        </Modal>
    }
}

#[component]
fn NewFolderDialog(
    parent: Option<Uuid>,
    on_close: Callback<()>,
    on_created: Callback<()>,
) -> impl IntoView {
    let slug = space_slug();
    let name = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = slug.get_untracked();
        let req = CreateFolderRequest {
            name: name.get_untracked(),
            parent_id: parent,
            slug: None,
        };
        spawn_local(async move {
            match api::post::<_, FolderDto>(&format!("spaces/{s}/folders"), &req).await {
                Ok(_) => on_created.run(()),
                Err(e) => error.set(Some(e.message())),
            }
        });
    };
    view! {
        <Modal title="Nouveau dossier" on_close=on_close>
            <form on:submit=submit>
                <div class="dialog-body">
                    {move || error.get().map(|e| view! { <div class="banner banner-error" style="margin-bottom:12px">{e}</div> })}
                    <div class="field"><label class="label" for="nf-name">"Nom du dossier"</label>
                        <input id="nf-name" class="input" required prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></div>
                </div>
                <div class="dialog-foot"><button type="button" class="btn" on:click=move |_| on_close.run(())>"Annuler"</button><button class="btn btn-primary" type="submit">"Créer"</button></div>
            </form>
        </Modal>
    }
}
