//! Reusable blocks in the editor: saving a copy, a layout or a synchronised block,
//! the panel of a synchronised block, and the pages concerned while editing a source.
use super::model::Model;
use crate::api;
use crate::state::state;
use crate::ui::{Confirm, Icon, Modal};
use epiccms_domain::saved::{SHARED, SYNCED, reference, source_of};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::Value;
use uuid::Uuid;

pub fn mode_icon(mode: SavedMode) -> &'static str {
    match mode {
        SavedMode::Copy => "bookmark",
        SavedMode::Layout => "layout",
        SavedMode::Synced => "reload",
    }
}

fn pages(n: usize) -> String {
    match n {
        0 => "aucune page".into(),
        1 => "1 page".into(),
        n => format!("{n} pages"),
    }
}

/// One line telling what the entry inserts.
pub fn describe(model: &Model, s: &SavedBlockDto) -> String {
    let content = match s.blocks.as_slice() {
        [b] => model.component_name(b.get("component").and_then(Value::as_str).unwrap_or("")),
        list => format!("{} sections", list.len()),
    };
    match s.mode {
        SavedMode::Copy => content,
        SavedMode::Layout => format!("Gabarit · {content}"),
        SavedMode::Synced if !s.published => {
            format!("Synchronisé · {} · non publié", pages(s.pages))
        }
        SavedMode::Synced => format!("Synchronisé · {}", pages(s.pages)),
    }
}

const MODES: [(SavedMode, &str, &str, &str); 3] = [
    (
        SavedMode::Copy,
        "copy",
        "Copie",
        "Le bloc avec son contenu. Chaque page modifie ensuite sa propre copie.",
    ),
    (
        SavedMode::Layout,
        "layout",
        "Gabarit",
        "Seulement la structure et les réglages. Textes, images et liens restent à remplir sur chaque page.",
    ),
    (
        SavedMode::Synced,
        "synced",
        "Synchronisé",
        "Le même bloc partout : modifiez-le une fois, publiez-le, et toutes ses pages suivent.",
    ),
];

/// Saves one block, or every section of the page (`block` = None).
#[component]
pub fn SaveBlocks(model: Model, block: Option<Uuid>) -> impl IntoView {
    let blocks: Vec<Value> = untrack(|| match block {
        Some(id) => model.block(id).into_iter().collect(),
        None => model
            .sections_field()
            .and_then(|f| model.fields_of(None).get(&f)?.as_array().cloned())
            .unwrap_or_default(),
    });
    let already = matches!(blocks.as_slice(), [b] if source_of(b).is_some());
    let suggested = match blocks.as_slice() {
        [b] => untrack(|| model.block_label(b)),
        _ => String::new(),
    };
    let several = block.is_none();
    // inside a shared block, a synchronised block would contain another one
    let can_sync = !several
        && !already
        && model
            .meta
            .with_untracked(|m| m.as_ref().is_some_and(|m| m.content_type != SHARED))
        && block
            .and_then(|id| model.position(id))
            .is_some_and(|(parent, ..)| parent.is_none());
    let name = RwSignal::new(suggested.chars().take(120).collect::<String>());
    let mode = RwSignal::new(if several {
        SavedMode::Layout
    } else {
        SavedMode::Copy
    });
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let close = Callback::new(move |_| model.save_target.set(None));
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let req = CreateSavedBlockRequest {
            name: name.get_untracked(),
            mode: mode.get_untracked(),
            blocks: blocks.clone(),
            locale: Some(model.locale.get_untracked()),
        };
        busy.set(true);
        error.set(None);
        let slug = model.slug();
        spawn_local(async move {
            let synced = req.mode == SavedMode::Synced;
            match api::post::<_, SavedBlockDto>(&format!("spaces/{slug}/saved-blocks"), &req).await
            {
                Ok(saved) => {
                    if synced
                        && model
                            .registry
                            .with_untracked(|r| !r.latest.contains_key(SYNCED))
                    {
                        // first synchronised block of the space: its components were just added
                        model.learn_components().await;
                    }
                    model.refresh_saved().await;
                    if synced && let Some(id) = block {
                        model.replace(id, SYNCED, None, reference(saved.id), None);
                    }
                    model.save_target.set(None);
                    state().toast(match req.mode {
                        SavedMode::Copy => "Bloc enregistré dans « Mes blocs »",
                        SavedMode::Layout => "Gabarit enregistré dans « Mes blocs »",
                        SavedMode::Synced => {
                            "Bloc synchronisé créé. Publiez-le avant de publier la page."
                        }
                    });
                }
                Err(e) => error.set(Some(e.message())),
            }
            busy.set(false);
        });
    };
    view! {
        <Modal title=if several { "Enregistrer les sections de la page" } else { "Enregistrer ce bloc" } on_close=close>
            {if already {
                view! { <div class="dialog-body"><p>"Ce bloc est déjà synchronisé : vous le trouverez dans « Mes blocs »."</p></div> }.into_any()
            } else { view! {
                <form on:submit=submit data-testid="save-blocks">
                    <div class="dialog-body">
                        <label class="field"><span class="label">"Nom"</span>
                            <input class="input" required maxlength="120" autofocus prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></label>
                        <fieldset class="save-modes"><legend class="label">"Réutilisation"</legend>
                            {MODES.into_iter().map(|(m, key, title, help)| {
                                let disabled = m == SavedMode::Synced && !can_sync;
                                view! {
                                    <label><input type="radio" name="save-mode" value=key disabled=disabled prop:checked=move || mode.get() == m on:change=move |_| mode.set(m)/>
                                        <span><strong>{title}</strong><br/><span class="small muted">{help}
                                            {(disabled && !already).then_some(" Disponible pour une section entière de la page.")}</span></span></label>
                                }
                            }).collect::<Vec<_>>()}
                        </fieldset>
                        {move || error.get().map(|e| view! { <p class="banner banner-error" role="alert">{e}</p> })}
                    </div>
                    <div class="dialog-foot">
                        <button class="btn" type="button" on:click=move |_| close.run(())>"Annuler"</button>
                        <button class="btn btn-primary" type="submit" disabled=move || busy.get() || name.get().trim().is_empty()>"Enregistrer"</button>
                    </div>
                </form>
            }.into_any() }}
        </Modal>
    }
}

