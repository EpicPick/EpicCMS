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
    let source = RwSignal::new("@starter".to_string());
    let starter = RwSignal::new("vitrine".to_string());
    let catalog = LocalResource::new(|| async {
        api::get::<Vec<ProjectTemplate>>("project-templates").await
    });
    let fresh = Memo::new(move |_| matches!(source.get().as_str(), "" | "@starter"));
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
        let project = starter.get_untracked();
        let organization = org.get_untracked();
        let locales = locales
            .get_untracked()
            .split(',')
            .map(|l| l.trim().to_owned())
            .collect();
        let include_contents = include.get_untracked();
        spawn_local(async move {
            let result = if src.is_empty() || src == "@starter" {
                let path = if src.is_empty() {
                    "spaces".to_owned()
                } else {
                    format!("project-templates/{project}/create")
                };
                api::post::<_, SpaceDto>(
                    &path,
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
        <Modal title="Nouvel espace" wide=true on_close=Callback::new(move |_|if !busy.get_untracked(){close.run(())})>
            <form class="template-form" on:submit=submit>
                <div class="dialog-body project-layout">
                  <div>
                    <label class="field"><span class="label">"Nom du nouvel espace"</span><input class="input" required maxlength="120" on:input=move |ev|name.set(event_target_value(&ev))/></label>
                    <label class="field"><span class="label">"Point de départ"</span>
                        <select class="select" on:change=move |ev|{source.set(event_target_value(&ev));include.set(false)}>
                            <option value="@starter">"Modèles EpicCMS"</option>
                            <option value="">"Espace vide"</option>
                            <optgroup label="Partir d’un modèle">{spaces.iter().filter(|s|s.is_template).map(|s|view!{<option value=s.slug.clone()>{s.name.clone()}</option>}).collect::<Vec<_>>()}</optgroup>
                            <optgroup label="Dupliquer un espace">{spaces.iter().filter(|s|!s.is_template).map(|s|view!{<option value=s.slug.clone()>{s.name.clone()}</option>}).collect::<Vec<_>>()}</optgroup>
                        </select>
                    </label>
                    {move ||(source.get()=="@starter").then(||match catalog.get(){
                        None=>view!{<p class="help">"Chargement des modèles…"</p>}.into_any(),
                        Some(Err(e))=>view!{<p class="banner banner-error">{e.message()}</p>}.into_any(),
                        Some(Ok(list))=>view!{
                            <div class="template-grid project-options" role="group" aria-label="Modèles EpicCMS">
                            {list.into_iter().map(|t|{
                                let key=t.key.clone();
                                let fields=t.pages.first().map(|p|p.fields.to_string()).unwrap_or_default();
                                view!{<button type="button" aria-pressed=move ||(starter.get()==key).to_string() on:click=move |_|starter.set(t.key.clone())>
                                    <epic-template-preview class="template-thumb" aria-hidden="true" data-fields=fields></epic-template-preview>
                                    <span><strong>{t.name}</strong><br/><span class="xs muted">{format!("{} brouillons",t.pages.len())}</span></span>
                                </button>}
                            }).collect::<Vec<_>>()}
                            </div>
                            <p class="help">"Kit de composants et 7 modèles de pages inclus."</p>
                        }.into_any()
                    })}
                    {move ||if fresh.get(){view!{
                        <label class="field"><span class="label">"Organisation"</span><input class="input" required prop:value=move ||org.get() on:input=move |ev|org.set(event_target_value(&ev))/></label>
                        <label class="field"><span class="label">"Langues, séparées par des virgules"</span><input class="input" required prop:value=move ||locales.get() on:input=move |ev|locales.set(event_target_value(&ev))/></label>
                    }.into_any()}else{view!{
                        <p class="help">"La copie conserve l’organisation, les composants, les modèles, les langues, les consignes, la politique de publication et le circuit de validation. Les accès et l’aperçu restent à configurer."</p>
                        <label class="field"><span><input type="checkbox" prop:checked=move ||include.get() on:change=move |ev|include.set(event_target_checked(&ev))/ >" Inclure les brouillons et les médias"</span></label>
                    }.into_any()}}
                    {move ||error.get().map(|e|view!{<p class="banner banner-error">{e}</p>})}
                  </div>
                  {move ||match source.get().as_str(){
                    "@starter"=>catalog.get().and_then(Result::ok).and_then(|list|list.into_iter().find(|t|t.key==starter.get())).map(|t|view!{
                        <BrowsePages pages=t.pages space=String::new()/>
                    }).into_any(),
                    ""=>view!{<p class="muted">"L’espace vide ne contient ni composants ni pages. Vous pourrez installer le kit depuis Composants."</p>}.into_any(),
                    slug=>view!{<SpaceSamples slug=slug.to_string()/>}.into_any(),
                  }}
                </div>
                <div class="dialog-foot"><button type="submit" class="btn btn-primary" disabled=move ||busy.get() || name.get().trim().is_empty() || (source.get()=="@starter" && !matches!(catalog.get(),Some(Ok(_))))>
                    {move ||if busy.get(){"Création…"}else if source.get()=="@starter"{"Créer avec ce modèle"}else if source.get().is_empty(){"Créer l’espace"}else{"Dupliquer"}}
                </button></div>
            </form>
        </Modal>
    }
}

#[component]
fn SpaceSamples(slug: String) -> impl IntoView {
    let space = slug.clone();
    let list = LocalResource::new(move || {
        let path = format!("spaces/{slug}/templates");
        async move { api::get::<Vec<TemplateDto>>(&path).await }
    });
    move || {
        match list.get(){
        None=>view!{<p class="help">"Chargement…"</p>}.into_any(),
        Some(Err(e))=>view!{<p class="banner banner-error">{e.message()}</p>}.into_any(),
        Some(Ok(rows)) if rows.is_empty()=>view!{<p class="help">"Cet espace ne contient aucun modèle de page. Choisissez Modèles EpicCMS pour explorer les exemples intégrés."</p>}.into_any(),
        Some(Ok(rows))=>{
            let pages=rows.into_iter().map(|t|PageSample{key:t.key,name:t.name,fields:serde_json::Value::Object(t.document.fields)}).collect::<Vec<_>>();
            view!{<BrowsePages pages=pages space=space.clone()/>}.into_any()
        }
    }
    }
}

#[component]
fn BrowsePages(pages: Vec<PageSample>, space: String) -> impl IntoView {
    let index = RwSignal::new(0usize);
    let labels=pages.iter().enumerate().map(|(i,p)|view!{
        <button type="button" class="btn btn-sm" aria-pressed=move ||(index.get()==i).to_string() on:click=move |_|index.set(i)>{p.name.clone()}</button>
    }).collect::<Vec<_>>();
    let heading = if space.is_empty() {
        "Pages incluses"
    } else {
        "Modèles de pages de cet espace"
    };
    view! {
        <div class="preview-panel">
            <strong>{heading}</strong>
            <div class="sample-pages" role="group" aria-label=heading>{labels}</div>
            <crate::templates::PagePreview space=space fields=Signal::derive(move ||pages[index.get()].fields.to_string())/>
        </div>
    }
}
