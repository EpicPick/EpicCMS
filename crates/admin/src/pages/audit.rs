//! Audit log (append-only) with filters by actor kind and action.
use crate::api;
use crate::app::{TopBar, space_slug};
use crate::ui::{Loading, relative};
use epiccms_shared_contracts::*;
use leptos::prelude::*;

#[component]
pub fn Audit() -> impl IntoView {
    let slug = space_slug();
    let actor = RwSignal::new(String::new());
    let action = RwSignal::new(String::new());
    let cursor = RwSignal::new(None::<String>);
    let data = LocalResource::new(move || {
        let mut q = format!("spaces/{}/audit?limit=50", slug.get());
        if !actor.get().is_empty() {
            q.push_str(&format!("&actor={}", actor.get()));
        }
        if !action.get().is_empty() {
            q.push_str(&format!("&action={}", api::enc(&action.get())));
        }
        if let Some(c) = cursor.get() {
            q.push_str(&format!("&cursor={}", api::enc(&c)));
        }
        async move { api::get::<Page<AuditEventDto>>(&q).await }
    });
    view! {
        <TopBar title="Journal d'audit"/>
        <div class="page"><div class="page-narrow">
            <section class="card">
                <div class="toolbar">
                    <select class="select" style="width:180px" aria-label="Acteur" on:change=move |ev| { actor.set(event_target_value(&ev)); cursor.set(None); }>
                        <option value="">"Tous les acteurs"</option><option value="user">"Humains"</option><option value="api">"API"</option><option value="mcp">"Agents MCP"</option><option value="system">"Système"</option>
                    </select>
                    <input class="input grow" placeholder="Préfixe d'action (ex. content.)" prop:value=move || action.get() on:input=move |ev| { action.set(event_target_value(&ev)); cursor.set(None); }/>
                </div>
                <Transition fallback=|| view! { <Loading/> }>
                {move || data.get().map(|r| match r {
                    Err(e) => view! { <div class="banner banner-error" style="margin:16px">{e.message()}</div> }.into_any(),
                    Ok(p) => { let next = p.next_cursor.clone(); view! {
                        <table class="table" data-testid="audit-table"><thead><tr><th>"Date"</th><th>"Acteur"</th><th>"Action"</th><th>"Cible"</th><th>"Détails"</th><th>"Requête"</th></tr></thead><tbody>
                        {p.data.into_iter().map(|e| view! {
                            <tr><td class="small muted">{relative(&e.created_at)}</td><td class="small"><span class="tag">{e.actor_kind.clone()}</span>" "{e.actor.clone()}</td>
                                <td class="mono small">{e.action.clone()}</td><td class="mono xs">{e.target_id.map(|t| t.to_string()[..8].to_string()).unwrap_or_default()}</td>
                                <td class="mono xs truncate" style="max-width:280px">{e.changes.to_string()}</td><td class="mono xs">{e.request_id.clone().map(|r| r.chars().take(8).collect::<String>()).unwrap_or_default()}</td></tr>
                        }).collect::<Vec<_>>()}
                        </tbody></table>
                        <div class="toolbar" style="border-top:1px solid var(--ec-border)"><span class="spacer"></span>
                            <button class="btn btn-sm" on:click=move |_| cursor.set(None)>"Plus récents"</button>
                            <button class="btn btn-sm" disabled=next.is_none() on:click=move |_| cursor.set(next.clone())>"Suivant"</button></div>
                    }.into_any() }
                })}
                </Transition>
            </section>
        </div></div>
    }
}