#[component]
pub fn DeleteSaved(model: Model, entry: SavedBlockDto) -> impl IntoView {
    let open = RwSignal::new(false);
    let id = entry.id;
    let name = entry.name.clone();
    let label = format!("Supprimer {name}");
    let remove = Callback::new(move |_| {
        open.set(false);
        let slug = model.slug();
        spawn_local(async move {
            match api::delete(&format!("spaces/{slug}/saved-blocks/{id}")).await {
                Ok(()) => {
                    state().toast("Bloc supprimé de « Mes blocs »");
                    model.refresh_saved().await;
                }
                Err(e) => state().error(e.message()),
            }
        });
    });
    view! {
        <button class="btn btn-sm btn-ghost btn-icon" title=label.clone() aria-label=label on:click=move |_| open.set(true)><Icon name="trash" class="nav-icon"/></button>
        {move || open.get().then(|| view! {
            <Confirm title="Supprimer le bloc enregistré ?" message=if entry.mode == SavedMode::Synced {
                format!("« {name} » sera retiré de « Mes blocs ». C’est possible seulement si aucune page ne l’utilise.")
            } else {
                format!("« {name} » sera retiré de « Mes blocs ». Les pages qui l’ont utilisé ne changent pas.")
            } confirm_label="Supprimer" on_confirm=remove on_cancel=Callback::new(move |_| open.set(false))/>
        })}
    }
}

/// Inspector of a synchronised block placed in a page.
#[component]
pub fn SyncedPanel(model: Model, id: Uuid) -> impl IntoView {
    move || {
        let Some(source) = model
            .block(id)
            .as_ref()
            .and_then(source_of)
            .and_then(|s| model.source(s))
        else {
            return view! { <p class="banner banner-warn">"La source de ce bloc n’existe plus. Supprimez-le de la page."</p> }.into_any();
        };
        let href = format!(
            "/s/{}/edit/{}?locale={}",
            model.slug(),
            source.id,
            source
                .locale
                .clone()
                .unwrap_or_else(|| model.locale.get_untracked())
        );
        let state_text = match (source.published, source.changed) {
            (false, _) => "Pas encore publié : publiez-le avant de publier cette page.",
            (true, true) => "Des modifications du bloc attendent d’être publiées.",
            (true, false) => "Publié et à jour.",
        };
        let block = source.blocks.first().cloned();
        view! {
            <div data-testid="synced-panel">
                <strong>{source.name.clone()}</strong>
                <p class="muted small" style="margin:6px 0 12px">{format!("Affiché sur {}. {state_text}", pages(source.pages))}</p>
                <div class="row" style="flex-wrap:wrap">
                    <a class="btn btn-sm btn-primary" href=href>"Modifier le bloc"</a>
                    <button class="btn btn-sm" title="Remplace le bloc par une copie propre à cette page" disabled=!model.can("content:write") on:click=move |_| {
                        if let Some(b) = &block {
                            model.replace(
                                id,
                                b.get("component").and_then(Value::as_str).unwrap_or_default(),
                                b.get("schemaVersion").and_then(Value::as_i64).map(|v| v as i32),
                                b.get("fields").and_then(Value::as_object).cloned().unwrap_or_default(),
                                super::model::style_of(b),
                            );
                            state().toast("Bloc détaché : cette page a maintenant sa propre copie");
                        }
                    }>"Détacher"</button>
                </div>
            </div>
        }.into_any()
    }
}

/// While editing a source: which pages will change, and when.
#[component]
pub fn SourceBar(model: Model) -> impl IntoView {
    let shared = Memo::new(move |_| {
        model
            .meta
            .with(|m| m.as_ref().is_some_and(|m| m.content_type == SHARED))
    });
    let usages = LocalResource::new(move || {
        let on = shared.get();
        let url = format!(
            "spaces/{}/saved-blocks/{}/usages",
            model.slug(),
            model.content_id
        );
        async move {
            if on {
                api::get::<Vec<SavedBlockUsage>>(&url)
                    .await
                    .unwrap_or_default()
            } else {
                vec![]
            }
        }
    });
    move || {
        shared.get().then(|| {
            let mut list = usages.get().unwrap_or_default();
            let locales = list.clone();
            list.sort_by_key(|u| u.content_id);
            list.dedup_by_key(|u| u.content_id);
            let live = list
                .iter()
                .filter(|p| locales.iter().any(|u| u.content_id == p.content_id && u.published))
                .count();
            let slug = model.slug();
            view! {
                <div class="banner banner-info source-bar" data-testid="source-bar">
                    <strong>"Bloc synchronisé · "</strong>
                    {match (list.len(), live) {
                        (0, _) => "aucune page ne l’utilise.".to_string(),
                        (n, 0) => format!("utilisé par {}, aucune en ligne.", pages(n)),
                        (_, live) => format!("« Publier » mettra à jour {} en ligne.", pages(live)),
                    }}
                    {list.into_iter().take(8).map(|u| view! {
                        <a href=format!("/s/{slug}/edit/{}?locale={}", u.content_id, u.locale)>{u.name}</a>
                    }).collect::<Vec<_>>()}
                </div>
            }
        })
    }
}
