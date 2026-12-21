//! A/B tests in the editor: making a variant, choosing the split, reading the results.
use super::model::{Model, SaveStatus, style_of};
use crate::api;
use crate::state::state;
use crate::ui::{Confirm, Icon};
use epiccms_domain::experiment::EXPERIMENT;
use epiccms_domain::ops::{NewBlock, Operation, reassign_ids};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Map, Value};
use uuid::Uuid;

pub fn percent(v: f64) -> String {
    format!("{:.1} %", v * 100.0).replace('.', ",")
}

pub fn status(e: &ExperimentDto) -> (&'static str, &'static str) {
    match (e.status.as_str(), e.winner.as_deref()) {
        ("running", _) => ("En cours", "badge badge-published"),
        ("paused", _) => ("En pause", "badge badge-warn"),
        ("ended", Some("b")) => ("Terminé · B gagne", "badge"),
        ("ended", _) => ("Terminé · A gagne", "badge"),
        _ => ("Pas encore lancé", "badge badge-draft"),
    }
}

pub fn goal_label(goal: &str) -> &'static str {
    match goal {
        "form" => "Formulaire envoyé",
        "cart" => "Ajout au panier",
        "order" => "Commande",
        _ => "Clic sur un lien ou un bouton",
    }
}

/// Plain-language reading of the results.
pub fn reading(e: &ExperimentDto) -> String {
    let lift = e
        .lift
        .map(|l| format!("{}{}", if l >= 0.0 { "+" } else { "−" }, percent(l.abs())))
        .unwrap_or_default();
    match e.verdict.as_str() {
        "b" => format!("B fait mieux que A ({lift}). Vous pouvez garder B."),
        "a" => format!("A fait mieux que B ({lift} pour B). Gardez A."),
        "even" => "Pas de différence visible. Gardez la version que vous préférez.".into(),
        _ => {
            let mut text =
                "Trop tôt pour choisir : l’écart peut encore venir du hasard.".to_string();
            if e.days < 7 {
                text.push_str(" Attendez au moins une semaine complète.");
            } else if let Some(n) = e.needed {
                text.push_str(&format!(
                    " Comptez environ {n} visiteurs par version pour voir un écart de 20 %."
                ));
            }
            text
        }
    }
}

/// Sends a change and hands the new state over.
pub fn change(slug: String, id: Uuid, req: SaveExperimentRequest, done: Callback<ExperimentDto>) {
    spawn_local(async move {
        let url = format!("spaces/{slug}/experiments/{id}");
        match api::send::<_, ExperimentDto>(gloo_net::http::Method::PUT, &url, &req).await {
            Ok(e) => done.run(e),
            Err(e) => state().error(e.message()),
        }
    });
}

/// "Tester une variante" on an ordinary section.
#[component]
pub fn TestSection(model: Model, id: Uuid) -> impl IntoView {
    let start = move |_| {
        if model
            .registry
            .with_untracked(|r| !r.latest.contains_key(EXPERIMENT))
        {
            state().error("Réinstallez le kit dans Composants pour activer les tests A/B.");
            return;
        }
        let (Some(block), Some((None, field, index, _))) =
            (untrack(|| model.block(id)), model.position(id))
        else {
            return;
        };
        let mut fields = block
            .get("fields")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        fields.values_mut().for_each(reassign_ids);
        let test = Uuid::now_v7();
        // the section keeps its identity and becomes A; B starts as a copy
        let created = model.apply(vec![
            Operation::AddBlock {
                parent_id: None,
                field,
                index: Some(index),
                block: NewBlock {
                    component: EXPERIMENT.into(),
                    schema_version: None,
                    fields: Map::new(),
                    id: Some(test),
                    style: None,
                },
            },
            Operation::MoveBlock {
                block_id: id,
                parent_id: Some(test),
                field: "a".into(),
                index: None,
            },
            Operation::AddBlock {
                parent_id: Some(test),
                field: "b".into(),
                index: None,
                block: NewBlock {
                    component: block
                        .get("component")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .into(),
                    schema_version: block
                        .get("schemaVersion")
                        .and_then(Value::as_i64)
                        .map(|v| v as i32),
                    fields,
                    id: None,
                    style: style_of(&block),
                },
            },
        ]);
        if let Some(b) = created.and_then(|c| c.last().copied()) {
            // the first thing to do is to change B
            model.select(Some(b), true);
            state().toast("Version B créée. Modifiez-la, puis réglez le test sur « Test A/B ».");
        }
    };
    view! {
        <div class="insp-section"><div class="insp-title"><h3>"Test A/B"</h3></div>
            <button class="btn btn-sm" data-testid="make-variant" disabled=!model.can("content:write") on:click=start>"Tester une variante"</button>
            <p class="help">"Une partie des visiteurs verra une autre version de cette section. Vous gardez celle qui marche le mieux."</p>
        </div>
    }
}

