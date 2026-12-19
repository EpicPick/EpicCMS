//! Editor assistant (F1): ask for a rewrite of the selected block, review the changes
//! field by field, then accept (one new draft revision) or reject (nothing is written).
use super::model::{Model, SaveStatus};
use crate::api;
use crate::state::state;
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

#[component]
pub fn AssistantPanel(model: Model, block: Option<Uuid>) -> impl IntoView {
    let instruction = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let proposal = RwSignal::new(None::<AssistantProposalDto>);
    let max = model.assistant.with_untracked(|a| a.max_instruction_chars);
    let ask = move |_| {
        let text = instruction.get_untracked().trim().to_string();
        if text.is_empty() || busy.get_untracked() {
            return;
        }
        let slug = model.slug();
        let req = AssistantRewriteRequest {
            locale: Some(model.locale.get_untracked()),
            block_id: block,
            instruction: text,
            expected_version: Some(model.version.get_untracked()),
        };
        busy.set(true);
        proposal.set(None);
        spawn_local(async move {
            match api::post::<_, AssistantProposalDto>(
                &format!("spaces/{slug}/contents/{}/assistant/rewrite", model.content_id),
                &req,
            )
            .await
            {
                Ok(p) => proposal.set(Some(p)),
                Err(e) if e.is_conflict() => state().error(
                    "Le contenu a changé sur le serveur. Rechargez-le avant de solliciter l'assistant.",
                ),
                Err(e) => state().error(format!("Assistant : {}", e.message())),
            }
            busy.set(false);
        });
    };
    view! {
        <div class="insp-section" data-testid="assistant">
            <div class="field">
                <label class="label" for="assistant-instruction">"Assistant IA"
                    <span class="key">{move || model.assistant.with(|a| a.provider.clone().unwrap_or_default())}</span></label>
                <textarea id="assistant-instruction" class="textarea" rows="3" maxlength=max.to_string()
                    placeholder="Ex. : Adapte cette présentation aux artisans de Lyon"
                    prop:value=move || instruction.get() on:input=move |ev| instruction.set(event_target_value(&ev))
                    data-testid="assistant-instruction"></textarea>
                <span class="help">"Seuls les champs texte de ce bloc sont transmis. Rien n'est enregistré sans votre accord."</span>
            </div>
            <button class="btn btn-sm btn-primary" data-testid="assistant-ask" on:click=ask
                disabled=move || busy.get() || instruction.with(|i| i.trim().is_empty()) || model.status.get() != SaveStatus::Saved
                title=move || (model.status.get() != SaveStatus::Saved).then_some("Enregistrez d'abord vos modifications")>
                {move || if busy.get() && proposal.with(Option::is_none) { "Proposition en cours…" } else { "Proposer une réécriture" }}
            </button>
            <ProposalReview model proposal busy
                message=Signal::derive(move || format!("Assistant IA : {}", instruction.get().trim()))/>
        </div>
    }
}

