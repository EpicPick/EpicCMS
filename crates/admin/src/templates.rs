//! Page templates in the content explorer, editor and component library.
use crate::{
    api,
    app::{current_space, space_slug},
    editor::model::{Model, SaveStatus},
    state::{can, state},
    ui::{Icon, Modal},
};
use epiccms_shared_contracts::*;
use leptos::{prelude::*, task::spawn_local};

#[component]
pub fn Gallery(ctype: RwSignal<String>, selected: RwSignal<Option<String>>) -> impl IntoView {
    let slug = space_slug();
    let list = LocalResource::new(move || {
        let s = slug.get();
        async move { api::get::<Vec<TemplateDto>>(&format!("spaces/{s}/templates")).await }
    });
    move || {
        let kind = ctype.get();
        let rows = match list.get()? {
            Ok(rows) => rows,
            Err(e) => {
                return Some(view! {<p class="banner banner-error">{e.message()}</p>}.into_any());
            }
        };
        let mut cards = rows
            .into_iter()
            .filter(|t| t.content_type == kind)
            .peekable();
        cards.peek()?;
        Some(view!{
            <div class="field"><span class="label">"Modèle de départ"</span>
            <div class="template-grid" role="group" aria-label="Modèle de départ">
                <button type="button" aria-pressed=move || selected.get().is_none().to_string() on:click=move |_| selected.set(None)><strong>"Contenu vide"</strong><span class="xs muted">"Ajouter les sections une à une"</span></button>
                {cards.map(|t|{
                    let key=t.key.clone();
                    let preview=if t.sections.is_empty(){t.description.clone().unwrap_or_default()}else{t.sections.join(" · ")};
                    view!{<button type="button" data-template=t.key.clone() title=t.description aria-pressed=move || (selected.get().as_ref()==Some(&key)).to_string() on:click=move |_| selected.set(Some(t.key.clone()))>
                        <strong>{t.name}</strong><span class="xs muted">{preview}</span>
                    </button>}
                }).collect::<Vec<_>>()}
            </div></div>
        }.into_any())
    }
}

#[component]
pub fn SaveTemplate(model: Model) -> impl IntoView {
    let open = RwSignal::new(false);
    let name = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let close = Callback::new(move |_| open.set(false));
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let req = CreateTemplateRequest {
            name: name.get_untracked(),
            from: Some(TemplateSource {
                content_id: model.content_id,
                locale: Some(model.locale.get_untracked()),
            }),
            ..Default::default()
        };
        busy.set(true);
        let slug = model.slug();
        spawn_local(async move {
            match api::post::<_, TemplateDto>(&format!("spaces/{slug}/templates"), &req).await {
                Ok(_) => {
                    open.set(false);
                    state().toast("Modèle enregistré");
                }
                Err(e) => error.set(Some(e.message())),
            }
            busy.set(false);
        });
    };
    view! {
        <button class="btn btn-sm btn-icon" title="Enregistrer comme modèle" aria-label="Enregistrer comme modèle"
            disabled=move || !model.can("content:write") || model.status.get()!=SaveStatus::Saved || model.meta.get().is_none()
            on:click=move |_|{name.set(String::new());error.set(None);open.set(true)}><Icon name="copy"/></button>
        {move ||open.get().then(||view!{
            <Modal title="Enregistrer comme modèle" on_close=close>
                <form on:submit=submit>
                    <div class="dialog-body">
                        <p class="muted small">"Le modèle reprendra les sections et les textes du dernier brouillon enregistré dans cette langue."</p>
                        <label class="field"><span class="label">"Nom du modèle"</span>
                        <input class="input" required maxlength="120" on:input=move |ev|name.set(event_target_value(&ev))/></label>
                        {move ||error.get().map(|e|view!{<p class="banner banner-error">{e}</p>})}
                    </div>
                    <div class="dialog-foot"><button class="btn btn-primary" type="submit" disabled=move ||busy.get() || name.get().trim().is_empty()>"Créer le modèle"</button></div>
                </form>
            </Modal>
        })}
    }
}

#[component]
pub fn ManageTemplates() -> impl IntoView {
    let open = RwSignal::new(false);
    let slug = space_slug();
    let space = current_space();
    let confirm = RwSignal::new(None::<String>);
    let rows = LocalResource::new(move || {
        let s = slug.get();
        let active = open.get();
        async move {
            if active {
                api::get::<Vec<TemplateDto>>(&format!("spaces/{s}/templates")).await
            } else {
                Ok(vec![])
            }
        }
    });
    let remove = move |key: String| {
        if confirm.get_untracked().as_ref() != Some(&key) {
            confirm.set(Some(key));
            return;
        }
        confirm.set(None);
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::delete(&format!("spaces/{s}/templates/{key}")).await {
                Ok(()) => {
                    rows.refetch();
                    state().toast("Modèle supprimé");
                }
                Err(e) => state().error(e.message()),
            }
        });
    };
    view! {
        <button class="btn" on:click=move |_|{confirm.set(None);open.set(true)}>"Modèles de pages"</button>
        {move ||open.get().then(||view!{
            <Modal title="Modèles de pages" on_close=Callback::new(move |_|open.set(false))>
                <div class="dialog-body">
                {move ||match rows.get(){
                    None=>view!{<p>"Chargement…"</p>}.into_any(),
                    Some(Err(e))=>view!{<p class="banner banner-error">{e.message()}</p>}.into_any(),
                    Some(Ok(list)) if list.is_empty()=>view!{<p>"Installez un kit ou enregistrez une page comme modèle dans l’éditeur."</p>}.into_any(),
                    Some(Ok(list))=>list.into_iter().map(|t|{
                        let key=t.key.clone();
                        view!{<div class="template-row"><div class="grow"><strong>{t.name}</strong><p class="xs muted">{format!("{} · {}",t.content_type,t.sections.join(" · "))}</p></div>
                            <button class="btn btn-sm" disabled=move ||!can(&space.get(),"content:write") on:click=move |_|remove(t.key.clone())>
                                {move ||if confirm.get().as_ref()==Some(&key){"Confirmer"}else{"Supprimer"}}</button></div>}
                    }).collect::<Vec<_>>().into_any()
                }}
                </div>
            </Modal>
        })}
    }
}
