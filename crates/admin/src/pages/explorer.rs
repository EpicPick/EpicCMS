//! Interactive explorer of the documented APIs (served OpenAPI contract).
//! Requests run with the permissions of the signed-in person; writes need a confirmation.
use crate::api::{self, RawResponse};
use crate::app::{TopBar, current_space, space_slug};
use crate::state::can;
use crate::ui::Loading;
use epiccms_shared_contracts::explorer::{self, Operation, Surface};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::BTreeMap;
use wasm_bindgen::JsCast;

const MAX_BODY: usize = 200_000;

async fn load_operations() -> Result<Vec<Operation>, String> {
    let res = gloo_net::http::Request::get("/api/v1/openapi.yaml")
        .send()
        .await
        .map_err(|_| "Le serveur est injoignable.".to_string())?;
    let yaml = res.text().await.map_err(|e| e.to_string())?;
    let window = web_sys::window().ok_or("fenêtre indisponible")?;
    let parse = js_sys::Reflect::get(&window, &"epicOpenApiJson".into())
        .ok()
        .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        .ok_or("Lecteur du contrat non chargé")?;
    let json = parse
        .call1(&window, &yaml.into())
        .ok()
        .and_then(|v| v.as_string())
        .ok_or("Contrat OpenAPI illisible")?;
    let spec: serde_json::Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    Ok(explorer::operations(&spec))
}

fn pretty(body: &str) -> String {
    let text = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| body.to_string());
    if text.len() > MAX_BODY {
        let mut end = MAX_BODY;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        format!(
            "{}\n… réponse tronquée ({} octets)",
            &text[..end],
            text.len()
        )
    } else {
        text
    }
}

#[component]
pub fn Explorer() -> impl IntoView {
    let ops = LocalResource::new(load_operations);
    let query = RwSignal::new(String::new());
    let surface = RwSignal::new(String::new());
    let selected = RwSignal::new(None::<Operation>);
    view! {
        <TopBar title="Explorateur d'API"/>
        <div class="page"><div class="api-layout">
            <section class="card api-list" aria-label="Opérations">
                <div class="toolbar">
                    <input class="input grow" placeholder="Rechercher : contents, publish, sitemap…" aria-label="Rechercher une opération"
                        prop:value=move || query.get() on:input=move |ev| query.set(event_target_value(&ev))/>
                    <select class="select" style="width:170px" aria-label="API" on:change=move |ev| surface.set(event_target_value(&ev))>
                        <option value="">"Toutes les API"</option>
                        <option value="Management API">"Management"</option>
                        <option value="Delivery API">"Delivery"</option>
                        <option value="Preview API">"Preview"</option>
                        <option value="MCP">"MCP"</option>
                    </select>
                </div>
                <Transition fallback=|| view! { <Loading/> }>
                {move || ops.get().map(|r| match r {
                    Err(e) => view! { <div class="banner banner-error" style="margin:16px">{e}</div> }.into_any(),
                    Ok(list) => {
                        let q = query.get().to_lowercase();
                        let s = surface.get();
                        let rows = list.into_iter()
                            .filter(|o| s.is_empty() || o.surface.label() == s)
                            .filter(|o| q.is_empty() || o.id().to_lowercase().contains(&q) || o.summary.to_lowercase().contains(&q))
                            .collect::<Vec<_>>();
                        let count = rows.len();
                        view! {
                            <p class="help" style="padding:0 16px">{format!("{count} opération(s)")}</p>
                            <ul class="api-ops">{rows.into_iter().map(|o| {
                                let id = o.id();
                                let current = id.clone();
                                let pick = o.clone();
                                view! {
                                    <li><button class="api-op" data-testid="api-op" data-op=id.clone()
                                        class:active=move || selected.with(|s| s.as_ref().is_some_and(|x| x.id() == current))
                                        on:click=move |_| selected.set(Some(pick.clone()))>
                                        <span class=format!("api-method api-{}", o.method.to_lowercase())>{o.method.clone()}</span>
                                        <span class="api-path mono">{o.path.clone()}</span>
                                    </button></li>
                                }
                            }).collect::<Vec<_>>()}</ul>
                        }.into_any()
                    }
                })}
                </Transition>
            </section>
            {move || match selected.get() {
                None => view! { <section class="card api-detail"><div class="card-body"><p class="help">
                    "Choisissez une opération. Les requêtes sont envoyées avec vos droits sur cet espace ; celles qui modifient des données demandent une confirmation."
                </p></div></section> }.into_any(),
                Some(op) => view! { <OperationPanel op=op/> }.into_any(),
            }}
        </div></div>
    }
}

