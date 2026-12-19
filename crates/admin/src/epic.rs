//! Epic, the conversational assistant: a floating launcher and a chat panel available on
//! every screen of a space. Epic proposes plans; nothing is written until the person
//! clicks « Appliquer », and the server applies the plan with their rights.
use crate::api;
use crate::state::state;
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::{use_location, use_query_map};
use uuid::Uuid;

#[derive(Clone, PartialEq)]
enum PlanState {
    Superseded,
    Pending,
    Applying,
    Applied(AssistantApplyResult),
    Discarded,
}

#[derive(Clone, PartialEq)]
struct Msg {
    id: u32,
    user: bool,
    text: String,
    plan: Option<AssistantPlanDto>,
    state: PlanState,
}

const WELCOME: &str = "Bonjour ! Je suis Epic. Décrivez votre activité, vos clients et le style souhaité. Je peux préparer un site complet, une page ou une traduction. Vous pourrez tout relire avant de valider.";

/// Epic, drawn in blocks. `mood`: idle, think or happy.
#[component]
pub fn Mascot(
    #[prop(into)] mood: Signal<&'static str>,
    #[prop(default = 44)] size: u32,
) -> impl IntoView {
    view! {
        <svg class="epic-mascot" width=size height=size viewBox="0 0 80 80" aria-hidden="true" data-mood=move || mood.get()>
            <ellipse class="ep-shadow" cx="40" cy="76" rx="20" ry="3"></ellipse>
            <g class="ep-bottom"><rect x="20" y="60" width="40" height="13" rx="5"></rect></g>
            <g class="ep-middle"><rect x="17" y="49" width="46" height="12" rx="5"></rect><rect x="9" y="50" width="9" height="5" rx="2.5"></rect><rect class="ep-arm" x="62" y="44" width="5" height="12" rx="2.5"></rect></g>
            <g class="ep-head">
                <path class="ep-antenna" d="M40 14 V7"></path>
                <path class="ep-spark" d="M40 0 L42 4 L46 5 L42 6.5 L40 10 L38 6.5 L34 5 L38 4 Z"></path>
                <rect class="ep-skull" x="11" y="13" width="58" height="37" rx="13"></rect>
                <rect class="ep-face" x="18" y="20" width="44" height="23" rx="10"></rect>
                {move || match mood.get() {
                    "happy" => view! { <g class="ep-eyes"><path d="M27 31 Q31 26 35 31"></path><path d="M45 31 Q49 26 53 31"></path></g> }.into_any(),
                    "think" => view! { <g class="ep-eyes-dot"><ellipse cx="33" cy="28" rx="3.2" ry="4.2"></ellipse><ellipse cx="51" cy="28" rx="3.2" ry="4.2"></ellipse></g> }.into_any(),
                    _ => view! { <g class="ep-eyes-dot"><ellipse class="ep-eye" cx="31" cy="30" rx="3.2" ry="4.2"></ellipse><ellipse class="ep-eye" cx="49" cy="30" rx="3.2" ry="4.2"></ellipse></g> }.into_any(),
                }}
                <circle class="ep-cheek" cx="24" cy="37" r="2.4"></circle><circle class="ep-cheek" cx="56" cy="37" r="2.4"></circle>
                <path class="ep-mouth" d="M36 37 Q40 40.5 44 37"></path>
            </g>
        </svg>
    }
}

fn editor_context(path: &str, locale: Option<String>) -> AssistantChatContext {
    let parts: Vec<&str> = path.split('/').collect();
    let content_id = match parts.as_slice() {
        ["", "s", _, "edit", id, ..] => Uuid::parse_str(id).ok(),
        _ => None,
    };
    AssistantChatContext {
        content_id,
        locale: content_id.and(locale),
        block_id: None,
    }
}

