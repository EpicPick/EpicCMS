//! Space settings: general & locales, preview, API tokens, webhooks, members, redirects.
use crate::api;
use crate::app::{TopBar, current_space, refresh_session, space_slug};
use crate::state::{can, state};
use crate::ui::{Loading, Modal, copy_to_clipboard, relative};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

mod commerce;
mod compatibility;
mod storyblok;
mod workflow;

pub const SCOPES: [&str; 14] = [
    "spaces:read",
    "schemas:read",
    "schemas:write",
    "content:read",
    "content:write",
    "content:destructive",
    "content:publish",
    "assets:read",
    "assets:write",
    "preview:read",
    "export:read",
    "import:write",
    "settings:write",
    "audit:read",
];

#[component]
pub fn Settings() -> impl IntoView {
    let tab = RwSignal::new("general".to_string());
    view! {
        <TopBar title="Paramètres"/>
        <div class="page"><div class="page-narrow">
            <div class="tabs" role="tablist" style="margin-bottom:20px">
                {[("general", "Général"), ("workflow","Validation"), ("preview", "Aperçu"), ("tokens", "Jetons API"), ("webhooks", "Webhooks"), ("members", "Membres"), ("redirects", "Redirections"), ("commerce", "Boutique"), ("storyblok","Import Storyblok")].into_iter().map(|(k, l)| view! {
                    <button class="tab" role="tab" aria-selected=move || (tab.get() == k).to_string() on:click=move |_| tab.set(k.to_string()) data-tab=k>{l}</button>
                }).collect::<Vec<_>>()}
            </div>
            {move || match tab.get().as_str() {
                "preview" => view! { <PreviewSettings/> }.into_any(),
                "tokens" => view! { <Tokens kind_filter=None/> }.into_any(),
                "webhooks" => view! { <Webhooks/> }.into_any(),
                "members" => view! { <Members/> }.into_any(),
                "redirects" => view! { <Redirects/> }.into_any(),
                "storyblok" => view! { <storyblok::Import/> }.into_any(),
                "commerce" => view! { <commerce::Panel/> }.into_any(),
                "workflow" => view! { <workflow::SettingsPanel/> }.into_any(),
                _ => view! { <General/> }.into_any(),
            }}
        </div></div>
    }
}

/// Reads the route and app state synchronously: the returned future runs outside
/// the reactive owner, where contexts are unavailable.
fn save_space(req: UpdateSpaceRequest) -> impl std::future::Future<Output = ()> {
    let slug = space_slug().get_untracked();
    let st = state();
    async move {
        match api::patch::<_, SpaceDto>(&format!("spaces/{slug}"), &req).await {
            Ok(_) => {
                refresh_session().await;
                st.toast("Paramètres enregistrés");
            }
            Err(e) => st.error(e.message()),
        }
    }
}

