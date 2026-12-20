//! Agents: MCP connection, tokens, publication policy, publication requests (approval
//! bound to the revision hash) and MCP activity.
use crate::api;
use crate::app::{TopBar, current_space, refresh_session, space_slug};
use crate::state::{can, state};
use crate::ui::{Loading, copy_to_clipboard, relative};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

#[component]
pub fn Agents() -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let space = current_space();
    let reload = RwSignal::new(0);
    let requests = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move {
            api::get::<Vec<PublicationRequestDto>>(&format!("spaces/{s}/publication-requests"))
                .await
        }
    });
    let activity = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move {
            api::get::<Page<AuditEventDto>>(&format!("spaces/{s}/audit?actor=mcp&limit=30"))
                .await
                .map(|p| p.data)
                .unwrap_or_default()
        }
    });
    let decide = move |id: uuid::Uuid, decision: &'static str, publish: bool| {
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::post::<_, PublicationRequestDto>(
                &format!("spaces/{s}/publication-requests/{id}/decision"),
                &DecidePublicationRequest {
                    decision: decision.into(),
                    publish,
                },
            )
            .await
            {
                Ok(r) => {
                    st.toast(format!("Demande {}", r.status));
                    reload.update(|n| *n += 1);
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    let set_policy = move |p: String| {
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::patch::<_, SpaceDto>(
                &format!("spaces/{s}"),
                &UpdateSpaceRequest {
                    agent_publish_policy: Some(p),
                    ..Default::default()
                },
            )
            .await
            {
                Ok(_) => {
                    refresh_session().await;
                    st.toast("Politique mise à jour");
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    let origin = web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default();
    let mcp_url = format!("{origin}/mcp");
    let claude_cmd = format!(
        "claude mcp add --transport http epiccms {mcp_url} --header \"Authorization: Bearer ecms_mcp_…\""
    );
    let claude_cmd2 = claude_cmd.clone();
    view! {
        <TopBar title="Agents"/>
        <div class="page"><div class="page-narrow stack-6">
            <div class="grid-2">
                <section class="card"><div class="card-head"><h3>"Connexion MCP"</h3><span class="badge badge-info plain">"Streamable HTTP"</span></div><div class="card-body">
                    <dl class="kv"><dt>"Point d'accès"</dt><dd class="mono small">{mcp_url.clone()}</dd><dt>"Authentification"</dt><dd class="small">"Authorization: Bearer <jeton MCP>"</dd></dl>
                    <pre class="textarea code" style="white-space:pre-wrap;min-height:auto;margin-top:12px">{claude_cmd}</pre>
                    <button class="btn btn-sm" style="margin-top:8px" on:click=move |_| copy_to_clipboard(&claude_cmd2)>"Copier la commande"</button>
                    <p class="help" style="margin-top:10px">"Les agents utilisent les mêmes services, validations et permissions que l'API REST. Le contenu éditorial leur est présenté comme donnée non fiable."</p>
                </div></section>
                <section class="card"><div class="card-head"><h3>"Publication par les agents"</h3></div><div class="card-body">
                    <div class="col">
                        {[("forbidden", "Interdite", "Les agents préparent des brouillons et demandent la publication."), ("approval_required", "Sur approbation", "Publication possible après approbation humaine de la révision exacte (hash)."), ("allowed", "Autorisée", "Comptes dédiés avec le scope content:publish.")].into_iter().map(|(k, l, d)| view! {
                            <label class="check" style="align-items:flex-start"><input type="radio" name="policy" disabled=move || !can(&space.get(), "members:write") prop:checked=move || space.get().is_some_and(|s| s.agent_publish_policy == k) on:change=move |_| set_policy(k.into())/>
                                <span><strong>{l}</strong><br/><span class="xs muted">{d}</span></span></label>
                        }).collect::<Vec<_>>()}
                    </div>
                </div></section>
            </div>
            <section class="card"><div class="card-head"><h3>"Demandes de publication"</h3></div>
                <Suspense fallback=|| view! { <Loading/> }>
                {move || requests.get().map(|r| match r {
                    Err(e) => view! { <div class="banner banner-error" style="margin:16px">{e.message()}</div> }.into_any(),
                    Ok(list) if list.is_empty() => view! { <p class="muted small" style="padding:16px 20px">"Aucune demande."</p> }.into_any(),
                    Ok(list) => { let s = slug.get(); view! {
                        <table class="table" data-testid="requests"><thead><tr><th>"Contenu"</th><th>"Révision"</th><th>"Demandé par"</th><th>"État"</th><th>"Expire"</th><th></th></tr></thead><tbody>
                        {list.into_iter().map(|r| { let id = r.id; let pending = r.status == "pending"; view! {
                            <tr><td><a href=format!("/s/{s}/edit/{}?locale={}", r.content_id, r.locale)><strong>{r.content_name.clone()}</strong></a><div class="xs muted">{r.note.clone().unwrap_or_default()}</div></td>
                                <td class="small">{format!("rév. {} · ", r.revision)}<code class="xs">{r.content_hash[..12].to_string()}</code></td>
                                <td class="small"><span class="tag">{r.requested_by_kind.clone()}</span>" "{r.requested_by.clone()}</td>
                                <td><span class="badge plain">{r.status.clone()}</span></td><td class="small muted">{r.expires_at.format(time::macros::format_description!("[day]/[month] [hour]:[minute]")).unwrap_or_default()}</td>
                                <td class="row">{pending.then(|| view! {
                                    <button class="btn btn-sm btn-success" disabled=move || !can(&space.get(), "content:publish") on:click=move |_| decide(id, "approve", false)>"Approuver"</button>
                                    <button class="btn btn-sm" disabled=move || !can(&space.get(), "content:publish") on:click=move |_| decide(id, "approve", true)>"Approuver et publier"</button>
                                    <button class="btn btn-sm btn-danger" disabled=move || !can(&space.get(), "content:publish") on:click=move |_| decide(id, "reject", false)>"Refuser"</button>
                                })}</td></tr>
                        }}).collect::<Vec<_>>()}
                        </tbody></table>
                    }.into_any() }
                })}
                </Suspense>
            </section>
            <crate::pages::settings::Tokens kind_filter=Some("mcp")/>
            <section class="card"><div class="card-head"><h3>"Activité MCP"</h3></div>
                <ul class="list small">{move || activity.get().map(|list| list.into_iter().map(|a| view! {
                    <li class="list-item"><span class="tag">"MCP"</span><span class="grow">{format!("{} — {}", a.actor, a.action)}</span><span class="xs faint">{relative(&a.created_at)}</span></li>
                }).collect::<Vec<_>>())}</ul>
            </section>
        </div></div>
    }
}
