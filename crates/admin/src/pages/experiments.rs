//! Every A/B test of the space: state, split and results side by side.
use crate::api;
use crate::app::{TopBar, current_space, space_slug};
use crate::editor::experiment::{Results, Split, change, goal_label, status};
use crate::state::{self, state};
use crate::ui::{Confirm, Empty, Loading};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

#[component]
pub fn Experiments() -> impl IntoView {
    let slug = space_slug();
    let refresh = RwSignal::new(0u32);
    let list = LocalResource::new(move || {
        refresh.get();
        let url = format!("spaces/{}/experiments", slug.get());
        async move { api::get::<Vec<ExperimentDto>>(&url).await }
    });
    let ask = move |_| {
        state().epic_prompt.set(Some("Analyse mes tests A/B : dis-moi lesquels ont un gagnant fiable, lesquels doivent continuer, et propose la suite.".into()));
    };
    view! {
        <TopBar title="Tests A/B"><button class="btn" on:click=ask>"Demander une analyse à Epic"</button></TopBar>
        <div class="page"><div class="page-narrow stack-4">
            <Transition fallback=|| view! { <Loading/> }>
            {move || list.get().map(|r| match r {
                Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
                Ok(l) if l.is_empty() => view! { <Empty title="Aucun test A/B" text="Dans l’éditeur, sélectionnez une section puis « Tester une variante ». Vous choisirez combien de visiteurs voient chaque version."/> }.into_any(),
                Ok(l) => l.into_iter().map(|e| view! { <TestCard test=e refresh/> }).collect::<Vec<_>>().into_any(),
            })}
            </Transition>
        </div></div>
    }
}

#[component]
fn TestCard(test: ExperimentDto, refresh: RwSignal<u32>) -> impl IntoView {
    let slug = space_slug();
    let id = test.id;
    let space = current_space().get_untracked();
    let publisher = state::can(&space, "content:publish");
    let (label, class) = status(&test);
    let running = test.status == "running";
    let open = test.status != "ended";
    let confirm = RwSignal::new(None::<Choice>);
    // owned by the card: it must outlive the confirmation dialog
    let done = Callback::new(move |_| refresh.update(|n| *n += 1));
    let send = move |req: SaveExperimentRequest| change(slug.get_untracked(), id, req, done);
    let action = move |name: &'static str, winner: Option<&'static str>| {
        send(SaveExperimentRequest {
            action: Some(name.into()),
            winner: winner.map(str::to_string),
            ..Default::default()
        });
    };
    let remove = move || {
        let url = format!("spaces/{}/experiments/{id}", slug.get_untracked());
        spawn_local(async move {
            if let Err(e) = api::delete(&url).await {
                state().error(e.message());
            }
            refresh.update(|n| *n += 1);
        });
    };
    let started = test.started_at.is_some();
    let current = test.clone();
    view! {
        <section class="card card-body" data-testid="experiment-card" data-experiment=id.to_string()>
            <div class="row"><h2>{test.name.clone()}</h2><span class=class>{label}</span><span class="spacer"></span>
                {(publisher && open && started).then(|| if running {
                    view! { <button class="btn btn-sm" on:click=move |_| action("pause", None)>"Mettre en pause"</button> }.into_any()
                } else {
                    view! { <button class="btn btn-sm btn-success" on:click=move |_| action("start", None)>"Reprendre"</button> }.into_any()
                })}
                {(publisher && open && started).then(|| view! {
                    <button class="btn btn-sm" on:click=move |_| confirm.set(Some(Choice::Keep("a")))>"Garder A"</button>
                    <button class="btn btn-sm" on:click=move |_| confirm.set(Some(Choice::Keep("b")))>"Garder B"</button>
                })}
                {(publisher && !running).then(|| view! { <button class="btn btn-sm btn-ghost" on:click=move |_| confirm.set(Some(Choice::Delete))>"Supprimer"</button> })}
            </div>
            <p class="small muted">
                <a href=format!("/s/{}/edit/{}?locale={}", slug.get_untracked(), test.content_id, test.locale)>{test.content_name.clone()}</a>
                {format!(" · {} · {} jour{}", goal_label(&test.goal), test.days, if test.days > 1 { "s" } else { "" })}
            </p>
            {(!test.note.is_empty()).then(|| view! { <p class="small">{test.note.clone()}</p> })}
            {started.then(|| view! { <Results test=test.clone()/> })}
            {open.then(|| view! { <Split test=Signal::derive(move || Some(current.clone())) disabled=Signal::derive(move || !publisher) on_change=Callback::new(move |share| send(SaveExperimentRequest { share: Some(share), ..Default::default() }))/> })}
            {move || confirm.get().map(|c| view! {
                <Confirm title=match c { Choice::Keep(_) => "Terminer le test ?", Choice::Delete => "Supprimer le test ?" }
                    message=match c {
                        Choice::Keep(w) => format!("Tous les visiteurs verront la version {} immédiatement. Le test ne pourra pas reprendre.", w.to_uppercase()),
                        Choice::Delete => "Ses résultats seront effacés. Si la page contient encore le test, elle affichera la version A.".into(),
                    }
                    confirm_label=match c { Choice::Keep(_) => "Terminer", Choice::Delete => "Supprimer" }
                    on_confirm=Callback::new(move |_| { confirm.set(None); match c { Choice::Keep(w) => action("finish", Some(w)), Choice::Delete => remove() } })
                    on_cancel=Callback::new(move |_| confirm.set(None))/>
            })}
        </section>
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Keep(&'static str),
    Delete,
}