#[component]
pub fn Epic(#[prop(into)] slug: Signal<String>) -> impl IntoView {
    let status = RwSignal::new(AssistantStatusDto::default());
    let open = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let input = RwSignal::new(String::new());
    let messages = RwSignal::new(Vec::<Msg>::new());
    let site = Memo::new(move |_| {
        messages.with(|rows| {
            rows.iter().rev().find_map(|m| {
                let plan = m.plan.as_ref()?;
                if matches!(m.state, PlanState::Discarded | PlanState::Superseded) {
                    return None;
                }
                plan.site.as_ref().map(|preview| {
                    (
                        plan.id,
                        serde_json::to_string(preview).unwrap_or_default(),
                        m.state == PlanState::Pending,
                    )
                })
            })
        })
    });
    let next_id = StoredValue::new(1u32);
    let happy = RwSignal::new(false);
    let location = use_location();
    let query = use_query_map();
    let list_ref = NodeRef::<leptos::html::Div>::new();

    Effect::new(move |_| {
        let s = slug.get();
        messages.set(vec![]);
        input.set(String::new());
        status.set(AssistantStatusDto::default());
        if s.is_empty() {
            return;
        }
        spawn_local(async move {
            if let Ok(st) = api::get::<AssistantStatusDto>(&format!("spaces/{s}/assistant")).await {
                status.set(st);
            }
        });
    });
    // keep the newest message in view
    Effect::new(move |_| {
        messages.track();
        if let Some(el) = list_ref.get() {
            el.set_scroll_top(el.scroll_height());
        }
    });

    let mood = Signal::derive(move || {
        if busy.get() {
            "think"
        } else if happy.get() {
            "happy"
        } else {
            "idle"
        }
    });
    let push = move |user: bool, text: String, plan: Option<AssistantPlanDto>| {
        let id = next_id.get_value();
        next_id.set_value(id + 1);
        messages.update(|m| {
            if plan.as_ref().is_some_and(|p| p.site.is_some()) {
                for old in m.iter_mut().filter(|x| {
                    x.state == PlanState::Pending
                        && x.plan.as_ref().is_some_and(|p| p.site.is_some())
                }) {
                    old.state = PlanState::Superseded;
                }
            }
            m.push(Msg {
                id,
                user,
                text,
                plan,
                state: PlanState::Pending,
            })
        });
    };
    let set_state = move |id: u32, st: PlanState| {
        messages.update(|m| {
            if let Some(x) = m.iter_mut().find(|x| x.id == id) {
                x.state = st;
            }
        })
    };

    let send = move |text: String| {
        let text = text.trim().to_string();
        if text.is_empty() || busy.get_untracked() {
            return;
        }
        happy.set(false);
        push(true, text, None);
        input.set(String::new());
        let history: Vec<AssistantChatMessage> = messages.with_untracked(|m| {
            let skip = m.len().saturating_sub(20);
            m.iter()
                .skip(skip)
                .map(|x| AssistantChatMessage {
                    role: if x.user {
                        "user".into()
                    } else {
                        "assistant".into()
                    },
                    content: x.text.chars().take(3_900).collect(),
                })
                .skip_while(|x| x.role != "user")
                .collect()
        });
        let req = AssistantChatRequest {
            previous_site: site
                .get_untracked()
                .and_then(|(id, _, pending)| pending.then_some(id)),
            messages: history,
            context: editor_context(
                &location.pathname.get_untracked(),
                query.with_untracked(|q| q.get("locale")),
            ),
        };
        let s = slug.get_untracked();
        busy.set(true);
        spawn_local(async move {
            match api::post::<_, AssistantChatResponse>(&format!("spaces/{s}/assistant/chat"), &req)
                .await
            {
                _ if slug.get_untracked() != s => (),
                Ok(r) => push(false, r.reply, r.plan),
                Err(e) => push(
                    false,
                    format!("Désolé, je n'ai pas pu répondre : {}", e.message()),
                    None,
                ),
            }
            busy.set(false);
        });
    };

    let apply = move |id: u32, plan: Uuid| {
        set_state(id, PlanState::Applying);
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::post::<_, AssistantApplyResult>(
                &format!("spaces/{s}/assistant/plans/{plan}/apply"),
                &serde_json::json!({}),
            )
            .await
            {
                Ok(r) => {
                    let ok = r.failed.is_none();
                    set_state(id, PlanState::Applied(r));
                    happy.set(ok);
                    state().content_epoch.update(|e| *e += 1);
                    if ok {
                        state().toast("Plan appliqué : tout est en brouillon");
                    }
                }
                Err(e) => {
                    set_state(id, PlanState::Pending);
                    state().error(format!("Impossible d'appliquer le plan : {}", e.message()));
                }
            }
        });
    };
    let discard = move |id: u32, plan: Uuid| {
        set_state(id, PlanState::Discarded);
        let s = slug.get_untracked();
        spawn_local(async move {
            let _ = api::delete(&format!("spaces/{s}/assistant/plans/{plan}")).await;
        });
    };

    let suggestions = move || {
        let in_editor = location.pathname.get().contains("/edit/");
        if in_editor {
            vec![
                "Traduis cette page en anglais",
                "Ajoute une FAQ en bas de la page",
                "Réécris le hero pour les artisans de Lyon",
            ]
        } else {
            vec![
                "Crée un site complet : pose-moi les questions utiles",
                "Crée une page Services (menuiserie, restauration, agencement)",
                "Quelles pages ne sont pas traduites ?",
            ]
        }
    };

    view! {
        <Show when=move || status.with(|s| s.chat)>
            <Show when=move || open.get()>
                <aside class="epic-panel" class:epic-studio=move ||site.get().is_some() aria-label="Epic, l'assistant" data-testid="epic-panel">
                    {move ||site.get().map(|(_,data,_)|view!{<epic-site-preview data-site=data></epic-site-preview>})}
                    <div class="epic-chat">
                    <header class="epic-head">
                        <Mascot mood=mood size=46/>
                        <div class="grow">
                            <strong>"Epic"</strong>
                            <span class="epic-status"><span class="epic-dot" data-busy=move || busy.get().to_string()></span>
                                {move || if busy.get() { "Réfléchit…".to_string() } else { format!("Prêt · {}", status.with(|s| s.provider.clone().unwrap_or_default())) }}</span>
                        </div>
                        <button class="btn btn-ghost btn-icon btn-sm epic-close" aria-label="Réduire Epic" on:click=move |_| open.set(false)>
                            <crate::ui::Icon name="close"/>
                        </button>
                    </header>
                    <div class="epic-list" node_ref=list_ref aria-live="polite">
                        <div class="epic-msg epic-bot">{WELCOME}</div>
                        <For each=move || messages.get() key=|m| (m.id, match &m.state { PlanState::Pending => 0, PlanState::Applying => 1, PlanState::Applied(_) => 2, PlanState::Discarded => 3,PlanState::Superseded=>4 }) let:m>
                            {
                                let id = m.id;
                                let class = if m.user { "epic-msg epic-user" } else { "epic-msg epic-bot" };
                                let plan = m.plan.clone();
                                let st = m.state.clone();
                                view! {
                                    <div class=class data-testid=if m.user { "epic-user" } else { "epic-reply" }>{m.text.clone()}</div>
                                    {plan.map(|p| {
                                        let plan_id = p.id;
                                        let is_site=p.site.is_some();
                                        let destructive=is_site && p.actions.iter().any(|a|a.destructive);
                                        let confirmed=RwSignal::new(false);
                                        view! {
                                            <section class="epic-plan" aria-label="Plan proposé par Epic" data-testid="epic-plan">
                                                <div class="epic-plan-head">{format!("Plan · {} action(s)", p.actions.len())}<span class="spacer"></span>"Brouillon uniquement"</div>
                                                <ol class="epic-steps" class:epic-site-steps=is_site>
                                                    {p.actions.iter().enumerate().map(|(i, a)| {
                                                        let done = matches!(&st, PlanState::Applied(r) if r.applied.len() > i);
                                                        view! {
                                                            <li class:done=done class:danger=a.destructive>
                                                                <span class="epic-step-mark">{if done { "✓".to_string() } else { (i + 1).to_string() }}</span>
                                                                <span><strong>{a.title.clone()}</strong>
                                                                    {a.details.iter().filter(|d|!is_site || !d.starts_with("Bloc :")).map(|d| view! { <span class="epic-step-detail">{d.clone()}</span> }).collect::<Vec<_>>()}
                                                                </span>
                                                            </li>
                                                        }
                                                    }).collect::<Vec<_>>()}
                                                </ol>
                                                {match st.clone() {
                                                    PlanState::Pending | PlanState::Applying => {
                                                        let applying = st == PlanState::Applying;
                                                        view! {
                                                            {destructive.then(||view!{<label class="epic-warning"><input type="checkbox" on:change=move |ev|confirmed.set(event_target_checked(&ev))/>" J’accepte de remplacer les brouillons indiqués, y compris leurs champs SEO."</label>})}
                                                            <div class="epic-plan-actions">
                                                                <button class="btn btn-success" data-testid="epic-apply" disabled=move ||applying || busy.get() || (destructive && !confirmed.get()) on:click=move |_| apply(id, plan_id)>{if applying { "Application…" } else if is_site {"Valider les brouillons"}else { "Appliquer" }}</button>
                                                                <button class="btn" data-testid="epic-discard" disabled=move ||applying || busy.get() on:click=move |_| discard(id, plan_id)>"Refuser"</button>
                                                            </div>
                                                        }.into_any()
                                                    }
                                                    PlanState::Superseded=>view!{<div class="epic-plan-done muted">"Proposition remplacée."</div>}.into_any(),
                                                    PlanState::Discarded => view! { <div class="epic-plan-done muted" role="status">"Plan refusé : rien n'a été enregistré."</div> }.into_any(),
                                                    PlanState::Applied(r) => {
                                                        let s = slug.get_untracked();
                                                        view! {
                                                            <div class="epic-plan-done" class:failed=r.failed.is_some() role="status" data-testid="epic-applied">
                                                                {match &r.failed {
                                                                    None => view! { <strong>"Appliqué en brouillon. Rien n'est publié."</strong> }.into_any(),
                                                                    Some(f) => view! { <strong>{format!("Arrêté à « {} » : {}", f.title, f.message)}</strong> }.into_any(),
                                                                }}
                                                                {r.applied.iter().filter_map(|a| a.content_id.map(|cid| {
                                                                    let href = format!("/s/{s}/edit/{cid}?locale={}", a.locale.clone().unwrap_or_default());
                                                                    let label = match (a.kind.as_str(), a.locale.as_deref()) {
                                                                        ("create_translation", Some(l)) => format!("Ouvrir la version {l}"),
                                                                        _ if is_site => a.title.replace("Créer la page","Ouvrir").replace("Remplacer le brouillon de","Ouvrir"),
                                                                        _ => "Ouvrir la page".to_string(),
                                                                    };
                                                                    view! { <a href=href>{label}</a> }
                                                                })).collect::<Vec<_>>()}
                                                            </div>
                                                        }.into_any()
                                                    }
                                                }}
                                            </section>
                                        }
                                    })}
                                }
                            }
                        </For>
                        <Show when=move || busy.get()>
                            <div class="epic-msg epic-bot epic-typing" aria-label="Epic réfléchit"><span></span><span></span><span></span></div>
                        </Show>
                    </div>
                    <div class="epic-suggest">
                        {move || suggestions().into_iter().filter(|_|site.get().is_none()).map(|s| view! {
                            <button class="epic-chip" disabled=move || busy.get() on:click=move |_| send(s.to_string())>{s}</button>
                        }).collect::<Vec<_>>()}
                    </div>
                    <form class="epic-input" on:submit=move |ev| { ev.prevent_default(); send(input.get_untracked()); }>
                        <label for="epic-text" class="sr-only">"Message à Epic"</label>
                        <textarea id="epic-text" rows="2" class="textarea" placeholder="Demandez à Epic…" data-testid="epic-input"
                            prop:value=move || input.get() on:input=move |ev| input.set(event_target_value(&ev))
                            on:keydown=move |ev| if ev.key() == "Enter" && !ev.shift_key() { ev.prevent_default(); send(input.get_untracked()); }></textarea>
                        <button type="submit" class="btn btn-primary btn-icon epic-send" aria-label="Envoyer" data-testid="epic-send" disabled=move || busy.get() || input.with(|i| i.trim().is_empty())>
                            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"></path></svg>
                        </button>
                    </form>
                    </div>
                </aside>
            </Show>
            <Show when=move || !open.get()>
                <button class="epic-launcher" data-testid="epic-launcher" aria-label="Ouvrir Epic" on:click=move |_| open.set(true)>
                    <Mascot mood=mood size=40/>"Demander à Epic"
                </button>
            </Show>
        </Show>
    }
}
