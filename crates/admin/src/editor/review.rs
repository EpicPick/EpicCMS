//! Client review: secret links, comments left on blocks, and the client's answer.
use super::model::Model;
use crate::{
    api,
    state::state,
    ui::{Modal, copy_to_clipboard, relative},
};
use epiccms_shared_contracts::*;
use leptos::{prelude::*, task::spawn_local};
use uuid::Uuid;

#[component]
pub fn ReviewButton(model: Model) -> impl IntoView {
    let open = RwSignal::new(false);
    let refresh = RwSignal::new(0u32);
    let links = LocalResource::new(move || {
        refresh.get();
        let ready = model.meta.with(Option::is_some);
        let url = format!(
            "spaces/{}/contents/{}/reviews?locale={}",
            model.slug(),
            model.content_id,
            api::enc(&model.locale.get())
        );
        async move {
            if ready {
                api::get::<Vec<ReviewLinkDto>>(&url).await
            } else {
                Ok(vec![])
            }
        }
    });
    let pending = move || {
        links
            .get()
            .and_then(Result::ok)
            .into_iter()
            .flatten()
            .flat_map(|l| l.comments)
            .filter(|c| !c.resolved)
            .count()
    };
    view! {
        <button class="btn btn-sm" data-testid="client-review" disabled=move || model.meta.with(Option::is_none) on:click=move |_| { open.set(true); refresh.update(|n| *n += 1); }>
            "Relecture"{move || (pending() > 0).then(|| view! { <span class="tag">{pending()}</span> })}
        </button>
        {move || open.get().then(|| view! {
            <Modal title="Relecture client" on_close=Callback::new(move |()| open.set(false))>
                <Links model links refresh open/>
            </Modal>
        })}
    }
}

#[component]
fn Links(
    model: Model,
    links: LocalResource<api::ApiResult<Vec<ReviewLinkDto>>>,
    refresh: RwSignal<u32>,
    open: RwSignal<bool>,
) -> impl IntoView {
    let label = RwSignal::new(String::new());
    let days = RwSignal::new(14u16);
    let created = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let base = move || {
        format!(
            "spaces/{}/contents/{}/reviews",
            model.slug(),
            model.content_id
        )
    };
    let writable = model.can("content:write");
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        busy.set(true);
        let req = CreateReviewLinkRequest {
            label: label.get_untracked(),
            locale: Some(model.locale.get_untracked()),
            days: days.get_untracked(),
        };
        let url = base();
        spawn_local(async move {
            match api::post::<_, ReviewLinkDto>(&url, &req).await {
                Ok(l) => {
                    created.set(l.url);
                    label.set(String::new());
                }
                Err(e) => state().error(e.message()),
            }
            busy.set(false);
            refresh.update(|n| *n += 1);
        });
    };
    let run = move |request: Request| {
        let base = base();
        spawn_local(async move {
            let result = match request {
                Request::Revoke(id) => api::delete(&format!("{base}/{id}")).await,
                Request::Resolve(id, resolved) => api::patch::<_, serde_json::Value>(
                    &format!("{base}/comments/{id}"),
                    &serde_json::json!({ "resolved": resolved }),
                )
                .await
                .map(|_| ()),
            };
            if let Err(e) = result {
                state().error(e.message());
            }
            refresh.update(|n| *n += 1);
        });
    };
    view! {
        <div class="dialog-body stack-4">
            <p class="muted small">"Votre client ouvre ce brouillon sur le vrai site, sans compte. Il commente et répond ; il ne peut ni modifier ni publier."</p>
            {writable.then(|| view! {
                <form class="row" style="align-items:flex-end" on:submit=submit>
                    <label class="field grow"><span class="label">"Pour qui ?"</span><input class="input" required maxlength="120" placeholder="Atelier Dupont" prop:value=move || label.get() on:input=move |ev| label.set(event_target_value(&ev))/></label>
                    <label class="field"><span class="label">"Valable"</span><select class="select" on:change=move |ev| days.set(event_target_value(&ev).parse().unwrap_or(14))>
                        <option value="7">"7 jours"</option><option value="14" selected>"14 jours"</option><option value="30">"30 jours"</option><option value="90">"90 jours"</option></select></label>
                    <button class="btn btn-primary" disabled=move || busy.get() || label.get().trim().is_empty()>"Créer le lien"</button>
                </form>
            })}
            {move || created.get().map(|url| { let copy = url.clone(); view! {
                <div class="banner banner-info" data-testid="review-url"><code class="truncate grow">{url}</code>
                    <button class="btn btn-sm" on:click=move |_| { copy_to_clipboard(&copy); state().toast("Lien copié"); }>"Copier"</button></div>
                <p class="help">"Copiez-le maintenant : il ne sera plus affiché."</p>
            }})}
            {move || match links.get() {
                None => ().into_any(),
                Some(Err(e)) => view! { <p role="alert">{e.message()}</p> }.into_any(),
                Some(Ok(list)) => list.into_iter().map(|l| { let id = l.id; view! {
                    <section class="card card-body" data-testid="review-link">
                        <div class="row"><strong class="grow">{l.label}</strong>
                            {l.decision.map(|d| {
                                let old = d.revision != model.version.get();
                                let (text, class) = if d.decision == "approved" { ("Validé", "badge badge-published") } else { ("Modifications demandées", "badge badge-warn") };
                                view! { <span class=class title=format!("Par {}, sur la révision {}", d.by, d.revision)>{text}{old.then_some(" · version précédente")}</span> }
                            })}
                            {l.expired.then(|| view! { <span class="badge">"Expiré"</span> })}
                            {writable.then(|| view! { <button class="btn btn-sm btn-ghost" on:click=move |_| run(Request::Revoke(id))>"Supprimer"</button> })}
                        </div>
                        <ul class="list">{l.comments.into_iter().map(|c| { let (cid, resolved, block) = (c.id, c.resolved, c.block_id); view! {
                            <li class="list-item" style:opacity=if resolved { ".6" } else { "1" }><div class="grow"><strong>{c.author}</strong><span class="small muted">{format!(" · rév. {} · {}", c.revision, relative(&c.created_at))}</span>
                                <p style="white-space:pre-wrap;overflow-wrap:anywhere">{c.message}</p>
                                {block.filter(|b| model.block(*b).is_some()).map(|b| view! { <button class="link-btn small" on:click=move |_| { model.select(Some(b), true); open.set(false); }>"Voir la section"</button> })}</div>
                                {writable.then(|| view! { <button class="btn btn-sm" on:click=move |_| run(Request::Resolve(cid, !resolved))>{if resolved { "Rouvrir" } else { "Traité" }}</button> })}
                            </li>
                        }}).collect::<Vec<_>>()}</ul>
                    </section>
                }}).collect::<Vec<_>>().into_any(),
            }}
        </div>
    }
}

enum Request {
    Revoke(Uuid),
    Resolve(Uuid, bool),
}