/// Field-by-field review of a proposal: accept saves one revision of its operations at
/// the version it was computed from, reject writes nothing.
#[component]
fn ProposalReview(
    model: Model,
    proposal: RwSignal<Option<AssistantProposalDto>>,
    busy: RwSignal<bool>,
    #[prop(into)] message: Signal<String>,
) -> impl IntoView {
    // A proposal is only valid on the exact version it was computed from.
    let stale = move || {
        proposal.with(|p| {
            p.as_ref().is_some_and(|p| {
                p.base_version != model.version.get() || model.status.get() != SaveStatus::Saved
            })
        })
    };
    let accept = move |_| {
        let Some(p) = proposal.get_untracked() else {
            return;
        };
        let slug = model.slug();
        let req = SaveRevisionRequest {
            locale: Some(p.locale.clone()),
            expected_version: Some(p.base_version),
            operations: p.operations.clone(),
            message: Some(message.get_untracked().chars().take(500).collect()),
            idempotency_key: Some(Uuid::now_v7().to_string()),
            ..Default::default()
        };
        busy.set(true);
        spawn_local(async move {
            match api::post::<_, SaveRevisionResult>(
                &format!("spaces/{slug}/contents/{}/revisions", model.content_id),
                &req,
            )
            .await
            {
                Ok(res) => {
                    let v = res.version;
                    proposal.set(None);
                    model.adopt_saved(res);
                    state().toast(format!("Proposition acceptée : révision {v}"));
                }
                Err(e) if e.is_conflict() => {
                    proposal.set(None);
                    state().error(
                        "Le contenu a changé depuis la proposition : elle n'a pas été appliquée.",
                    );
                }
                Err(e) => state().error(format!("Échec de l'enregistrement : {}", e.message())),
            }
            busy.set(false);
        });
    };
    let reject = move |_| proposal.set(None);
    move || {
        proposal.get().map(|p| {
        if p.outcome == "refused" {
            return view! {
                <div class="banner banner-info" style="margin-top:var(--ec-sp-3)" role="status" data-testid="assistant-refused">
                    {format!("L'assistant a décliné : {}", p.reason.clone().unwrap_or_default())}
                </div>
            }.into_any();
        }
        view! {
            <div style="margin-top:var(--ec-sp-3)" data-testid="assistant-proposal" role="region" aria-label="Proposition de l'assistant">
                {p.changes.iter().map(|c| {
                    let count = c.after.chars().count();
                    view! {
                    <div class="field" data-field=c.field.clone()>
                        <span class="label">{c.label.clone()}<span class="key">{format!("{} · {count} car.", c.field)}</span></span>
                        <div class="diff-line diff-del" aria-label="Avant">{if c.before.is_empty() { "(vide)".to_string() } else { c.before.clone() }}</div>
                        <div class="diff-line diff-add" aria-label="Après">{if c.after.is_empty() { "(vide)".to_string() } else { c.after.clone() }}</div>
                    </div>
                }}).collect::<Vec<_>>()}
                {(!p.warnings.is_empty()).then(|| view! { <p class="help">{p.warnings.join(" · ")}</p> })}
                {move || stale().then(|| view! {
                    <div class="banner banner-error" role="alert">"Le contenu a changé : cette proposition n'est plus applicable."</div>
                })}
                <div class="row" style="gap:var(--ec-sp-2);margin-top:var(--ec-sp-2)">
                    <button class="btn btn-sm btn-success" data-testid="assistant-accept" on:click=accept disabled=move || busy.get() || stale()>"Accepter"</button>
                    <button class="btn btn-sm" data-testid="assistant-reject" on:click=reject disabled=move || busy.get()>"Refuser"</button>
                </div>
            </div>
        }.into_any()
    })
    }
}

/// SEO suggestion (F4): title and meta description proposed from the page text.
#[component]
pub fn SeoAssistant(model: Model) -> impl IntoView {
    let hint = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let proposal = RwSignal::new(None::<AssistantProposalDto>);
    let max = model.assistant.with_untracked(|a| a.max_instruction_chars);
    let ask = move |_| {
        if busy.get_untracked() {
            return;
        }
        let slug = model.slug();
        let text = hint.get_untracked().trim().to_string();
        let req = AssistantSeoRequest {
            locale: Some(model.locale.get_untracked()),
            instruction: (!text.is_empty()).then_some(text),
            expected_version: Some(model.version.get_untracked()),
        };
        busy.set(true);
        proposal.set(None);
        spawn_local(async move {
            match api::post::<_, AssistantProposalDto>(
                &format!("spaces/{slug}/contents/{}/assistant/seo", model.content_id),
                &req,
            )
            .await
            {
                Ok(p) => proposal.set(Some(p)),
                Err(e) if e.is_conflict() => state().error(
                    "Le contenu a changé sur le serveur. Rechargez-le avant de solliciter l'assistant.",
                ),
                Err(e) => state().error(format!("Assistant : {}", e.message())),
            }
            busy.set(false);
        });
    };
    view! {
        <div class="field" data-testid="seo-assistant">
            <input class="input" maxlength=max.to_string() placeholder="Consigne facultative : mot-clé, public…" aria-label="Consigne pour la suggestion SEO"
                prop:value=move || hint.get() on:input=move |ev| hint.set(event_target_value(&ev)) data-testid="seo-hint"/>
            <span class="help">"Le texte de la page est transmis à l’assistant. Rien n’est enregistré sans votre accord."</span>
        </div>
        <button class="btn btn-sm" data-testid="seo-suggest" on:click=ask
            disabled=move || busy.get() || model.status.get() != SaveStatus::Saved
            title=move || (model.status.get() != SaveStatus::Saved).then_some("Enregistrez d'abord vos modifications")>
            {move || if busy.get() && proposal.with(Option::is_none) { "Suggestion en cours…" } else { "Suggérer titre et description" }}
        </button>
        <ProposalReview model proposal busy message="Assistant IA : titre et description SEO"/>
    }
}
