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

/// A screenshot Epic took while reviewing, shown live.
#[derive(Clone, PartialEq)]
struct Shot {
    id: u32,
    label: String,
    mobile: bool,
    src: String,
}

/// One tool call of Epic: running until its own end arrives (calls run in parallel).
#[derive(Clone, PartialEq)]
struct Step {
    id: String,
    text: String,
    done: bool,
    error: Option<String>,
}

/// The live stream of one request and its handlers (kept alive until replaced).
type LiveSource = (
    web_sys::EventSource,
    wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MessageEvent)>,
    wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>,
);

fn stored_wide() -> bool {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("epic-wide").ok().flatten())
        .is_some_and(|v| v == "1")
}

fn store_wide(on: bool) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item("epic-wide", if on { "1" } else { "0" });
    }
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
    let prepared = state().epic_prompt;
    Effect::new(move |_| {
        if let Some(text) = prepared.get() {
            prepared.set(None);
            input.set(text);
            open.set(true);
        }
    });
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
    // live view: what Epic does, proposes and looks at while it works
    let live_site = RwSignal::new(None::<String>);
    let shots = RwSignal::new(Vec::<Shot>::new());
    let steps = RwSignal::new(Vec::<Step>::new());
    let tab = RwSignal::new("site");
    let follow = StoredValue::new(true);
    let selected = RwSignal::new(None::<u32>);
    let lightbox = RwSignal::new(false);
    let wide = RwSignal::new(stored_wide());
    let chat_w = RwSignal::new(420i32);
    let dragging = RwSignal::new(false);
    let panel_ref = NodeRef::<leptos::html::Aside>::new();
    let source = StoredValue::new_local(None::<LiveSource>);
    // a pending page plan (new page, changes, translation) shown as it will look
    let page_preview = Memo::new(move |_| {
        messages.with(|rows| {
            rows.iter().rev().find_map(|m| {
                let plan = m.plan.as_ref()?;
                (m.state == PlanState::Pending && plan.site.is_none())
                    .then_some(plan.preview.as_ref())
                    .flatten()
                    .map(|p| serde_json::to_string(p).unwrap_or_default())
            })
        })
    });
    let stage_site = Memo::new(move |_| {
        if busy.get() && live_site.with(Option::is_some) {
            live_site.get()
        } else {
            site.get()
                .map(|(_, data, _)| data)
                .or_else(|| page_preview.get())
        }
    });
    let studio = Signal::derive(move || {
        wide.get() || stage_site.with(Option::is_some) || shots.with(|s| !s.is_empty())
    });
    let current_shot = Memo::new(move |_| {
        shots.with(|list| {
            selected
                .get()
                .and_then(|id| list.iter().find(|s| s.id == id).cloned())
                .or_else(|| list.last().cloned())
        })
    });
    let step_shot = move |delta: i32| {
        let ids: Vec<u32> = shots.with(|l| l.iter().map(|s| s.id).collect());
        let cur = current_shot.get_untracked().map(|s| s.id);
        if let Some(pos) = cur.and_then(|c| ids.iter().position(|i| *i == c)) {
            let next = (pos as i32 + delta).clamp(0, ids.len() as i32 - 1) as usize;
            selected.set(Some(ids[next]));
        }
    };
    let _keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if !lightbox.get_untracked() {
            return;
        }
        match ev.key().as_str() {
            "Escape" => lightbox.set(false),
            "ArrowLeft" => step_shot(-1),
            "ArrowRight" => step_shot(1),
            _ => {}
        }
    });
    let _drag = window_event_listener(leptos::ev::mousemove, move |ev| {
        if !dragging.get_untracked() {
            return;
        }
        if let Some(panel) = panel_ref.get_untracked() {
            let r = panel.get_bounding_client_rect();
            let w = (ev.client_x() as f64 - r.left()) as i32;
            chat_w.set(w.clamp(320, (r.width() as i32 - 360).max(320)));
        }
    });
    let _drop = window_event_listener(leptos::ev::mouseup, move |_| dragging.set(false));
    let on_live = move |v: serde_json::Value| match v["type"].as_str() {
        Some("step") => steps.update(|s| {
            s.push(Step {
                id: v["id"].as_str().unwrap_or_default().to_string(),
                text: v["text"].as_str().unwrap_or_default().to_string(),
                done: false,
                error: None,
            })
        }),
        Some("step_end") => steps.update(|s| {
            if let Some(step) = s.iter_mut().find(|x| v["id"] == x.id.as_str()) {
                step.done = true;
                step.error = v["note"]
                    .as_str()
                    .filter(|_| v["error"] == true)
                    .map(str::to_string);
            }
        }),
        Some("site") => {
            live_site.set(Some(v["site"].to_string()));
            if follow.get_value() && shots.with(Vec::is_empty) {
                tab.set("site");
            }
        }
        Some("shot") => {
            let id = next_id.get_value();
            next_id.set_value(id + 1);
            shots.update(|s| {
                s.push(Shot {
                    id,
                    label: v["label"].as_str().unwrap_or_default().to_string(),
                    mobile: v["viewport"] == "mobile",
                    src: v["image"].as_str().unwrap_or_default().to_string(),
                })
            });
            if follow.get_value() {
                tab.set("shots");
                selected.set(Some(id));
            }
        }
        Some("done") => source.with_value(|s| {
            if let Some((es, _, _)) = s {
                es.close();
            }
        }),
        _ => {}
    };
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
            stream: None,
        };
        let s = slug.get_untracked();
        busy.set(true);
        steps.set(vec![]);
        shots.set(vec![]);
        live_site.set(None);
        selected.set(None);
        follow.set_value(true);
        let stream = Uuid::new_v4();
        let opened = std::rc::Rc::new(std::cell::Cell::new(false));
        source.update_value(|old| {
            if let Some((es, _, _)) = old.take() {
                es.close();
            }
            let Ok(es) = web_sys::EventSource::new(&format!(
                "/api/v1/spaces/{s}/assistant/streams/{stream}"
            )) else {
                return;
            };
            let on_message =
                wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
                    move |ev: web_sys::MessageEvent| {
                        if let Some(v) = ev
                            .data()
                            .as_string()
                            .and_then(|d| serde_json::from_str::<serde_json::Value>(&d).ok())
                        {
                            on_live(v);
                        }
                    },
                );
            let flag = opened.clone();
            let on_open = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
                move |_: web_sys::Event| flag.set(true),
            );
            use wasm_bindgen::JsCast;
            es.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
            es.set_onopen(Some(on_open.as_ref().unchecked_ref()));
            *old = Some((es, on_message, on_open));
        });
        let mut req = req;
        req.stream = Some(stream);
        spawn_local(async move {
            // follow from the first step: wait briefly for the stream to open
            for _ in 0..30 {
                if opened.get() {
                    break;
                }
                gloo_timers::future::TimeoutFuture::new(50).await;
            }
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
            gloo_timers::future::TimeoutFuture::new(500).await;
            source.with_value(|s| {
                if let Some((es, _, _)) = s {
                    es.close();
                }
            });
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
                <aside class="epic-panel" node_ref=panel_ref class:epic-studio=move || studio.get() class:epic-wide=move || wide.get()
                    class:epic-dragging=move || dragging.get() style=move || format!("--epic-chat-w:{}px", chat_w.get())
                    aria-label="Epic, l'assistant" data-testid="epic-panel">
                    <Show when=move || studio.get()>
                        <section class="epic-stage" aria-label="Ce que fait Epic" data-testid="epic-stage">
                            <div class="epic-stage-tabs" role="tablist">
                                <button role="tab" class="epic-tab" aria-selected=move || (tab.get() == "site").to_string()
                                    on:click=move |_| { follow.set_value(false); tab.set("site"); }>"Aperçu"</button>
                                <button role="tab" class="epic-tab" data-testid="epic-tab-shots" aria-selected=move || (tab.get() == "shots").to_string()
                                    on:click=move |_| { follow.set_value(false); tab.set("shots"); }>
                                    {move || format!("Ce qu’Epic regarde ({})", shots.with(Vec::len))}</button>
                                <span class="spacer"></span>
                                <Show when=move || busy.get()><span class="epic-live" role="status">"En direct"</span></Show>
                            </div>
                            {move || if tab.get() == "shots" {
                                match current_shot.get() {
                                    None => view! { <p class="epic-stage-empty">"Les pages qu’Epic regarde pour vérifier son travail s’afficheront ici."</p> }.into_any(),
                                    Some(shot) => view! {
                                        <div class="epic-shots">
                                            <figure class="epic-shot-main" class:mobile=shot.mobile>
                                                <button class="epic-shot-zoom" title="Agrandir" on:click=move |_| lightbox.set(true)>
                                                    <img src=shot.src.clone() alt=format!("Capture : {}", shot.label) data-testid="epic-shot"/>
                                                </button>
                                                <figcaption>{format!("{} · {}", shot.label, if shot.mobile { "mobile" } else { "ordinateur" })}</figcaption>
                                            </figure>
                                            <div class="epic-shot-strip" role="list">
                                                <For each=move || shots.get() key=|x| x.id let:x>
                                                    {
                                                        let id = x.id;
                                                        view! {
                                                            <button role="listitem" class="epic-thumb" class:mobile=x.mobile
                                                                aria-current=move || (current_shot.with(|c| c.as_ref().map(|c| c.id)) == Some(id)).to_string()
                                                                title=x.label.clone() on:click=move |_| { follow.set_value(false); selected.set(Some(id)); }>
                                                                <img src=x.src.clone() alt=""/>
                                                            </button>
                                                        }
                                                    }
                                                </For>
                                            </div>
                                        </div>
                                    }.into_any(),
                                }
                            } else {
                                match stage_site.get() {
                                    Some(data) => view! { <epic-site-preview data-site=data></epic-site-preview> }.into_any(),
                                    None => view! { <p class="epic-stage-empty">"Le site ou la page s’affichera ici dès qu’Epic les propose, et se mettra à jour à chaque correction."</p> }.into_any(),
                                }
                            }}
                        </section>
                        <div class="epic-splitter" role="separator" aria-orientation="vertical" aria-label="Largeur du chat"
                            title="Glisser pour redimensionner" on:mousedown=move |ev| { ev.prevent_default(); dragging.set(true); }></div>
                    </Show>
                    <Show when=move || lightbox.get()>
                        {move || current_shot.get().map(|shot| view! {
                            <div class="epic-lightbox" role="dialog" aria-modal="true" aria-label=format!("Capture : {}", shot.label)
                                on:click=move |_| lightbox.set(false)>
                                <div class="epic-lightbox-bar" on:click=|ev| ev.stop_propagation()>
                                    <strong>{format!("{} · {}", shot.label, if shot.mobile { "mobile" } else { "ordinateur" })}</strong>
                                    <span class="spacer"></span>
                                    <button class="btn btn-sm" aria-label="Capture précédente" on:click=move |_| step_shot(-1)>"←"</button>
                                    <button class="btn btn-sm" aria-label="Capture suivante" on:click=move |_| step_shot(1)>"→"</button>
                                    <button class="btn btn-sm" on:click=move |_| lightbox.set(false)>"Fermer"</button>
                                </div>
                                <img src=shot.src.clone() alt=format!("Capture : {}", shot.label) on:click=|ev| ev.stop_propagation()/>
                            </div>
                        })}
                    </Show>
                    <div class="epic-chat">
                    <header class="epic-head">
                        <Mascot mood=mood size=46/>
                        <div class="grow">
                            <strong>"Epic"</strong>
                            <span class="epic-status"><span class="epic-dot" data-busy=move || busy.get().to_string()></span>
                                {move || if busy.get() { "Réfléchit…".to_string() } else { format!("Prêt · {}", status.with(|s| s.provider.clone().unwrap_or_default())) }}</span>
                        </div>
                        <button class="btn btn-ghost btn-icon btn-sm epic-close" data-testid="epic-wide"
                            aria-label=move || if wide.get() { "Réduire le panneau" } else { "Agrandir le panneau" }
                            aria-pressed=move || wide.get().to_string()
                            on:click=move |_| { let on = !wide.get_untracked(); wide.set(on); store_wide(on); }>
                            {move || if wide.get() {
                                view! { <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5"></path></svg> }.into_any()
                            } else {
                                view! { <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"></path></svg> }.into_any()
                            }}
                        </button>
                        <button class="btn btn-ghost btn-icon btn-sm epic-close" aria-label="Réduire Epic" on:click=move |_| open.set(false)>
                            <crate::ui::Icon name="close"/>
                        </button>
                    </header>
                    <Show when=move || status.with(|s| s.consent) fallback=move || view! {
                        <div class="epic-consent" data-testid="epic-consent">
                            <h3>"Activer Epic pour cet espace"</h3>
                            <p>"Epic, la réécriture, le SEO et la traduction envoient le contenu de cet espace au modèle configuré sur le serveur ("
                                {move || status.with(|s| s.provider.clone().unwrap_or_else(|| "assistant".into()))}
                                "). Rien n’est envoyé avant votre accord, qui reste révocable."</p>
                            {move || if status.with(|s| s.can_consent) {
                                view! {
                                    <button class="btn btn-primary" data-testid="epic-consent-give" disabled=move || busy.get()
                                        on:click=move |_| {
                                            let s = slug.get_untracked();
                                            busy.set(true);
                                            spawn_local(async move {
                                                match api::send::<_, AssistantStatusDto>(gloo_net::http::Method::PUT, &format!("spaces/{s}/assistant/consent"), &serde_json::json!({})).await {
                                                    Ok(st) => status.set(st),
                                                    Err(e) => state().error(format!("Impossible d’activer Epic : {}", e.message())),
                                                }
                                                busy.set(false);
                                            });
                                        }>"J’accepte d’activer Epic"</button>
                                }.into_any()
                            } else {
                                view! { <p class="muted">"Demandez à une personne qui gère les paramètres de l’espace de l’activer."</p> }.into_any()
                            }}
                        </div>
                    }>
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
                            <ol class="epic-journal" aria-label="Étapes en cours" data-testid="epic-journal">
                                {move || steps.get().into_iter().map(|step| {
                                    let error = step.error.is_some();
                                    view! {
                                        <li class:error=error class:current=!step.done>
                                            <span class="epic-journal-mark" aria-hidden="true">{if error { "!" } else if step.done { "✓" } else { "…" }}</span>
                                            {match step.error { Some(note) => format!("{} : {note}", step.text), None => step.text }}
                                        </li>
                                    }
                                }).collect::<Vec<_>>()}
                            </ol>
                        </Show>
                    </div>
                    <div class="epic-suggest">
                        {move || suggestions().into_iter().filter(|_|site.get().is_none()).map(|s| view! {
                            <button class="epic-chip" disabled=move || busy.get() on:click=move |_| send(s.to_string())>{s}</button>
                        }).collect::<Vec<_>>()}
                    </div>
                    {move || status.with(|s| s.can_consent).then(|| view! {
                        <button class="epic-consent-withdraw" data-testid="epic-consent-withdraw" disabled=move || busy.get()
                            on:click=move |_| {
                                let ok = web_sys::window()
                                    .and_then(|w| w.confirm_with_message("Désactiver Epic pour cet espace ? Plus aucun contenu ne sera envoyé au modèle tant que l’assistant n’est pas réactivé.").ok())
                                    .unwrap_or(false);
                                if !ok {
                                    return;
                                }
                                let s = slug.get_untracked();
                                spawn_local(async move {
                                    match api::send::<_, AssistantStatusDto>(gloo_net::http::Method::DELETE, &format!("spaces/{s}/assistant/consent"), &serde_json::json!({})).await {
                                        Ok(st) => status.set(st),
                                        Err(e) => state().error(format!("Impossible de désactiver Epic : {}", e.message())),
                                    }
                                });
                            }>"Désactiver Epic pour cet espace"</button>
                    })}
                    <form class="epic-input" on:submit=move |ev| { ev.prevent_default(); send(input.get_untracked()); }>
                        <label for="epic-text" class="sr-only">"Message à Epic"</label>
                        <textarea id="epic-text" rows="2" class="textarea" placeholder="Demandez à Epic…" data-testid="epic-input"
                            prop:value=move || input.get() on:input=move |ev| input.set(event_target_value(&ev))
                            on:keydown=move |ev| if ev.key() == "Enter" && !ev.shift_key() { ev.prevent_default(); send(input.get_untracked()); }></textarea>
                        <button type="submit" class="btn btn-primary btn-icon epic-send" aria-label="Envoyer" data-testid="epic-send" disabled=move || busy.get() || input.with(|i| i.trim().is_empty())>
                            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"></path></svg>
                        </button>
                    </form>
                    </Show>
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
