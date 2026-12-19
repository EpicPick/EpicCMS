//! Space creation and template designation.
use crate::{
    api,
    app::{current_space, refresh_session},
    state::state,
    ui::Modal,
};
use epiccms_shared_contracts::*;
use leptos::{prelude::*, task::spawn_local};

#[component]
pub fn TemplateSwitch() -> impl IntoView {
    let space = current_space();
    let pending = RwSignal::new(None::<bool>);
    let change = move |ev: leptos::ev::Event| {
        let Some(s) = space.get_untracked() else {
            return;
        };
        let enabled = event_target_checked(&ev);
        pending.set(Some(enabled));
        spawn_local(async move {
            match api::send::<_, SpaceDto>(
                gloo_net::http::Method::PUT,
                &format!("spaces/{}/template", s.slug),
                &serde_json::json!({"isTemplate":enabled}),
            )
            .await
            {
                Ok(_) => {
                    refresh_session().await;
                    state().toast("Statut du modèle mis à jour");
                }
                Err(e) => state().error(e.message()),
            }
            pending.set(None);
        });
    };
    view! {
        <div class="field" style="margin-top:var(--ec-sp-6)">
            <label class="label"><input type="checkbox" on:change=change
                disabled=move || pending.get().is_some() || !space.get().is_some_and(|s|matches!(s.role.as_deref(),Some("owner"|"admin")))
                prop:checked=move ||pending.get().unwrap_or_else(||space.get().is_some_and(|s|s.is_template))/>" Modèle d’espace"</label>
            <span class="help">"Proposer cet espace aux administrateurs de l’instance à la création d’un projet."</span>
        </div>
    }
}

#[component]
pub fn NewSpace() -> impl IntoView {
    let st = state();
    let open = RwSignal::new(false);
    view! {
        {move ||st.session.with(|s|s.as_ref().is_some_and(|s|s.user.is_instance_admin)).then(||view!{
            <button class="nav-link" on:click=move |_|open.set(true)>"＋ Nouvel espace"</button>
        })}
        {move ||open.get().then(||view!{<SpaceDialog close=Callback::new(move |_|open.set(false))/>})}
    }
}

#[component]
fn SpaceDialog(close: Callback<()>) -> impl IntoView {
    let spaces = state()
        .session
        .get_untracked()
        .map(|s| s.spaces)
        .unwrap_or_default();
    let name = RwSignal::new(String::new());
    let org = RwSignal::new(String::new());
    let locales = RwSignal::new("fr-FR".to_owned());
    let source = RwSignal::new(String::new());
    let include = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let name = name.get_untracked();
        let src = source.get_untracked();
        let organization = org.get_untracked();
        let locales = locales
            .get_untracked()
            .split(',')
            .map(|l| l.trim().to_owned())
            .collect();
        let include_contents = include.get_untracked();
        spawn_local(async move {
            let result = if src.is_empty() {
                api::post::<_, SpaceDto>(
                    "spaces",
                    &CreateSpaceRequest {
                        name,
                        organization,
                        locales,
                        ..Default::default()
                    },
                )
                .await
            } else {
                api::post::<_, DuplicateSpaceResult>(
                    &format!("spaces/{src}/duplicate"),
                    &DuplicateSpaceRequest {
                        name,
                        slug: None,
                        include_contents,
                    },
                )
                .await
                .map(|r| r.space)
            };
            match result {
                Ok(s) => {
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().set_href(&format!("/s/{}", s.slug));
                    }
                }
                Err(e) => {
                    error.set(Some(e.message()));
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <Modal title="Nouvel espace" on_close=Callback::new(move |_|if !busy.get_untracked(){close.run(())})>
            <form class="template-form" on:submit=submit>
                <div class="dialog-body">
                    <label class="field"><span class="label">"Nom du nouvel espace"</span><input class="input" required maxlength="120" on:input=move |ev|name.set(event_target_value(&ev))/></label>
                    <label class="field"><span class="label">"Point de départ"</span>
                        <select class="select" on:change=move |ev|{source.set(event_target_value(&ev));include.set(false)}>
                            <option value="">"Espace vide"</option>
                            <optgroup label="Partir d’un modèle">{spaces.iter().filter(|s|s.is_template).map(|s|view!{<option value=s.slug.clone()>{s.name.clone()}</option>}).collect::<Vec<_>>()}</optgroup>
                            <optgroup label="Dupliquer un espace">{spaces.iter().filter(|s|!s.is_template).map(|s|view!{<option value=s.slug.clone()>{s.name.clone()}</option>}).collect::<Vec<_>>()}</optgroup>
                        </select>
                    </label>
                    {move ||if source.get().is_empty(){view!{
                        <label class="field"><span class="label">"Organisation"</span><input class="input" required prop:value=move ||org.get() on:input=move |ev|org.set(event_target_value(&ev))/></label>
                        <label class="field"><span class="label">"Langues, séparées par des virgules"</span><input class="input" required prop:value=move ||locales.get() on:input=move |ev|locales.set(event_target_value(&ev))/></label>
                    }.into_any()}else{view!{
                        <p class="help">"La copie conserve l’organisation, les composants, les modèles, les langues, les consignes, la politique de publication et le circuit de validation. Les accès et l’aperçu restent à configurer."</p>
                        <label class="field"><span><input type="checkbox" prop:checked=move ||include.get() on:change=move |ev|include.set(event_target_checked(&ev))/ >" Inclure les brouillons et les médias"</span></label>
                    }.into_any()}}
                    {move ||error.get().map(|e|view!{<p class="banner banner-error">{e}</p>})}
                </div>
                <div class="dialog-foot"><button type="submit" class="btn btn-primary" disabled=move ||busy.get() || name.get().trim().is_empty()>
                    {move ||if busy.get(){"Création…"}else if source.get().is_empty(){"Créer l’espace"}else{"Dupliquer"}}
                </button></div>
            </form>
        </Modal>
    }
}
