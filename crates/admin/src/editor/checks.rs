//! Report shown before publishing: what blocks it, what a visitor would notice, and the
//! way to the block concerned. It informs; the decision to publish stays with the person.
use super::model::{Model, SaveStatus};
use crate::{api, state::state, ui::Modal};
use epiccms_shared_contracts::CheckDto;
use leptos::prelude::*;

#[component]
pub fn ChecksButton(model: Model) -> impl IntoView {
    let open = RwSignal::new(false);
    let report = LocalResource::new(move || {
        // once per saved revision
        let saved = model.status.get() == SaveStatus::Saved && model.meta.with(Option::is_some);
        let version = model.version.get();
        let url = format!(
            "spaces/{}/contents/{}/checks?locale={}",
            model.slug(),
            model.content_id,
            api::enc(&model.locale.get())
        );
        async move {
            if saved && version > 0 {
                Some(api::get::<Vec<CheckDto>>(&url).await)
            } else {
                None
            }
        }
    });
    let shown = RwSignal::new(vec![]);
    // the last report stays visible while the next one is computed
    Effect::new(move |_| {
        if let Some(Some(Ok(list))) = report.get() {
            shown.set(list);
        }
    });
    let blocking = move || shown.with(|l: &Vec<CheckDto>| l.iter().any(|c| c.severity == "error"));
    let ask_epic = move |_| {
        let list = shown.with_untracked(|l| {
            l.iter()
                .map(|c| {
                    let place = c
                        .block_id
                        .map(|id| format!(" (bloc {id})"))
                        .unwrap_or_default();
                    format!("- {}{place}", c.message)
                })
                .collect::<Vec<_>>()
                .join("\n")
        });
        state().epic_prompt.set(Some(format!(
            "Corrige ce que tu peux sur cette page, sans inventer d’information :\n{list}"
        )));
        open.set(false);
    };
    view! {
        <button class="btn btn-sm" data-testid="checks" title="Contrôle avant publication" disabled=move || model.meta.with(Option::is_none) on:click=move |_| open.set(true)>
            "Contrôle"
            {move || { let n = shown.with(Vec::len); if n > 0 { view! { <span class="tag" class:tag-error=blocking()>{n}</span> }.into_any() } else { ().into_any() } }}
        </button>
        {move || open.get().then(|| view! {
            <Modal title="Contrôle avant publication" on_close=Callback::new(move |()| open.set(false))>
                <div class="dialog-body" data-testid="checks-list">
                    {move || { let list = shown.get(); if list.is_empty() { view! { <p>"Tout est bon : aucun problème trouvé."</p> }.into_any() } else { view! {
                        <p class="muted small">{if blocking() { "Les points « à corriger » empêchent la publication. Les autres sont des conseils." } else { "Vous pouvez publier. Ces points méritent un coup d’œil." }}</p>
                        <ul class="list">{list.into_iter().map(|c| {
                            let error = c.severity == "error";
                            let block = c.block_id.filter(|id| model.block(*id).is_some());
                            let name = block.and_then(|id| model.block(id)).map(|b| model.component_name(b.get("component").and_then(serde_json::Value::as_str).unwrap_or(""))).unwrap_or_else(|| "Page".into());
                            view! {
                                <li class="list-item"><span class="badge" class:badge-error=error class:badge-draft=!error>{if error { "À corriger" } else { "Conseil" }}</span>
                                    <div class="grow"><span class="small muted">{name}</span><div>{c.message}</div></div>
                                    <button class="btn btn-sm" on:click=move |_| { model.select(block, true); open.set(false); }>"Voir"</button></li>
                            }
                        }).collect::<Vec<_>>()}</ul>
                    }.into_any() } }}
                </div>
                <div class="dialog-foot">
                    {move || (model.assistant.with(|a| a.enabled) && model.can("content:write") && shown.with(|l| !l.is_empty())).then(|| view! { <button class="btn" on:click=ask_epic>"Demander à Epic de corriger"</button> })}
                    <button class="btn btn-primary" on:click=move |_| open.set(false)>"Fermer"</button>
                </div>
            </Modal>
        })}
    }
}