#[component]
fn General() -> impl IntoView {
    let space = current_space();
    let s = space.get_untracked().expect("space");
    let name = RwSignal::new(s.name.clone());
    let locales = RwSignal::new(s.locales.join(", "));
    let default_locale = RwSignal::new(s.default_locale.clone());
    let fallbacks = RwSignal::new(
        s.locale_fallbacks
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", "),
    );
    let guidelines = RwSignal::new(s.guidelines.clone());
    let writable = can(&space.get_untracked(), "settings:write");
    let save = move |_| {
        let req = UpdateSpaceRequest {
            name: Some(name.get_untracked()),
            locales: Some(
                locales
                    .get_untracked()
                    .split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect(),
            ),
            default_locale: Some(default_locale.get_untracked()),
            locale_fallbacks: Some(
                fallbacks
                    .get_untracked()
                    .split(',')
                    .filter_map(|p| p.split_once('='))
                    .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
                    .collect(),
            ),
            guidelines: Some(guidelines.get_untracked()),
            ..Default::default()
        };
        spawn_local(save_space(req));
    };
    view! {
        <section class="card"><div class="card-body">
            <div class="form-grid">
                <div class="field"><label class="label">"Nom de l'espace"</label><input class="input" prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></div>
                <div class="field"><label class="label">"Identifiant"</label><input class="input mono" prop:value=s.slug.clone() disabled/></div>
            </div>
            <div class="form-grid" style="margin-top:16px">
                <div class="field"><label class="label">"Locales (BCP 47)"</label><input class="input mono" prop:value=move || locales.get() on:input=move |ev| locales.set(event_target_value(&ev))/><span class="help">"Séparées par des virgules, ex. fr-FR, en-GB"</span></div>
                <div class="field"><label class="label">"Locale par défaut"</label><input class="input mono" prop:value=move || default_locale.get() on:input=move |ev| default_locale.set(event_target_value(&ev))/></div>
            </div>
            <div class="field"><label class="label">"Repli de locales"</label><input class="input mono" placeholder="fr-BE=fr-FR" prop:value=move || fallbacks.get() on:input=move |ev| fallbacks.set(event_target_value(&ev))/>
                <span class="help">"Chaîne explicite et déterministe, puis locale par défaut (paramètre fallback=chain de la Delivery API)."</span></div>
            <div class="field"><label class="label">"Consignes éditoriales (exposées aux agents comme donnée)"</label><textarea class="textarea" prop:value=move || guidelines.get() on:input=move |ev| guidelines.set(event_target_value(&ev))></textarea></div>
            <button class="btn btn-primary" style="margin-top:16px" disabled=!writable on:click=save>"Enregistrer"</button>
            <crate::projects::TemplateSwitch/>
        </div></section>
    }
}

#[component]
fn PreviewSettings() -> impl IntoView {
    let space = current_space();
    let s = space.get_untracked().expect("space");
    let url = RwSignal::new(s.preview_url.clone().unwrap_or_default());
    let origins = RwSignal::new(s.preview_origins.join("\n"));
    let writable = can(&space.get_untracked(), "settings:write");
    let save = move |_| {
        let req = UpdateSpaceRequest {
            preview_url: Some(Some(url.get_untracked()).filter(|u| !u.trim().is_empty())),
            preview_origins: Some(
                origins
                    .get_untracked()
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect(),
            ),
            ..Default::default()
        };
        spawn_local(save_space(req));
    };
    let bridge = r#"<script type="module">
  import { createBridge } from 'CMS_ORIGIN/sdk/preview-bridge.js';
  createBridge({
    cmsOrigin: 'CMS_ORIGIN',
    siteBlocks: { hero: [1], cards: [1], card: [1] },
    incremental: true,
    onInit: async (ctx) => render((await ctx.fetchDraft()).data),
    onContentUpdated: (doc) => render({ content: doc.fields }),
  });
</script>"#
        .replace(
            "CMS_ORIGIN",
            &web_sys::window()
                .and_then(|w| w.location().origin().ok())
                .unwrap_or_default(),
        );
    view! {
        <section class="card"><div class="card-body">
            <div class="field"><label class="label">"URL d'aperçu du site"</label><input class="input mono" placeholder="https://mon-site.example/" prop:value=move || url.get() on:input=move |ev| url.set(event_target_value(&ev))/>
                <span class="help">"Chargée dans l'iframe avec ?epic_preview=<session>&path=…&locale=… — le jeton ne transite jamais par l'URL."</span></div>
            <div class="field"><label class="label">"Origines autorisées (une par ligne)"</label><textarea class="textarea mono" prop:value=move || origins.get() on:input=move |ev| origins.set(event_target_value(&ev))></textarea>
                <span class="help">"Seules ces origines peuvent échanger des messages avec l'éditeur et lire la Preview API (CORS)."</span></div>
            <button class="btn btn-primary" style="margin-top:16px" disabled=!writable on:click=save>"Enregistrer"</button>
        </div></section>
        <compatibility::SiteCompatibility/>
        <section class="card" style="margin-top:20px"><div class="card-head"><h3>"Intégrer le Preview Bridge"</h3></div><div class="card-body">
            <p class="small muted" style="margin-bottom:10px">"Aucun framework imposé : marquez vos blocs avec data-epic-block-id, autorisez l'iframe (CSP frame-ancestors) et chargez le bridge."</p>
            <pre class="textarea code" style="white-space:pre-wrap;min-height:auto">{bridge}</pre>
        </div></section>
    }
}

