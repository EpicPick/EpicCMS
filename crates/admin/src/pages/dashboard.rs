//! Home: recent contents, drafts, publications, agent requests, failing jobs, activity.
use crate::api;
use crate::app::{TopBar, space_slug};
use crate::ui::{Loading, relative, state_badge, type_initials};
use epiccms_shared_contracts::{DashboardDto, DiscussionEvent};
use leptos::prelude::*;

pub(crate) fn event_label(kind: &str) -> &'static str {
    match kind {
        "assign" => "Attribution",
        "correction" => "Correction demandée",
        "resolved" => "Correction terminée",
        "transition" => "Décision",
        "comment" => "Commentaire",
        _ => "Événement",
    }
}

#[component]
fn Notifications() -> impl IntoView {
    let slug = space_slug();
    let refresh = RwSignal::new(0u32);
    let notices = LocalResource::new(move || {
        refresh.get();
        let path = format!("spaces/{}/notifications", slug.get());
        async move { api::get::<Vec<DiscussionEvent>>(&path).await }
    });
    view! {
        {move ||{
            let list=notices.get()?.ok()?;
            (!list.is_empty()).then(||view!{
                <section class="card"><div class="card-head"><h3>"Notifications"</h3></div>
                <ul class="list">{list.into_iter().map(|e|{
                    let url=format!("spaces/{}/notifications/{}/read",slug.get(),e.id);
                    view!{<li class="list-item">
                        <div class="grow"><a href=format!("/s/{}/edit/{}?locale={}",slug.get(),e.item_id,e.locale)>{format!("{} · {} · {}",e.path,e.locale,event_label(&e.kind))}</a>
                            <div class="small muted">{format!("{} · {}",e.author,relative(&e.created_at))}</div>
                        </div>
                        <button class="btn btn-sm" on:click=move |_|{
                            let url=url.clone();
                            leptos::task::spawn_local(async move{
                                match api::post::<_,serde_json::Value>(&url,&()).await{
                                    Ok(_)=>{refresh.try_update(|n|*n+=1);},
                                    Err(e)=>crate::state::state().error(e.message()),
                                }
                            });
                        }>"Marquer comme lu"</button>
                    </li>}
                }).collect_view()}</ul></section>
            })
        }}
    }
}

#[component]
pub fn Dashboard() -> impl IntoView {
    let slug = space_slug();
    let st = crate::state::state();
    let data = LocalResource::new(move || {
        let s = slug.get();
        async move { api::get::<DashboardDto>(&format!("spaces/{s}/dashboard")).await }
    });
    let user = move || {
        st.session.with(|s| {
            s.as_ref()
                .map(|s| {
                    s.user
                        .display_name
                        .split(' ')
                        .next()
                        .unwrap_or("")
                        .to_string()
                })
                .unwrap_or_default()
        })
    };
    view! {
        <TopBar title="Accueil">
            <a class="btn btn-primary" href=move || format!("/s/{}/contents?new=1", slug.get())>"＋ Nouveau contenu"</a>
        </TopBar>
        <div class="page"><div class="page-narrow stack-6">
            <div class="page-head"><div><h1>"Bonjour " {user}</h1><p class="desc">"Voici l'état de l'espace aujourd'hui."</p></div></div>
            <Notifications/>
            <Suspense fallback=|| view! { <Loading/> }>
            {move || data.get().map(|r| match r {
                Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
                Ok(d) => {
                    let s = slug.get();
                    view! {
                        <div class="grid-4">
                            <div class="card stat stat-accent"><div class="stat-label">"Contenus"</div><div class="stat-value" data-testid="stat-contents">{d.stats.contents}</div><div class="stat-foot">"tous types et locales"</div></div>
                            <div class="card stat stat-warn"><div class="stat-label">"Brouillons non publiés"</div><div class="stat-value">{d.stats.drafts}</div><div class="stat-foot">{format!("{} publiés avec modifications", d.stats.changed)}</div></div>
                            <div class="card stat stat-ok"><div class="stat-label">"Publiés (7 jours)"</div><div class="stat-value">{d.stats.published_week}</div><div class="stat-foot">{format!("{} demande(s) d'agents", d.stats.pending_requests)}</div></div>
                            <div class="card stat stat-bad"><div class="stat-label">"Tâches en erreur"</div><div class="stat-value">{d.stats.failed_jobs}</div><div class="stat-foot">"webhooks en échec définitif"</div></div>
                        </div>
                        <div class="grid-2">
                            <section class="card"><div class="card-head"><h3>"Récemment modifiés"</h3><span class="spacer"></span><a class="small" href=format!("/s/{s}/contents")>"Tout voir"</a></div>
                                {if d.recent.is_empty() { view! { <crate::ui::Empty title="Aucun contenu" text="Créez votre premier contenu pour commencer."/> }.into_any() } else {
                                view! { <ul class="list">{d.recent.into_iter().map(|c| { let href = format!("/s/{s}/edit/{}?locale={}", c.id, c.locale); view! {
                                    <li class="list-item"><span class="type-icon">{type_initials(&c.content_type)}</span>
                                        <div class="grow"><a href=href><strong>{c.name.clone()}</strong></a><div class="xs muted mono">{format!("{} · {}", c.path, c.locale)}</div></div>
                                        {state_badge(&c.state)}<span class="xs faint">{relative(&c.updated_at)}</span></li>
                                }}).collect::<Vec<_>>()}</ul> }.into_any() }}
                            </section>
                            <section class="card"><div class="card-head"><h3>"Propositions des agents"</h3><span class="badge badge-info plain">{format!("{} en attente", d.requests.len())}</span></div>
                                {if d.requests.is_empty() { view! { <p class="muted small" style="padding:16px 20px">"Aucune demande de publication en attente."</p> }.into_any() } else {
                                view! { <ul class="list">{d.requests.into_iter().map(|r| view! {
                                    <li class="list-item"><span class="avatar" style="background:var(--ec-coral-500)">"AI"</span>
                                        <div class="grow"><strong>{r.content_name.clone()}</strong><div class="xs muted">{format!("{} · révision {} · {}", r.requested_by, r.revision, &r.content_hash[..12])}</div></div>
                                        <a class="btn btn-sm" href=format!("/s/{s}/agents")>"Examiner"</a></li>
                                }).collect::<Vec<_>>()}</ul> }.into_any() }}
                                <div class="card-head" style="border-top:1px solid var(--ec-border)"><h3>"Activité"</h3></div>
                                <ul class="list small">{d.activity.into_iter().take(8).map(|a| view! {
                                    <li class="list-item"><span class="tag">{a.actor_kind.to_uppercase()}</span><span class="grow truncate">{format!("{} — {}", a.actor, a.action)}</span><span class="xs faint">{relative(&a.created_at)}</span></li>
                                }).collect::<Vec<_>>()}</ul>
                            </section>
                        </div>
                        {(!d.failures.is_empty()).then(|| view! {
                            <section class="card"><div class="card-head"><h3>"Webhooks en échec"</h3></div>
                                <table class="table"><thead><tr><th>"Événement"</th><th>"Tentatives"</th><th>"Erreur"</th><th>"Date"</th></tr></thead><tbody>
                                {d.failures.into_iter().map(|f| view! { <tr><td class="mono small">{f.event_type}</td><td>{f.attempts}</td><td class="small">{f.last_error.unwrap_or_default()}</td><td class="small muted">{relative(&f.created_at)}</td></tr> }).collect::<Vec<_>>()}
                                </tbody></table></section>
                        })}
                    }.into_any()
                }
            })}
            </Suspense>
        </div></div>
    }
}
