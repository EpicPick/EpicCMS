//! Visual editor: block tree, real site preview, contextual inspector, form mode,
//! history, autosave with conflict handling and publication of an exact revision.
mod assistant;
mod checks;
mod custom;
mod discussion;
pub mod experiment;
pub mod history;
pub mod inspector;
pub mod model;
mod palette;
pub mod preview;
mod review;
mod saved;
mod schedule;
mod style;
pub mod tree;
mod workflow;

use crate::api;
use crate::state::state;
use crate::ui::{Icon, Loading, state_badge};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::{use_navigate, use_query_map};
use model::{Model, SaveStatus};
use uuid::Uuid;

/// A link from one content to another keeps this route mounted, with its first params:
/// follow the address and start a new editor.
#[component]
pub fn Editor() -> impl IntoView {
    let path = leptos_router::hooks::use_location().pathname;
    // "/s/{space}/edit/{id}"
    let content = Memo::new(move |_| {
        path.with(|p| {
            let parts: Vec<&str> = p.trim_matches('/').split('/').collect();
            match parts.as_slice() {
                ["s", space, "edit", id] => Some((space.to_string(), id.to_string())),
                _ => None,
            }
        })
    });
    move || {
        content
            .get()
            .map(|(space, id)| view! { <ContentEditor space_slug=space id/> })
    }
}