#[component]
pub fn Tokens(kind_filter: Option<&'static str>) -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let space = current_space();
    let reload = RwSignal::new(0);
    let tokens = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move { api::get::<Vec<TokenDto>>(&format!("spaces/{s}/tokens")).await }
    });
    let show_new = RwSignal::new(false);
    let secret = RwSignal::new(None::<CreatedToken>);
    let revoke = move |id: uuid::Uuid| {
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::delete(&format!("spaces/{s}/tokens/{id}")).await {
                Ok(()) => {
                    st.toast("Jeton révoqué");
                    reload.update(|n| *n += 1);
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    view! {
        <section class="card">
            <div class="card-head"><h3>{if kind_filter == Some("mcp") { "Jetons MCP" } else { "Jetons d'API" }}</h3><span class="spacer"></span>
                <button class="btn btn-sm btn-primary" disabled=move || !can(&space.get(), "settings:write") on:click=move |_| show_new.set(true) data-testid="new-token">"＋ Nouveau jeton"</button></div>
            {move || secret.get().map(|c| view! {
                <div class="banner banner-ok" style="margin:12px 16px" data-testid="token-secret">
                    <div class="grow"><strong>"Copiez ce jeton maintenant, il ne sera plus affiché : "</strong><code style="word-break:break-all">{c.secret.clone()}</code></div>
                    <button class="btn btn-sm" on:click=move |_| copy_to_clipboard(&c.secret)>"Copier"</button>
                </div>
            })}
            <Suspense fallback=|| view! { <Loading/> }>
            {move || tokens.get().map(|r| match r {
                Err(e) => view! { <div class="banner banner-error" style="margin:16px">{e.message()}</div> }.into_any(),
                Ok(list) => view! {
                    <table class="table"><thead><tr><th>"Nom"</th><th>"Type"</th><th>"Préfixe"</th><th>"Scopes"</th><th>"Dernier usage"</th><th>"État"</th><th></th></tr></thead><tbody>
                    {list.into_iter().filter(|t| kind_filter.is_none_or(|k| t.kind == k)).map(|t| { let id = t.id; let active = t.revoked_at.is_none(); view! {
                        <tr><td><strong>{t.name.clone()}</strong></td><td><span class="tag">{t.kind.clone()}</span></td><td class="mono xs">{format!("{}…", t.prefix)}</td>
                            <td class="xs">{if t.scopes.is_empty() { "lecture publiée".to_string() } else { t.scopes.join(", ") }}</td>
                            <td class="small muted">{t.last_used_at.map(|d| relative(&d)).unwrap_or_else(|| "jamais".into())}</td>
                            <td>{if active { view! { <span class="badge badge-published">"actif"</span> }.into_any() } else { view! { <span class="badge">"révoqué"</span> }.into_any() }}</td>
                            <td>{active.then(|| view! { <button class="btn btn-sm btn-danger" on:click=move |_| revoke(id)>"Révoquer"</button> })}</td></tr>
                    }}).collect::<Vec<_>>()}
                    </tbody></table>
                }.into_any(),
            })}
            </Suspense>
        </section>
        {move || show_new.get().then(|| view! { <NewTokenDialog default_kind=kind_filter.unwrap_or("delivery") on_close=Callback::new(move |_| show_new.set(false))
            on_created=Callback::new(move |c: CreatedToken| { show_new.set(false); secret.set((!c.secret.is_empty()).then_some(c)); reload.update(|n| *n += 1); })/> })}
    }
}

#[component]
fn NewTokenDialog(
    default_kind: &'static str,
    on_close: Callback<()>,
    on_created: Callback<CreatedToken>,
) -> impl IntoView {
    let slug = space_slug();
    let space = current_space();
    let kind = RwSignal::new(default_kind.to_string());
    let providers = LocalResource::new(|| api::get::<serde_json::Value>("auth/providers"));
    let oauth = RwSignal::new(false);
    let client = RwSignal::new(String::new());
    let subject = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let scopes = RwSignal::new(vec![
        "content:read".to_string(),
        "schemas:read".to_string(),
        "spaces:read".to_string(),
    ]);
    let days = RwSignal::new(if default_kind == "delivery" {
        String::new()
    } else {
        "90".into()
    });
    let error = RwSignal::new(None::<String>);
    let mine: Vec<String> = space.get_untracked().map(|s| s.scopes).unwrap_or_default();
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let req = CreateTokenRequest {
            oauth: (kind.get_untracked() == "mcp" && oauth.get_untracked()).then(|| OAuthBinding {
                client_id: client.get_untracked(),
                subject: subject.get_untracked(),
            }),
            kind: kind.get_untracked(),
            name: name.get_untracked(),
            scopes: if kind.get_untracked() == "delivery" {
                vec![]
            } else {
                scopes.get_untracked()
            },
            expires_in_days: days.get_untracked().parse().ok(),
        };
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::post::<_, CreatedToken>(&format!("spaces/{s}/tokens"), &req).await {
                Ok(c) => on_created.run(c),
                Err(e) => error.set(Some(e.message())),
            }
        });
    };
    view! {
        <Modal title="Nouveau jeton" on_close=on_close>
            <form on:submit=submit>
                <div class="dialog-body">
                    {move || error.get().map(|e| view! { <div class="banner banner-error" style="margin-bottom:12px">{e}</div> })}
                    <div class="field"><label class="label">"Type"</label>
                        <div class="segmented">{[("delivery", "Delivery (public)"), ("management", "Management"), ("mcp", "MCP (agents)")].into_iter().map(|(k, l)| view! {
                            <button type="button" aria-pressed=move || (kind.get() == k).to_string() on:click=move |_| kind.set(k.to_string())>{l}</button>
                        }).collect::<Vec<_>>()}</div></div>
                    <div class="field"><label class="label" for="tok-name">"Nom"</label><input id="tok-name" class="input" required prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></div>
                    {move ||(kind.get()=="mcp" && providers.get().and_then(Result::ok).is_some_and(|p|p["mcpOAuth"]==true)).then(||view!{
                        <label class="check"><input type="checkbox" prop:checked=move ||oauth.get() on:change=move |ev|oauth.set(event_target_checked(&ev))/>"Autoriser un client OAuth 2.1"</label>
                        {move ||oauth.get().then(||view!{
                            <label class="field">"Client ID"<input class="input" required maxlength="255" prop:value=move ||client.get() on:input=move |ev|client.set(event_target_value(&ev))/></label>
                            <label class="field">"Sujet (sub)"<input class="input" required maxlength="255" prop:value=move ||subject.get() on:input=move |ev|subject.set(event_target_value(&ev))/></label>
                            <p class="help">"Le fournisseur délivre le jeton. Cette autorisation fixe les droits maximums dans cet espace."</p>
                        })}
                    })}
                    {move || (kind.get() != "delivery").then(|| { let mine = mine.clone(); view! {
                        <div class="field"><span class="label">"Scopes (limités aux vôtres)"</span>
                            <div class="form-grid" style="gap:4px">
                            {SCOPES.iter().filter(|s| mine.contains(&s.to_string())).map(|s| { let s = s.to_string(); let s2 = s.clone(); let s3 = s.clone(); view! {
                                <label class="check xs"><input type="checkbox" prop:checked=move || scopes.get().contains(&s3) on:change=move |ev| { let on = event_target_checked(&ev); let s = s2.clone(); scopes.update(|v| { v.retain(|x| x != &s); if on { v.push(s); } }); }/>{s.clone()}</label>
                            }}).collect::<Vec<_>>()}</div>
                            <span class="help">"Recommandé pour les agents : préparer les brouillons sans content:publish."</span></div>
                    }})}
                    <div class="field"><label class="label" for="tok-days">"Expiration (jours, vide = jamais pour Delivery)"</label><input id="tok-days" class="input" type="number" prop:value=move || days.get() on:input=move |ev| days.set(event_target_value(&ev))/></div>
                </div>
                <div class="dialog-foot"><button type="button" class="btn" on:click=move |_| on_close.run(())>"Annuler"</button><button class="btn btn-primary" type="submit">"Créer"</button></div>
            </form>
        </Modal>
    }
}

