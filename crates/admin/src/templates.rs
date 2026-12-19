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
pub fn PagePreview(space: String, fields: Signal<String>) -> impl IntoView {
    view! {
        <epic-template-preview tabindex="0" role="region" aria-label="Aperçu de la page" data-space=space data-fields=move ||fields.get()></epic-template-preview>
        <span class="help">"Aperçu avec le style du kit. Le rendu de votre site peut varier."</span>
    }
}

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
        let cards = rows
            .into_iter()
            .filter(|t| t.content_type == kind)
            .collect::<Vec<_>>();
        if cards.is_empty() {
            return Some(view!{<p class="help">"Aucun modèle pour ce type. Installez le kit dans Composants ou enregistrez une page comme modèle."</p>}.into_any());
        }
        let fields = cards
            .iter()
            .map(|t| {
                (
                    t.key.clone(),
                    t.name.clone(),
                    serde_json::Value::Object(t.document.fields.clone()).to_string(),
                )
            })
            .collect::<Vec<_>>();
        Some(view!{
            <div class="field"><span class="label">"Modèle de départ"</span>
            <div class="gallery-layout">
            <div class="template-grid" role="group" aria-label="Modèle de départ">
                <button type="button" aria-pressed=move || selected.get().is_none().to_string() on:click=move |_| selected.set(None)><strong>"Contenu vide"</strong><span class="xs muted">"Ajouter les sections une à une"</span></button>
                {cards.into_iter().map(|t|{
                    let key=t.key.clone();
                    let preview=if t.sections.is_empty(){t.description.clone().unwrap_or_default()}else{t.sections.join(" · ")};
                    view!{<button type="button" data-template=t.key.clone() title=t.description aria-pressed=move || (selected.get().as_ref()==Some(&key)).to_string() on:click=move |_| selected.set(Some(t.key.clone()))>
                        <strong>{t.name}</strong><span class="xs muted">{preview}</span>
                    </button>}
                }).collect::<Vec<_>>()}
            </div>
            <div class="preview-panel">
                {move ||{
                    let key=selected.get();
                    let (id,name,doc)=fields.iter().find(|(k,_,_)|Some(k)==key.as_ref()).unwrap_or(&fields[0]);
                    let sample=doc.clone();
                    let choose=id.clone();
                    view!{
                        {key.is_none().then(||view!{<button type="button" class="btn btn-sm" on:click=move |_|selected.set(Some(choose.clone()))>{format!("Utiliser l’exemple : {name}")}</button>})}
                        <PagePreview space=slug.get() fields=Signal::derive(move ||sample.clone())/>
                    }
                }}
            </div>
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
    let preview = RwSignal::new(None::<String>);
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
            <Modal title="Modèles de pages" wide=true on_close=Callback::new(move |_|open.set(false))>
                <div class="dialog-body">
                {move ||match rows.get(){
                    None=>view!{<p>"Chargement…"</p>}.into_any(),
                    Some(Err(e))=>view!{<p class="banner banner-error">{e.message()}</p>}.into_any(),
                    Some(Ok(list)) if list.is_empty()=>view!{<p>"Installez un kit ou enregistrez une page comme modèle dans l’éditeur."</p>}.into_any(),
                    Some(Ok(list))=>list.into_iter().map(|t|{
                        let key=t.key.clone();
                        let show=t.key.clone();
                        let active=Memo::new(move |_|preview.get().as_ref()==Some(&show));
                        let toggle=t.key.clone();
                        let fields=serde_json::Value::Object(t.document.fields).to_string();
                        view!{<div class="template-row"><div class="grow"><strong>{t.name}</strong><p class="xs muted">{format!("{} · {}",t.content_type,t.sections.join(" · "))}</p></div>
                            <button class="btn btn-sm" aria-expanded=move ||active.get().to_string() on:click=move |_|preview.set((!active.get_untracked()).then(||toggle.clone()))>{move ||if active.get(){"Masquer"}else{"Aperçu"}}</button>
                            <button class="btn btn-sm" disabled=move ||!can(&space.get(),"content:write") on:click=move |_|remove(t.key.clone())>
                                {move ||if confirm.get().as_ref()==Some(&key){"Confirmer"}else{"Supprimer"}}</button></div>
                            {move ||active.get().then(||{let doc=fields.clone();view!{<PagePreview space=slug.get() fields=Signal::derive(move ||doc.clone())/>}})}}
                    }).collect::<Vec<_>>().into_any()
                }}
                </div>
            </Modal>
        })}
    }
}