#[component]
fn OperationPanel(op: Operation) -> impl IntoView {
    let space = current_space();
    let slug = space_slug();
    let values = RwSignal::new(BTreeMap::from([(
        "space".to_string(),
        slug.get_untracked(),
    )]));
    let extra = RwSignal::new(String::new());
    let token = RwSignal::new(String::new());
    let if_match = RwSignal::new(String::new());
    let body = RwSignal::new(
        op.body
            .as_ref()
            .and_then(|b| serde_json::to_string_pretty(b).ok())
            .unwrap_or_else(|| {
                if op.mutates() && op.method != "DELETE" {
                    "{}".into()
                } else {
                    String::new()
                }
            }),
    );
    let confirmed = RwSignal::new(false);
    let sending = RwSignal::new(false);
    let response = RwSignal::new(None::<Result<RawResponse, String>>);
    let op = StoredValue::new(op);
    let url =
        Memo::new(move |_| op.with_value(|o| explorer::build_url(o, &values.get(), &extra.get())));
    let missing_scope = op.with_value(|o| {
        o.scope
            .clone()
            .filter(|s| s.contains(':') && !can(&space.get_untracked(), s))
    });
    let callable = op.with_value(|o| o.surface.callable());
    let mutates = op.with_value(Operation::mutates);
    let has_body = op.with_value(|o| o.body.is_some() || (o.mutates() && o.method != "DELETE"));
    let delivery = op.with_value(|o| o.surface == Surface::Delivery);
    let body_error = Memo::new(move |_| {
        let text = body.get();
        (has_body
            && !text.trim().is_empty()
            && serde_json::from_str::<serde_json::Value>(&text).is_err())
        .then_some("JSON invalide")
    });
    let send = move |_| {
        let Ok(target) = url.get_untracked() else {
            return;
        };
        let method = op.with_value(|o| o.method.clone());
        let payload = has_body
            .then(|| body.get_untracked())
            .filter(|b| !b.trim().is_empty());
        let bearer = delivery.then(|| token.get_untracked());
        let version = if_match.get_untracked();
        sending.set(true);
        response.set(None);
        spawn_local(async move {
            let r = api::raw(
                &method,
                &target,
                payload.as_deref(),
                bearer.as_deref(),
                Some(version.trim()),
            )
            .await;
            sending.set(false);
            confirmed.set(false);
            response.set(Some(r));
        });
    };
    let curl = move || {
        url.get().ok().map(|u| {
            let origin = web_sys::window()
                .and_then(|w| w.location().origin().ok())
                .unwrap_or_default();
            op.with_value(|o| {
                explorer::curl(o, &origin, &u, has_body.then(|| body.get()).as_deref())
            })
        })
    };
    view! {
        <section class="card api-detail" data-testid="api-detail">
            <div class="card-head">
                <h3><span class=op.with_value(|o| format!("api-method api-{}", o.method.to_lowercase()))>{op.with_value(|o| o.method.clone())}</span>
                    " "<span class="mono">{op.with_value(|o| o.path.clone())}</span></h3>
                <span class="tag">{op.with_value(|o| o.surface.label())}</span>
            </div>
            <div class="card-body">
                <p>{op.with_value(|o| o.summary.clone())}</p>
                {op.with_value(|o| o.description.clone()).map(|d| view! { <p class="help">{d}</p> })}
                {op.with_value(|o| o.scope.clone()).map(|s| view! { <p class="small">"Droit requis : "<code>{s}</code></p> })}
                {missing_scope.map(|s| view! { <div class="banner banner-warn">{format!("Votre rôle n’a pas le droit {s} : la requête sera refusée (403).")}</div> })}
                {(!callable).then(|| view! { <div class="banner banner-info">"Cette API s’appelle avec un jeton d’aperçu ou un client MCP : l’explorateur la documente sans l’appeler."</div> })}
                {op.with_value(|o| o.params.clone()).into_iter().map(|p| {
                    let name = p.name.clone();
                    let key = p.name.clone();
                    view! { <label class="field"><span class="label">{format!("{} ({}{})", p.name, if p.location == "path" { "chemin" } else { "requête" }, if p.required { ", requis" } else { "" })}</span>
                        <input class="input mono" data-param=name.clone() prop:value=move || values.with(|v| v.get(&name).cloned().unwrap_or_default())
                            on:input=move |ev| { let v = event_target_value(&ev); values.update(|m| { m.insert(key.clone(), v); }); }/></label> }
                }).collect::<Vec<_>>()}
                <label class="field"><span class="label">"Autres paramètres de requête"</span>
                    <input class="input mono" placeholder="locale=fr-FR&limit=20" data-testid="api-query" prop:value=move || extra.get() on:input=move |ev| extra.set(event_target_value(&ev))/></label>
                {delivery.then(|| view! { <label class="field"><span class="label">"Jeton de distribution"</span>
                    <input class="input mono" type="password" autocomplete="off" placeholder="ecms_dlv_…" data-testid="api-token" prop:value=move || token.get() on:input=move |ev| token.set(event_target_value(&ev))/>
                    <span class="help">"Utilisé pour cette requête uniquement, jamais enregistré."</span></label> })}
                {mutates.then(|| view! { <label class="field"><span class="label">"If-Match (version attendue, optionnel)"</span>
                    <input class="input mono" prop:value=move || if_match.get() on:input=move |ev| if_match.set(event_target_value(&ev))/></label> })}
                {has_body.then(|| view! { <label class="field"><span class="label">"Corps JSON"</span>
                    <textarea class="textarea mono" rows="8" data-testid="api-body" prop:value=move || body.get() on:input=move |ev| body.set(event_target_value(&ev))></textarea>
                    {move || body_error.get().map(|e| view! { <span class="help" style="color:var(--ec-danger)">{e}</span> })}</label> })}
                <p class="small mono api-url" data-testid="api-url">{move || match url.get() { Ok(u) => u, Err(e) => e }}</p>
                {mutates.then(|| view! { <label class="check"><input type="checkbox" data-testid="api-confirm" prop:checked=move || confirmed.get()
                    on:change=move |ev| confirmed.set(event_target_checked(&ev))/>" Cette requête modifie les données de l’espace : je confirme l’envoi."</label> })}
                <div class="toolbar" style="padding:12px 0">
                    <button class="btn btn-primary" data-testid="api-send"
                        disabled=move || !callable || sending.get() || url.get().is_err() || body_error.get().is_some() || (mutates && !confirmed.get())
                        on:click=send>{move || if sending.get() { "Envoi…" } else { "Envoyer" }}</button>
                </div>
                <details><summary class="small">"Commande curl équivalente"</summary>
                    <pre class="textarea code api-curl" data-testid="api-curl">{curl}</pre></details>
                {move || response.get().map(|r| match r {
                    Err(e) => view! { <div class="banner banner-error">{e}</div> }.into_any(),
                    Ok(res) => {
                        let ok = (200..300).contains(&res.status);
                        let shown = res.headers.iter()
                            .filter(|(k, _)| matches!(k.as_str(), "content-type" | "etag" | "location" | "x-request-id" | "cache-control"))
                            .map(|(k, v)| format!("{k}: {v}"))
                            .collect::<Vec<_>>();
                        view! {
                            <div class="api-response" data-testid="api-response">
                                <p><span class=if ok { "badge badge-published plain" } else { "badge badge-changed plain" } data-testid="api-status">{format!("HTTP {}", res.status)}</span>
                                    <span class="small muted">{format!(" · {:.0} ms", res.millis)}</span></p>
                                <pre class="small mono">{shown.join("\n")}</pre>
                                <pre class="textarea code api-body-out" data-testid="api-response-body">{pretty(&res.body)}</pre>
                            </div>
                        }.into_any()
                    }
                })}
            </div>
        </section>
    }
}