/// Which variant the preview shows. Selecting a block of a variant shows it too.
#[component]
pub fn VariantSwitch(model: Model) -> impl IntoView {
    view! {
        <div class="segmented" role="group" aria-label="Version affichée">
            {[('a', "Version A"), ('b', "Version B")].into_iter().map(|(v, label)| view! {
                <button type="button" data-variant=v.to_string() aria-pressed=move || (model.test_view.get() == v).to_string() on:click=move |_| model.show_variant(v)>{label}</button>
            }).collect::<Vec<_>>()}
        </div>
    }
}

#[component]
pub fn ExperimentPanel(model: Model, id: Uuid) -> impl IntoView {
    let test = move || {
        model
            .experiments
            .with(|l| l.iter().find(|e| e.id == id).cloned())
    };
    let done = Callback::new(move |e: ExperimentDto| model.keep_experiment(e));
    let writable = model.can("content:write");
    let publisher = model.can("content:publish");
    let send = move |mut req: SaveExperimentRequest| {
        req.content_id = Some(model.content_id);
        change(model.slug(), id, req, done);
    };
    let started = move || test().is_some_and(|e| e.started_at.is_some());
    let ended = move || test().is_some_and(|e| e.status == "ended");
    let choosing = RwSignal::new(None::<&'static str>);
    let ask_epic = move |_| {
        state().epic_prompt.set(Some(format!(
            "Propose une meilleure version B pour le test A/B {id} de cette page. Explique en une phrase ce que tu changes et pourquoi, sans inventer d’information."
        )));
    };
    let keep = move |winner: char| {
        let Some(block) = untrack(|| model.block(id)) else {
            return;
        };
        let Some(v) = epiccms_domain::experiment::variant(&block, winner) else {
            return;
        };
        model.replace(
            id,
            v.get("component").and_then(Value::as_str).unwrap_or(""),
            v.get("schemaVersion")
                .and_then(Value::as_i64)
                .map(|v| v as i32),
            v.get("fields")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
            style_of(v),
        );
        state().toast("Section simplifiée dans le brouillon");
    };
    view! {
        <div data-testid="experiment-panel">
            <VariantSwitch model/>
            <p class="help">"Sélectionnez une version dans la page ou la structure pour la modifier."</p>
            <label class="field"><span class="label">"Nom du test"</span>
                <input class="input" maxlength="120" placeholder="Titre plus direct" disabled=move || !writable || ended() prop:value=move || test().map(|e| e.name).unwrap_or_default()
                    on:change=move |ev| send(SaveExperimentRequest { name: Some(event_target_value(&ev)).filter(|n| !n.trim().is_empty()), ..Default::default() })/></label>
            <label class="field"><span class="label">"Objectif"</span>
                <select class="select" data-testid="experiment-goal" disabled=move || !writable || started() on:change=move |ev| send(SaveExperimentRequest { goal: Some(event_target_value(&ev)), ..Default::default() })>
                    {["click", "form"].into_iter().map(|g| view! { <option value=g selected=move || test().is_some_and(|e| e.goal == g)>{goal_label(g)}</option> }).collect::<Vec<_>>()}
                </select></label>
            <Split test=Signal::derive(test) disabled=Signal::derive(move || !writable || ended() || (started() && !publisher)) on_change=Callback::new(move |share| send(SaveExperimentRequest { share: Some(share), ..Default::default() }))/>
            {move || {
                let e = test();
                let state_now = e.as_ref().map(|e| e.status.clone()).unwrap_or_else(|| "draft".into());
                let online = model.meta.with(|m| m.as_ref().is_some_and(|m| m.published_version == Some(model.version.get())));
                view! {
                    {publisher.then(|| match state_now.as_str() {
                        "running" => view! { <button class="btn btn-sm" on:click=move |_| send(SaveExperimentRequest { action: Some("pause".into()), ..Default::default() })>"Mettre en pause"</button> }.into_any(),
                        "ended" => ().into_any(),
                        _ => view! {
                            <button class="btn btn-sm btn-success" data-testid="start-experiment" disabled=!online || model.status.get() != SaveStatus::Saved on:click=move |_| send(SaveExperimentRequest { action: Some("start".into()), ..Default::default() })>{if state_now == "paused" { "Reprendre" } else { "Lancer le test" }}</button>
                            {(!online).then(|| view! { <p class="help">"Publiez la page, puis lancez le test. D’ici là, tout le monde voit A."</p> })}
                        }.into_any(),
                    })}
                    {e.filter(|e| e.started_at.is_some()).map(|e| { let winner = e.winner.clone(); view! {
                        <Results test=e.clone()/>
                        {(publisher && winner.is_none()).then(|| view! { <div class="row"><button class="btn btn-sm" on:click=move |_| choosing.set(Some("a"))>"Garder A"</button><button class="btn btn-sm" on:click=move |_| choosing.set(Some("b"))>"Garder B"</button></div> })}
                        {winner.filter(|_| writable).map(|w| { let w = if w == "b" { 'b' } else { 'a' }; view! { <button class="btn btn-sm" on:click=move |_| keep(w)>{format!("Ne garder que {} dans la page", w.to_ascii_uppercase())}</button> } })}
                    }})}
                }
            }}
            {move || (model.assistant.with(|a| a.enabled) && writable && !ended()).then(|| view! { <button class="btn btn-sm" style="margin-top:10px" on:click=ask_epic>"Demander une version B à Epic"</button> })}
            {move || choosing.get().map(|w| view! {
                <Confirm title="Terminer le test ?" message=format!("Tous les visiteurs verront la version {} immédiatement. Le test ne pourra pas reprendre.", w.to_uppercase()) confirm_label="Terminer"
                    on_confirm=Callback::new(move |_| { choosing.set(None); send(SaveExperimentRequest { action: Some("finish".into()), winner: Some(w.into()), ..Default::default() }); }) on_cancel=Callback::new(move |_| choosing.set(None))/>
            })}
        </div>
    }
}

/// Percentage of visitors who see B. Applied when the cursor is released.
#[component]
pub fn Split(
    #[prop(into)] test: Signal<Option<ExperimentDto>>,
    #[prop(into)] disabled: Signal<bool>,
    on_change: Callback<i32>,
) -> impl IntoView {
    let saved = Memo::new(move |_| test.get().map(|e| e.share).unwrap_or(50));
    let shown = RwSignal::new(50);
    Effect::new(move |_| shown.set(saved.get()));
    view! {
        <div class="field split-field"><span class="label">"Répartition des visiteurs"</span>
            <input type="range" min="1" max="99" aria-label="Pourcentage de visiteurs qui voient B" data-testid="split" disabled=move || disabled.get() prop:value=move || shown.get().to_string()
                on:input=move |ev| shown.set(event_target_value(&ev).parse().unwrap_or(50))
                on:change=move |ev| on_change.run(event_target_value(&ev).parse().unwrap_or(50))/>
            <div class="row small"><strong>{move || format!("A : {} %", 100 - shown.get())}</strong><span class="spacer"></span><strong>{move || format!("B : {} %", shown.get())}</strong></div>
            {move || test.get().filter(|e| e.status == "running").map(|_| view! { <span class="help">"S’applique tout de suite en ligne, sans republier la page."</span> })}
        </div>
    }
}

/// Numbers and their reading.
#[component]
pub fn Results(test: ExperimentDto) -> impl IntoView {
    let max = test.a.rate.max(test.b.rate).max(0.0001);
    let rows = [("A", test.a.clone()), ("B", test.b.clone())];
    view! {
        <div class="ab-results" data-testid="experiment-results">
            {rows.into_iter().map(|(name, r)| view! {
                <div class="ab-row"><strong>{name}</strong><div class="ab-bar"><span style:width=format!("{:.1}%", r.rate / max * 100.0)></span></div><strong>{percent(r.rate)}</strong>
                    <span class="xs muted">{format!("{} sur {} visiteurs", r.goals, r.views)}</span></div>
            }).collect::<Vec<_>>()}
            <p class="ab-reading" class:decided=test.verdict == "a" || test.verdict == "b"><Icon name=if test.verdict == "collecting" { "audit" } else { "eye" } class="nav-icon"/>{reading(&test)}</p>
            {(test.verdict != "collecting").then(|| view! { <span class="xs muted">{format!("Fiabilité : {}", percent(test.confidence))}</span> })}
        </div>
    }
}