#[component]
fn Webhooks() -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let reload = RwSignal::new(0);
    let hooks = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move { api::get::<Vec<WebhookDto>>(&format!("spaces/{s}/webhooks")).await }
    });
    let name = RwSignal::new(String::new());
    let url = RwSignal::new(String::new());
    let secret = RwSignal::new(None::<String>);
    let deliveries = RwSignal::new(None::<(uuid::Uuid, Vec<WebhookDeliveryDto>)>);
    let create = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = slug.get_untracked();
        let req = CreateWebhookRequest {
            name: name.get_untracked(),
            url: url.get_untracked(),
            events: vec!["content.published".into(), "content.unpublished".into()],
            allow_private_network: false,
        };
        spawn_local(async move {
            match api::post::<_, WebhookWithSecret>(&format!("spaces/{s}/webhooks"), &req).await {
                Ok(w) => {
                    secret.set(Some(w.secret));
                    reload.update(|n| *n += 1);
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    let show = move |id: uuid::Uuid| {
        let s = slug.get_untracked();
        spawn_local(async move {
            if let Ok(d) =
                api::get::<Vec<WebhookDeliveryDto>>(&format!("spaces/{s}/webhooks/{id}/deliveries"))
                    .await
            {
                deliveries.set(Some((id, d)));
            }
        });
    };
    view! {
        <section class="card"><div class="card-head"><h3>"Webhooks signés (HMAC-SHA256)"</h3></div>
            <form class="toolbar" on:submit=create>
                <input class="input" placeholder="Nom" required prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/>
                <input class="input mono grow" placeholder="https://exemple.com/hooks/epiccms" required prop:value=move || url.get() on:input=move |ev| url.set(event_target_value(&ev))/>
                <button class="btn btn-primary" type="submit">"Ajouter"</button>
            </form>
            {move || secret.get().map(|s| view! { <div class="banner banner-ok" style="margin:12px 16px"><strong>"Secret de signature (affiché une seule fois) : "</strong><code>{s}</code></div> })}
            <Suspense fallback=|| view! { <Loading/> }>
            {move || hooks.get().map(|r| match r {
                Err(e) => view! { <div class="banner banner-error" style="margin:16px">{e.message()}</div> }.into_any(),
                Ok(list) => view! {
                    <table class="table"><thead><tr><th>"Nom"</th><th>"URL"</th><th>"Événements"</th><th></th></tr></thead><tbody>
                    {list.into_iter().map(|w| { let id = w.id; view! {
                        <tr><td><strong>{w.name.clone()}</strong></td><td class="mono xs">{w.url.clone()}</td><td class="xs">{w.events.join(", ")}</td>
                            <td><button class="btn btn-sm" on:click=move |_| show(id)>"Livraisons"</button></td></tr>
                    }}).collect::<Vec<_>>()}
                    </tbody></table>
                }.into_any(),
            })}
            </Suspense>
            {move || deliveries.get().map(|(_, list)| view! {
                <div class="card-body"><h3 style="margin-bottom:8px">"Dernières livraisons"</h3>
                    <table class="table"><thead><tr><th>"Événement"</th><th>"État"</th><th>"Tentatives"</th><th>"Code"</th><th>"Erreur"</th></tr></thead><tbody>
                    {list.into_iter().map(|d| view! { <tr><td class="mono xs">{d.event_type}</td><td>{d.status}</td><td>{d.attempts}</td><td>{d.last_status_code.map(|c| c.to_string()).unwrap_or_default()}</td><td class="xs">{d.last_error.unwrap_or_default()}</td></tr> }).collect::<Vec<_>>()}
                    </tbody></table></div>
            })}
        </section>
    }
}

#[component]
fn Members() -> impl IntoView {
    use epiccms_domain::auth::Scope;
    let st = state();
    let slug = space_slug();
    let space = current_space();
    let reload = RwSignal::new(0);
    let members = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move { api::get::<Vec<MemberDto>>(&format!("spaces/{s}/members")).await }
    });
    let email = RwSignal::new(String::new());
    let role = RwSignal::new("editor".to_string());
    let add = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = slug.get_untracked();
        let req = UpsertMemberRequest {
            email: email.get_untracked(),
            role: role.get_untracked(),
        };
        spawn_local(async move {
            match api::post::<_, MemberDto>(&format!("spaces/{s}/members"), &req).await {
                Ok(_) => {
                    st.toast("Membre ajouté");
                    reload.update(|n| *n += 1);
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    let remove = move |id: uuid::Uuid| {
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::delete(&format!("spaces/{s}/members/{id}")).await {
                Ok(()) => reload.update(|n| *n += 1),
                Err(e) => st.error(e.message()),
            }
        });
    };
    let writable = move || can(&space.get(), "members:write");
    let roles = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        let allowed = writable();
        async move {
            if allowed {
                api::get::<Vec<CustomRoleDto>>(&format!("spaces/{s}/roles")).await
            } else {
                Ok(vec![])
            }
        }
    });
    let draft = RwSignal::new(None::<CustomRoleDto>);
    let save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(req) = draft.get_untracked() else {
            return;
        };
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::post::<_, CustomRoleDto>(&format!("spaces/{s}/roles"), &req).await {
                Ok(_) => {
                    draft.set(None);
                    reload.update(|v| *v += 1);
                    st.toast("Rôle enregistré");
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    let delete_role = move |id: uuid::Uuid| {
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::delete(&format!("spaces/{s}/roles/{id}")).await {
                Ok(()) => reload.update(|v| *v += 1),
                Err(e) => st.error(e.message()),
            }
        });
    };
    view! {
        <section class="card"><div class="card-head"><h3>"Membres et rôles"</h3></div>
            <form class="toolbar" on:submit=add>
                <input class="input grow" type="email" placeholder="email@exemple.com" required prop:value=move || email.get() on:input=move |ev| email.set(event_target_value(&ev))/>
                <select class="select" aria-label="Rôle du membre" style="width:160px" prop:value=move || role.get() on:change=move |ev| role.set(event_target_value(&ev))>
                    {["editor", "publisher", "developer", "viewer", "admin", "owner"].into_iter().map(|r| view! { <option value=r selected=r == "editor">{r}</option> }).collect::<Vec<_>>()}
                    {move || roles.get().and_then(Result::ok).unwrap_or_default().into_iter().map(|r|view!{<option value=r.name.clone()>{r.name.clone()}</option>}).collect_view()}
                </select>
                <button class="btn btn-primary" type="submit" disabled=move || !writable()>"Ajouter ou modifier"</button>
            </form>
            <p class="help" style="padding:8px 16px">"Un éditeur ne peut pas publier ; un publisher publie ; un développeur gère les schémas sans publier."</p>
            <Suspense fallback=|| view! { <Loading/> }>
            {move || members.get().map(|r| match r {
                Err(e) => view! { <div class="banner banner-error" style="margin:16px">{e.message()}</div> }.into_any(),
                Ok(list) => view! {
                    <table class="table"><thead><tr><th>"Nom"</th><th>"E-mail"</th><th>"Rôle"</th><th></th></tr></thead><tbody>
                    {list.into_iter().map(|m| { let id = m.user_id; view! {
                        <tr><td>{m.display_name.clone()}</td><td class="small">{m.email.clone()}</td><td><span class="tag">{m.role.clone()}</span></td>
                            <td><button class="btn btn-sm btn-ghost" disabled=move || !writable() on:click=move |_|{email.set(m.email.clone()); role.set(m.role.clone());}>"Modifier"</button>
                            <button class="btn btn-sm btn-ghost" disabled=move || !writable() on:click=move |_| remove(id)>"Retirer"</button></td></tr>
                    }}).collect::<Vec<_>>()}
                    </tbody></table>
                }.into_any(),
            })}
            </Suspense>
        </section>
        <Show when=writable>
            <section class="card">
                <div class="card-head"><h3 class="grow">"Rôles sur mesure"</h3>
                    <button class="btn btn-sm btn-primary" on:click=move |_|draft.set(Some(CustomRoleDto{id:None,name:String::new(),version:0,scopes:vec![Scope::ContentRead,Scope::AssetsRead]}))>"Nouveau rôle"</button>
                </div>
                {move ||roles.get().map(|r|match r{
                    Err(e)=>view!{<p class="banner banner-error">{e.message()}</p>}.into_any(),
                    Ok(list)=>list.into_iter().map(|r|{
                        let id=r.id;
                        view!{<div class="toolbar"><strong class="grow">{r.name.clone()}</strong>
                            <button class="btn btn-sm" on:click=move |_|draft.set(Some(r.clone()))>"Modifier"</button>
                            <button class="btn btn-sm btn-ghost" on:click=move |_|if let Some(id)=id{delete_role(id)}>"Supprimer"</button>
                        </div>}
                    }).collect_view().into_any()
                })}
            </section>
            <Show when=move ||draft.with(Option::is_some)>
                <Modal title="Rôle sur mesure" on_close=Callback::new(move |_|draft.set(None))>
                    <form class="dialog-body col" on:submit=save>
                        <label>"Nom du rôle"<input class="input" required maxlength="60" prop:value=move ||draft.with(|d|d.as_ref().map(|r|r.name.clone()).unwrap_or_default()) on:input=move |ev|draft.update(|d|if let Some(r)=d{r.name=event_target_value(&ev)})/></label>
                        <p class="help">"Accès inclus : espace et définition des composants. Les modifications s’appliquent à tous les membres de ce rôle."</p>
                        {Scope::CUSTOM.into_iter().map(|(scope,label)|view!{
                            <label class="row"><input type="checkbox" prop:checked=move ||draft.with(|d|d.as_ref().is_some_and(|r|r.scopes.contains(&scope))) on:change=move |ev|draft.update(|d|if let Some(r)=d{
                                r.scopes.retain(|s|*s!=scope);
                                if event_target_checked(&ev){r.scopes.push(scope)}
                            })/>{label}</label>
                        }).collect_view()}
                        <button class="btn btn-primary" type="submit">"Enregistrer le rôle"</button>
                    </form>
                </Modal>
            </Show>
        </Show>
    }
}

#[component]
fn Redirects() -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let reload = RwSignal::new(0);
    let list = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move { api::get::<Vec<RedirectDto>>(&format!("spaces/{s}/redirects")).await }
    });
    let from = RwSignal::new(String::new());
    let to = RwSignal::new(String::new());
    let add = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = slug.get_untracked();
        let req = CreateRedirectRequest {
            from: from.get_untracked(),
            to: to.get_untracked(),
            status: Some(301),
        };
        spawn_local(async move {
            match api::post::<_, RedirectDto>(&format!("spaces/{s}/redirects"), &req).await {
                Ok(_) => reload.update(|n| *n += 1),
                Err(e) => st.error(e.message()),
            }
        });
    };
    view! {
        <section class="card"><div class="card-head"><h3>"Redirections (données exposées par la Delivery API)"</h3></div>
            <form class="toolbar" on:submit=add>
                <input class="input mono grow" placeholder="/ancien-chemin" required prop:value=move || from.get() on:input=move |ev| from.set(event_target_value(&ev))/>
                <input class="input mono grow" placeholder="/nouveau-chemin" required prop:value=move || to.get() on:input=move |ev| to.set(event_target_value(&ev))/>
                <button class="btn btn-primary" type="submit">"Ajouter (301)"</button>
            </form>
            {move || list.get().map(|r| match r {
                Ok(items) => view! {
                    <table class="table"><tbody>{items.into_iter().map(|r| view! { <tr><td class="mono small">{r.from}</td><td>"→"</td><td class="mono small">{r.to}</td><td>{r.status}</td></tr> }).collect::<Vec<_>>()}</tbody></table>
                }.into_any(),
                Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
            })}
        </section>
    }
}