#[component]
fn ContentEditor(space_slug: String, id: String) -> impl IntoView {
    let query = use_query_map();
    let st = state();
    let slug = space_slug;
    let id = Uuid::parse_str(&id).ok();
    let Some(space) = st.space(&slug) else {
        return view! { <div class="page"><crate::ui::Empty title="Espace introuvable" text="Cet espace n'existe pas ou vous n'y avez pas accès."/></div> }.into_any();
    };
    let Some(id) = id else {
        return view! { <div class="page"><crate::ui::Empty title="Contenu introuvable" text="Identifiant invalide."/></div> }.into_any();
    };
    let locale = query
        .with_untracked(|q| q.get("locale"))
        .unwrap_or_else(|| space.default_locale.clone());
    let campaign = query
        .with_untracked(|q| q.get("campaignId"))
        .and_then(|v| Uuid::parse_str(&v).ok());
    let model = Model::new(space.clone(), id, locale, campaign);
    let load_error = RwSignal::new(None::<api::ApiError>);
    let loaded = RwSignal::new(false);
    let initial_block = query
        .with_untracked(|q| q.get("block"))
        .and_then(|s| s.parse::<Uuid>().ok());
    let reload = move || {
        loaded.set(false);
        spawn_local(async move {
            match model.load().await {
                Ok(()) => {
                    if let Some(id) = initial_block.filter(|id| model.block(*id).is_some()) {
                        model.select(Some(id), false);
                    }
                    load_error.set(None)
                }
                Err(e) => load_error.set(Some(e)),
            }
            loaded.set(true);
        });
    };
    reload();
    // reload after an Epic plan changed contents, unless local edits are pending
    let epoch = st.content_epoch;
    Effect::new(move |prev: Option<u32>| {
        let e = epoch.get();
        if prev.is_some_and(|p| p != e) && untrack(|| model.status.get()) == SaveStatus::Saved {
            reload();
        }
        e
    });
    // keep the URL locale in sync when switching locale
    let navigate = use_navigate();
    let switch_locale = move |l: String| {
        model.locale.set(l.clone());
        navigate(
            &format!("/s/{}/edit/{}?locale={l}", model.slug(), id),
            Default::default(),
        );
        reload();
    };
    let mode = RwSignal::new("visual".to_string());
    let viewport = model.viewport;
    let inspector_open = RwSignal::new(true);
    let left_w = RwSignal::new(300.0f64);
    let right_w = RwSignal::new(360.0f64);
    let dragging = RwSignal::new(None::<(&'static str, f64, f64)>);
    let mv = window_event_listener(leptos::ev::mousemove, move |ev| {
        if let Some((which, start_x, start_w)) = dragging.get_untracked() {
            let dx = ev.client_x() as f64 - start_x;
            if which == "left" {
                left_w.set((start_w + dx).clamp(220.0, 520.0));
            } else {
                right_w.set((start_w - dx).clamp(280.0, 620.0));
            }
        }
    });
    let up = window_event_listener(leptos::ev::mouseup, move |_| dragging.set(None));
    // save before leaving with Ctrl+S
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if (ev.ctrl_key() || ev.meta_key()) && ev.key().eq_ignore_ascii_case("s") {
            ev.prevent_default();
            model.save();
        }
        // text fields keep the browser's own undo
        let typing = event_target::<web_sys::Element>(&ev)
            .closest(
                "input, textarea, select, [contenteditable], epic-richtext, dialog, [role=dialog]",
            )
            .ok()
            .flatten()
            .is_some();
        if (ev.ctrl_key() || ev.meta_key()) && !typing {
            match (ev.key().to_lowercase().as_str(), ev.shift_key()) {
                ("z", false) => model.undo(),
                ("z", true) | ("y", _) => model.redo(),
                _ => return,
            }
            ev.prevent_default();
        }
    });
    on_cleanup(move || {
        mv.remove();
        up.remove();
        keys.remove();
    });

    let publish = move |_| {
        let slug = model.slug();
        let req = PublishRequest {
            locale: Some(model.locale.get_untracked()),
            revision: model.version.get_untracked(),
            idempotency_key: Some(Uuid::now_v7().to_string()),
        };
        spawn_local(async move {
            match api::post::<_, PublishResult>(
                &format!("spaces/{slug}/contents/{id}/publish"),
                &req,
            )
            .await
            {
                Ok(r) => {
                    state().toast(format!(
                        "Révision {} publiée",
                        r.published_version.unwrap_or_default()
                    ));
                    model.meta.update(|m| {
                        if let Some(m) = m {
                            m.published_version = r.published_version;
                            m.state = "published".into();
                        }
                    });
                }
                Err(e) => state().error(e.message()),
            }
        });
    };
    let unpublish = move |_| {
        let slug = model.slug();
        let req = LocaleRequest {
            locale: Some(model.locale.get_untracked()),
        };
        spawn_local(async move {
            match api::post::<_, PublishResult>(
                &format!("spaces/{slug}/contents/{id}/unpublish"),
                &req,
            )
            .await
            {
                Ok(_) => {
                    state().toast("Contenu dépublié");
                    model.meta.update(|m| {
                        if let Some(m) = m {
                            m.published_version = None;
                            m.state = "draft".into();
                        }
                    });
                }
                Err(e) => state().error(e.message()),
            }
        });
    };
    let request_review = move |_| {
        let slug = model.slug();
        let req = CreatePublicationRequest {
            content_id: id,
            locale: Some(model.locale.get_untracked()),
            revision: model.version.get_untracked(),
            note: Some("Prêt à valider".into()),
        };
        spawn_local(async move {
            match api::post::<_, PublicationRequestDto>(
                &format!("spaces/{slug}/publication-requests"),
                &req,
            )
            .await
            {
                Ok(_) => state().toast("Demande de publication envoyée"),
                Err(e) => state().error(e.message()),
            }
        });
    };
    let create_translation = move |_| {
        let slug = model.slug();
        let target = model.locale.get_untracked();
        let source = model.space.with_value(|s| s.default_locale.clone());
        spawn_local(async move {
            let req = CreateTranslationRequest {
                source_locale: source,
                target_locale: target,
                path: None,
                expected_source_version: None,
            };
            match api::post::<_, ContentDto>(
                &format!("spaces/{slug}/contents/{id}/translations"),
                &req,
            )
            .await
            {
                Ok(_) => {
                    state().toast("Traduction créée");
                    let _ = model.load().await;
                    load_error.set(None);
                }
                Err(e) => state().error(e.message()),
            }
        });
    };

    let can_publish = model.can("content:publish");
    let back_href = format!("/s/{}/contents", model.slug());
    view! {
        <div class="editor" data-testid="editor">
            <div class="editor-bar">
                <a class="btn btn-ghost btn-icon" href=back_href aria-label="Retour aux contenus"><Icon name="back" class="nav-icon"/></a>
                <crate::search::Search editor=true/>
                <div class="editor-title">
                    <strong data-testid="content-name">{move || model.meta.with(|m| m.as_ref().map(|m| m.name.clone()).unwrap_or_default())}</strong>
                    <span class="xs muted mono">{move || model.meta.with(|m| m.as_ref().map(|m| format!("{} · {} · révision {}", m.content_type, m.path, model.version.get())).unwrap_or_default())}</span>
                </div>
                {move || model.meta.with(|m| m.as_ref().map(|m| state_badge(&m.state)))}
                <span class=move || match model.status.get() { SaveStatus::Saved => "save-state", SaveStatus::Dirty => "save-state dirty", SaveStatus::Saving => "save-state saving", SaveStatus::Error(_) => "save-state error", SaveStatus::Conflict(_) => "save-state conflict" } data-testid="save-state">
                    {move || match model.status.get() { SaveStatus::Saved => "Enregistré".to_string(), SaveStatus::Dirty => "Modifications non enregistrées".into(), SaveStatus::Saving => "Enregistrement…".into(), SaveStatus::Error(_) => "Erreur d'enregistrement".into(), SaveStatus::Conflict(_) => "Conflit de version".into() }}
                </span>
                <div class="row undo-redo" style="gap:0">
                    <button class="btn btn-sm btn-ghost btn-icon" title="Annuler (Ctrl+Z)" aria-label="Annuler" data-testid="undo" disabled=move || !model.steps.get().0 on:click=move |_| model.undo()><Icon name="undo" class="nav-icon"/></button>
                    <button class="btn btn-sm btn-ghost btn-icon" title="Rétablir (Ctrl+Maj+Z)" aria-label="Rétablir" data-testid="redo" disabled=move || !model.steps.get().1 on:click=move |_| model.redo()><Icon name="redo" class="nav-icon"/></button>
                </div>
                <span class="spacer"></span>
                <crate::templates::SaveTemplate model=model/>
                <checks::ChecksButton model=model/>
                <discussion::DiscussionButton model=model/>
                {campaign.is_none().then(||view!{<review::ReviewButton model=model/>})}
                {move || (!model.campaigns.with(Vec::is_empty) || campaign.is_some()).then(||view!{
                    <select class="input" style="width:auto;max-width:12rem" aria-label="Version de travail"
                        disabled=move || !loaded.get() || model.status.get()!=SaveStatus::Saved
                        on:change=move |ev|{
                            let selected=event_target_value(&ev);
                            let suffix=if selected.is_empty(){String::new()}else{format!("&campaignId={selected}")};
                            let _=window().location().set_href(&format!("/s/{}/edit/{id}?locale={}{}",model.slug(),model.locale.get_untracked(),suffix));
                        }>
                        <option value="" selected=campaign.is_none()>"En ligne"</option>
                        {model.campaigns.get().into_iter().map(|c|view!{<option value=c.id.to_string() selected=campaign.eq(&Some(c.id))>{c.name}</option>}).collect::<Vec<_>>()}
                    </select>
                })}
                <div class="segmented" role="group" aria-label="Locale">
                    {model.space.with_value(|s| s.locales.clone()).into_iter().map(|l| { let l2 = l.clone(); let l3 = l.clone(); let sw = switch_locale.clone(); view! {
                        <button disabled=campaign.is_some() aria-pressed=move || (model.locale.get() == l2).to_string() on:click=move |_| sw(l3.clone())>{l.clone()}</button>
                    }}).collect::<Vec<_>>()}
                </div>
                <div class="segmented" role="tablist" aria-label="Mode">
                    {[("visual", "Visuel"), ("form", "Formulaire"), ("history", "Historique")].into_iter().filter(|(k,_)|campaign.is_none() || *k!="history").map(|(k, l)| view! {
                        <button role="tab" aria-selected=move || (mode.get() == k).to_string() aria-pressed=move || (mode.get() == k).to_string() on:click=move |_| mode.set(k.to_string()) data-mode=k>{l}</button>
                    }).collect::<Vec<_>>()}
                </div>
                {move || (!inspector_open.get() && mode.get() == "visual").then(|| view! { <button class="btn btn-sm" on:click=move |_| inspector_open.set(true)><Icon name="panel" class="nav-icon"/>"Inspecteur"</button> })}
                {move || model.meta.with(|m| campaign.is_none() && m.as_ref().is_some_and(|m| m.published_version.is_some())).then(|| view! {
                    <button class="btn btn-sm btn-ghost" disabled=!can_publish on:click=unpublish>"Dépublier"</button>
                })}
                {if campaign.is_some(){view!{<a class="btn btn-sm" href=format!("/s/{}/campaigns",model.slug())>"Campagnes"</a>}.into_any()}else if can_publish { view! {
                    <schedule::Schedule model=model/>
                    <button class="btn btn-success" data-testid="publish" on:click=publish
                        disabled=move || !model.validated() || model.status.get() != SaveStatus::Saved || model.meta.with(|m| m.as_ref().is_some_and(|m| m.published_version == Some(model.version.get())))>
                        {move || format!("Publier rév. {}", model.version.get())}</button>
                }.into_any() } else { view! {
                    <button class="btn btn-primary" on:click=request_review disabled=move || !model.validated() || model.status.get() != SaveStatus::Saved>"Demander la publication"</button>
                }.into_any() }}
            </div>
            <saved::SourceBar model=model/>
            <workflow::ReviewBar model=model/>
            {move ||{
                let problems=model.site_issues();
                let saved=model.space.with_value(|s|s.site_blocks.clone());
                let live=model.live_blocks.get();
                let changed=live.is_some() && live!=saved;
                let status=if !problems.is_empty(){format!("Publication bloquée · {}",problems.join(" · "))}
                    else if live.is_none() && saved.is_none(){"Compatibilité inconnue · Aucun bloc déclaré dans Paramètres → Aperçu.".into()}
                    else{"Versions des blocs compatibles".into()};
                view!{<div class="site-check" class:site-blocked=!problems.is_empty() data-testid="site-check">
                    {status}
                    {changed.then_some(" · Déclaration détectée dans l’aperçu. Synchronisez-la dans Paramètres → Aperçu pour Epic et la publication.")}
                </div>}
            }}
            {move || match model.status.get() {
                SaveStatus::Conflict(v) => view! {
                    <div class="banner banner-warn" role="alert" style="border-radius:0" data-testid="conflict-banner">
                        <strong>"Conflit : "</strong>{format!("ce contenu a été modifié ailleurs (révision serveur {}). Vos modifications locales ne sont pas enregistrées.", v.map(|v| v.to_string()).unwrap_or("?".into()))}
                        <span class="spacer"></span>
                        <button class="btn btn-sm" on:click=move |_| reload()>"Recharger la version serveur"</button>
                        <button class="btn btn-sm btn-primary" on:click=move |_| model.overwrite_after_conflict()>"Enregistrer mes modifications par-dessus"</button>
                    </div>
                }.into_any(),
                SaveStatus::Error(e) => view! { <div class="banner banner-error" style="border-radius:0">{e}<span class="spacer"></span><button class="btn btn-sm" on:click=move |_| { model.status.set(SaveStatus::Dirty); model.save(); }>"Réessayer"</button></div> }.into_any(),
                _ => ().into_any(),
            }}
            {move || {
                if !loaded.get() { return view! { <Loading/> }.into_any(); }
                if let Some(e) = load_error.get() {
                    return if e.status == 404 && model.meta.get().is_none() {
                        view! { <div class="page"><div class="card card-body stage-fallback" style="margin:60px auto"><h3>{format!("Pas encore de traduction en {}", model.locale.get())}</h3>
                            <p class="muted" style="margin:8px 0 16px">"Créez un brouillon à partir de la locale par défaut, puis traduisez-le."</p>
                            <button class="btn btn-primary" on:click=create_translation disabled=!model.can("content:write")>"Créer la traduction"</button>
                            {(model.assistant.with_untracked(|a| a.enabled) && model.can("content:write")).then(|| view! {
                                <div style="margin-top:var(--ec-sp-4);text-align:left">
                                    <assistant::TranslateAssistant model on_created=Callback::new(move |_| spawn_local(async move {
                                        let _ = model.load().await;
                                        load_error.set(None);
                                    }))/>
                                </div>
                            })}</div></div> }.into_any()
                    } else {
                        view! { <div class="page"><div class="banner banner-error">{e.message()}</div></div> }.into_any()
                    };
                }
                match mode.get().as_str() {
                    "history" => view! { <history::History model/> }.into_any(),
                    "form" => view! {
                        <div class="editor-body">
                            <aside class="pane pane-left" style:width=move || format!("{}px", left_w.get())><tree::BlockTree model/></aside>
                            <div class="pane grow" style="border-left:1px solid var(--ec-border)"><inspector::Inspector model/></div>
                        </div>
                    }.into_any(),
                    _ => view! {
                        <div class="editor-body">
                            <aside class="pane pane-left" style:width=move || format!("{}px", left_w.get())><palette::LeftPane model/></aside>
                            <div class="resizer" role="separator" aria-orientation="vertical" tabindex="0" aria-label="Redimensionner la structure" class:dragging=move || dragging.get().is_some_and(|d| d.0 == "left")
                                on:mousedown=move |ev| { ev.prevent_default(); dragging.set(Some(("left", ev.client_x() as f64, left_w.get_untracked()))); }
                                on:keydown=move |ev| { match ev.key().as_str() { "ArrowLeft" => left_w.update(|w| *w = (*w - 16.0).max(220.0)), "ArrowRight" => left_w.update(|w| *w = (*w + 16.0).min(520.0)), _ => {} } }></div>
                            <preview::PreviewStage model viewport on_form_mode=Callback::new(move |_| mode.set("form".into()))/>
                            {move || inspector_open.get().then(|| view! {
                                <div class="resizer" role="separator" aria-orientation="vertical" tabindex="0" aria-label="Redimensionner l'inspecteur" class:dragging=move || dragging.get().is_some_and(|d| d.0 == "right")
                                    on:mousedown=move |ev| { ev.prevent_default(); dragging.set(Some(("right", ev.client_x() as f64, right_w.get_untracked()))); }
                                    on:keydown=move |ev| { match ev.key().as_str() { "ArrowLeft" => right_w.update(|w| *w = (*w + 16.0).min(620.0)), "ArrowRight" => right_w.update(|w| *w = (*w - 16.0).max(280.0)), _ => {} } }></div>
                                <aside class="pane pane-right" style:width=move || format!("{}px", right_w.get())>
                                    <inspector::Inspector model on_close=Callback::new(move |_| inspector_open.set(false))/>
                                </aside>
                            })}
                        </div>
                    }.into_any(),
                }
            }}
            <tree::BlockDialogs model=model/>
        </div>
    }
    .into_any()
}
