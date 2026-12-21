//! Answers received by the forms of the site.
use crate::api;
use crate::app::{TopBar, current_space, space_slug};
use crate::state::{self, state};
use crate::ui::{Confirm, Empty, Icon, Loading, relative};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

#[component]
pub fn Submissions() -> impl IntoView {
    let slug = space_slug();
    let refresh = RwSignal::new(0u32);
    let selected = RwSignal::new(None::<Uuid>);
    let forms = LocalResource::new(move || {
        refresh.get();
        let url = format!("spaces/{}/forms", slug.get());
        async move { api::get::<Vec<FormDto>>(&url).await }
    });
    view! {
        <TopBar title="Réponses"/>
        <div class="page"><div class="page-narrow stack-4">
            <Transition fallback=|| view! { <Loading/> }>
            {move || forms.get().map(|r| match r {
                Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
                Ok(list) if list.is_empty() => view! { <Empty title="Aucune réponse pour l’instant" text="Ajoutez le bloc « Formulaire » à une page et publiez-la : les messages des visiteurs arriveront ici."/> }.into_any(),
                Ok(list) => {
                    let current = selected.get().filter(|id| list.iter().any(|f| f.block_id == *id)).unwrap_or(list[0].block_id);
                    let form = list.iter().find(|f| f.block_id == current).cloned();
                    view! {
                        <div class="row" style="flex-wrap:wrap" role="group" aria-label="Formulaires">
                            {list.into_iter().map(|f| { let id = f.block_id; view! {
                                <button class="btn" aria-pressed=(id == current).to_string() class:btn-primary=id == current on:click=move |_| selected.set(Some(id))>
                                    {f.name}{(f.unread > 0).then(|| view! { <span class="tag">{format!("{} non lue{}", f.unread, if f.unread > 1 { "s" } else { "" })}</span> })}
                                </button>
                            }}).collect::<Vec<_>>()}
                        </div>
                        {form.map(|f| view! { <Answers form=f refresh/> })}
                    }.into_any()
                }
            })}
            </Transition>
        </div></div>
    }
}

#[component]
fn Answers(form: FormDto, refresh: RwSignal<u32>) -> impl IntoView {
    let slug = space_slug();
    let id = form.block_id;
    let cursor = RwSignal::new(None::<String>);
    let deleting = RwSignal::new(None::<Uuid>);
    let removable = state::can(&current_space().get_untracked(), "content:destructive");
    let rows = LocalResource::new(move || {
        refresh.track();
        let mut url = format!("spaces/{}/forms/submissions?form={id}&limit=30", slug.get());
        if let Some(c) = cursor.get() {
            url.push_str(&format!("&cursor={}", api::enc(&c)));
        }
        async move { api::get::<Page<SubmissionDto>>(&url).await }
    });
    let toggle = move |s: Uuid, read: bool| {
        let url = format!("spaces/{}/forms/submissions/{s}", slug.get_untracked());
        spawn_local(async move {
            let body = serde_json::json!({ "read": read });
            match api::patch::<_, serde_json::Value>(&url, &body).await {
                Ok(_) => refresh.update(|n| *n += 1),
                Err(e) => state().error(e.message()),
            }
        });
    };
    view! {
        <section class="card" data-testid="answers">
            <div class="toolbar"><strong>{form.name.clone()}</strong>
                <a class="small" href=format!("/s/{}/edit/{}", slug.get_untracked(), form.content_id)>{form.path.clone()}</a>
                <span class="small muted">{format!("{} réponse{}", form.total, if form.total > 1 { "s" } else { "" })}</span><span class="spacer"></span>
                <a class="btn btn-sm" download href=format!("/api/v1/spaces/{}/forms/{id}/export", slug.get_untracked())>"Exporter en CSV"</a></div>
            <Transition fallback=|| view! { <Loading/> }>
            {move || rows.get().map(|r| match r {
                Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
                Ok(p) => { let next = p.next_cursor.clone(); view! {
                    {p.data.into_iter().map(|s| { let (sid, read) = (s.id, s.read); view! {
                        <article class="answer" class:unread=!read data-testid="answer">
                            <header class="row"><span class="small muted">{relative(&s.created_at)}{format!(" · {}", s.created_at.format(&Rfc3339).unwrap_or_default().chars().take(16).collect::<String>().replace('T', " "))}</span><span class="spacer"></span>
                                <button class="btn btn-sm btn-ghost" on:click=move |_| toggle(sid, !read)>{if read { "Marquer non lue" } else { "Marquer comme lue" }}</button>
                                {removable.then(|| view! { <button class="btn btn-sm btn-ghost btn-icon" aria-label="Supprimer la réponse" on:click=move |_| deleting.set(Some(sid))><Icon name="trash" class="nav-icon"/></button> })}
                            </header>
                            <dl>{s.answers.into_iter().map(|a| view! { <dt>{a.label}</dt><dd>{a.value}</dd> }).collect::<Vec<_>>()}</dl>
                        </article>
                    }}).collect::<Vec<_>>()}
                    <div class="toolbar">{move || cursor.get().is_some().then(|| view! { <button class="btn btn-sm" on:click=move |_| cursor.set(None)>"Plus récentes"</button> })}
                        {next.map(|n| view! { <button class="btn btn-sm" on:click=move |_| cursor.set(Some(n.clone()))>"Plus anciennes"</button> })}</div>
                }.into_any() }
            })}
            </Transition>
        </section>
        {move || deleting.get().map(|s| view! {
            <Confirm title="Supprimer la réponse ?" message="Cette suppression est définitive.".to_string() confirm_label="Supprimer"
                on_confirm=Callback::new(move |_| {
                    deleting.set(None);
                    let url = format!("spaces/{}/forms/submissions/{s}", slug.get_untracked());
                    spawn_local(async move {
                        if let Err(e) = api::delete(&url).await { state().error(e.message()); }
                        refresh.update(|n| *n += 1);
                    });
                }) on_cancel=Callback::new(move |_| deleting.set(None))/>
        })}
    }
}
