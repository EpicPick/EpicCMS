//! Revision history, structured diff and restore.
use super::model::Model;
use crate::api;
use crate::state::state;
use crate::ui::relative;
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

#[component]
pub fn History(model: Model) -> impl IntoView {
    let reload = RwSignal::new(0);
    let revisions = LocalResource::new(move || {
        reload.track();
        model.version.track();
        let url = format!(
            "spaces/{}/contents/{}/revisions?locale={}",
            model.slug(),
            model.content_id,
            api::enc(&model.locale.get())
        );
        async move {
            api::get::<Vec<RevisionSummaryDto>>(&url)
                .await
                .unwrap_or_default()
        }
    });
    let from = RwSignal::new(None::<i32>);
    let to = RwSignal::new(None::<i32>);
    let diff = LocalResource::new(move || {
        let (f, t) = (from.get(), to.get());
        let url = format!(
            "spaces/{}/contents/{}/compare?locale={}",
            model.slug(),
            model.content_id,
            api::enc(&model.locale.get())
        );
        async move {
            match (f, t) {
                (Some(f), Some(t)) if f != t => {
                    api::get::<CompareResult>(&format!("{url}&from={}&to={}", f.min(t), f.max(t)))
                        .await
                        .ok()
                }
                _ => None,
            }
        }
    });
    let restore = move |n: i32| {
        let slug = model.slug();
        let req = RestoreRequest {
            locale: Some(model.locale.get_untracked()),
            revision: n,
            expected_version: Some(model.version.get_untracked()),
        };
        spawn_local(async move {
            match api::post::<_, SaveRevisionResult>(
                &format!("spaces/{slug}/contents/{}/restore", model.content_id),
                &req,
            )
            .await
            {
                Ok(r) => {
                    state().toast(format!(
                        "Révision {n} restaurée comme révision {}",
                        r.version
                    ));
                    let _ = model.load().await;
                    reload.update(|x| *x += 1);
                }
                Err(e) => state().error(e.message()),
            }
        });
    };
    view! {
        <div class="page" style="overflow:auto"><div class="page-narrow grid-2" style="align-items:start">
            <section class="card"><div class="card-head"><h3>"Historique"</h3><span class="help">"Sélectionnez deux révisions pour les comparer."</span></div>
                <table class="table" data-testid="revisions"><thead><tr><th>"Rév."</th><th>"Auteur"</th><th>"Date"</th><th></th></tr></thead><tbody>
                {move || revisions.get().map(|list| list.into_iter().map(|r| { let n = r.revision; view! {
                    <tr class:selected=move || from.get() == Some(n) || to.get() == Some(n)>
                        <td><strong>{n}</strong>{r.is_draft.then(|| view! { " " <span class="badge badge-draft plain">"brouillon"</span> })}{r.is_published.then(|| view! { " " <span class="badge badge-published plain">"publiée"</span> })}</td>
                        <td class="small"><span class="tag">{r.author_kind.clone()}</span>" "{r.author.clone()}<div class="xs muted">{r.message.clone().unwrap_or_default()}</div></td>
                        <td class="small muted">{relative(&r.created_at)}</td>
                        <td class="row"><button class="btn btn-sm" on:click=move |_| { if from.get_untracked().is_none() || to.get_untracked().is_some() { from.set(Some(n)); to.set(None); } else { to.set(Some(n)); } }>"Comparer"</button>
                            {(!r.is_draft).then(|| view! { <button class="btn btn-sm btn-ghost" disabled=!model.can("content:write") on:click=move |_| restore(n)>"Restaurer"</button> })}</td>
                    </tr>
                }}).collect::<Vec<_>>())}
                </tbody></table>
            </section>
            <section class="card"><div class="card-head"><h3>"Différences"</h3></div><div class="card-body" data-testid="diff">
                {move || match diff.get().flatten() {
                    None => view! { <p class="muted small">"Choisissez deux révisions."</p> }.into_any(),
                    Some(c) => comparison(c).into_any(),
                }}
            </div></section>
        </div></div>
    }
}

pub(crate) fn comparison(c: CompareResult) -> impl IntoView {
    view! {
                        <p><strong>{format!("Révision {} → {}", c.from, c.to)}</strong>" — "{c.summary.clone()}</p>
                        {c.diff.root_fields.iter().map(|f| view! { <div class="diff-line diff-mod">{format!("page.{} : {} → {}", f.field, short(&f.before), short(&f.after))}</div> }).collect::<Vec<_>>()}
                        {c.diff.blocks_added.iter().map(|b| view! { <div class="diff-line diff-add">{format!("+ bloc {} ({})", b.component, &b.id.to_string()[..8])}</div> }).collect::<Vec<_>>()}
                        {c.diff.blocks_removed.iter().map(|b| view! { <div class="diff-line diff-del">{format!("− bloc {} ({})", b.component, &b.id.to_string()[..8])}</div> }).collect::<Vec<_>>()}
                        {c.diff.blocks_moved.iter().map(|b| view! { <div class="diff-line diff-mod">{format!("↕ {} déplacé", b.component)}</div> }).collect::<Vec<_>>()}
                        {c.diff.blocks_changed.iter().flat_map(|b| b.fields.iter().map(move |f| view! { <div class="diff-line diff-mod">{format!("{}.{} : {} → {}", b.component, f.field, short(&f.before), short(&f.after))}</div> })).collect::<Vec<_>>()}
        {c.diff.seo_changed.then_some("Référencement modifié. ")}
        {c.diff.schema_changed.then_some("Schéma modifié.")}
    }
}

fn short(v: &Option<serde_json::Value>) -> String {
    match v {
        None => "∅".into(),
        Some(serde_json::Value::String(s)) => {
            format!("« {} »", s.chars().take(60).collect::<String>())
        }
        Some(other) => other.to_string().chars().take(60).collect(),
    }
}
