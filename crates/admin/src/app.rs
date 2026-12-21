//! Router, session bootstrap, login and application shell.
use crate::api;
use crate::state::{AppState, state};
use crate::ui::{BrandMark, Icon, Loading, Toasts};
use epiccms_shared_contracts::{LoginRequest, SessionInfo, SpaceDto};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::{Outlet, ParentRoute, Route, Router, Routes};
use leptos_router::hooks::{use_location, use_navigate, use_params_map, use_query_map};
use leptos_router::path;

#[component]
pub fn App() -> impl IntoView {
    let st = AppState::new();
    crate::state::install(st);
    provide_context(st);
    view! {
        <Router>
            <Routes fallback=|| view! { <div class="page"><h1>"Page introuvable"</h1></div> }>
                <Route path=path!("/login") view=Login/>
                <Route path=path!("/") view=|| view! { <Session><Home/></Session> }/>
                <Route path=path!("/s/:space/edit/:id") view=|| view! { <Session><crate::editor::Editor/></Session> }/>
                <ParentRoute path=path!("/s/:space") view=|| view! { <Session><Shell/></Session> }>
                    <Route path=path!("") view=crate::pages::dashboard::Dashboard/>
                    <Route path=path!("contents") view=crate::pages::contents::Contents/>
                    <Route path=path!("campaigns") view=crate::pages::campaigns::Campaigns/>
                    <Route path=path!("submissions") view=crate::pages::submissions::Submissions/>
                    <Route path=path!("experiments") view=crate::pages::experiments::Experiments/>
                    <Route path=path!("components") view=crate::pages::components::Components/>
                    <Route path=path!("media") view=crate::pages::media::Media/>
                    <Route path=path!("settings") view=crate::pages::settings::Settings/>
                    <Route path=path!("agents") view=crate::pages::agents::Agents/>
                    <Route path=path!("audit") view=crate::pages::audit::Audit/>
                    <Route path=path!("api") view=crate::pages::explorer::Explorer/>
                </ParentRoute>
            </Routes>
            <EpicRoot/>
            <Toasts/>
        </Router>
    }
}

/// Epic lives above the routes: available on every screen of a space, editor included,
/// and the conversation survives navigation.
#[component]
fn EpicRoot() -> impl IntoView {
    let st = state();
    let location = use_location();
    let slug = Memo::new(move |_| {
        let path = location.pathname.get();
        let mut parts = path.split('/');
        match (parts.next(), parts.next(), parts.next()) {
            (Some(""), Some("s"), Some(slug)) if !slug.is_empty() => slug.to_string(),
            _ => String::new(),
        }
    });
    move || {
        (st.session.with(|s| s.is_some()) && !slug.get().is_empty())
            .then(|| view! { <crate::epic::Epic slug=Signal::derive(move || slug.get())/> })
    }
}

/// Loads the session once; children render when it is available.
#[component]
fn Session(children: ChildrenFn) -> impl IntoView {
    let st = state();
    if st.session.get_untracked().is_none() {
        spawn_local(async move {
            if let Ok(info) = api::get::<SessionInfo>("auth/session").await {
                api::set_csrf(&info.csrf_token);
                st.session.set(Some(info));
            }
        });
    }
    // A memo: refreshing the session must not remount the page and reset its state.
    let ready = Memo::new(move |_| st.session.with(|s| s.is_some()));
    move || {
        if ready.get() {
            children().into_any()
        } else {
            view! { <Loading/> }.into_any()
        }
    }
}

pub fn space_slug() -> Memo<String> {
    let params = use_params_map();
    Memo::new(move |_| params.with(|p| p.get("space").unwrap_or_default()))
}

pub fn current_space() -> Memo<Option<SpaceDto>> {
    let st = state();
    let slug = space_slug();
    Memo::new(move |_| {
        let slug = slug.get();
        st.session.with(|s| {
            s.as_ref()
                .and_then(|s| s.spaces.iter().find(|x| x.slug == slug).cloned())
        })
    })
}

pub async fn refresh_session() {
    if let Ok(info) = api::get::<SessionInfo>("auth/session").await {
        api::set_csrf(&info.csrf_token);
        state().session.set(Some(info));
    }
}

#[component]
fn Home() -> impl IntoView {
    let st = state();
    let navigate = use_navigate();
    Effect::new(move |_| {
        if let Some(s) = st.session.get() {
            let last = crate::state::local_get("epiccms-space");
            let target = s
                .spaces
                .iter()
                .find(|x| Some(&x.slug) == last.as_ref())
                .or(s.spaces.first())
                .map(|x| x.slug.clone());
            if let Some(slug) = target {
                navigate(&format!("/s/{slug}"), Default::default());
            }
        }
    });
    view! {
        <div class="page page-narrow">
            <crate::ui::Empty title="Aucun espace" text="Votre compte n'est membre d'aucun espace. Un administrateur peut vous y inviter."/>
            <crate::projects::NewSpace/>
        </div>
    }
}

#[component]
fn Login() -> impl IntoView {
    let st = state();
    let providers = LocalResource::new(|| api::get::<serde_json::Value>("auth/providers"));
    let email = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let query = use_query_map();
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        busy.set(true);
        error.set(None);
        let next = query
            .with_untracked(|q| q.get("next"))
            .filter(|n| n.starts_with('/') && !n.starts_with("//"))
            .unwrap_or_else(|| "/".into());
        spawn_local(async move {
            match api::post::<_, SessionInfo>(
                "auth/login",
                &LoginRequest {
                    email: email.get_untracked(),
                    password: password.get_untracked(),
                },
            )
            .await
            {
                Ok(info) => {
                    api::set_csrf(&info.csrf_token);
                    st.session.set(Some(info));
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().set_href(&next);
                    }
                }
                Err(e) => {
                    error.set(Some(if e.status == 401 {
                        "E-mail ou mot de passe incorrect.".into()
                    } else {
                        e.message()
                    }));
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <div class="auth">
            <div class="auth-art">
                <div class="brand" style="font-size:20px"><BrandMark/>"EpicCMS"</div>
                <div style="position:relative;z-index:1;max-width:420px">
                    <h1 style="font-size:34px;color:#fff">"Le contenu, partout. L'édition, en contexte."</h1>
                    <p style="opacity:.75;margin-top:12px">"CMS headless visuel, auto-hébergé, avec éditeur intégré à votre site et serveur MCP natif."</p>
                </div>
                <p class="small" style="opacity:.5;position:relative;z-index:1">"Aucune télémétrie · Vos données restent chez vous"</p>
            </div>
            <div class="auth-form">
                <form on:submit=submit>
                    <h2 style="margin-bottom:6px">"Connexion"</h2>
                    {move ||providers.get().and_then(Result::ok).filter(|p|p["oidc"]==true).map(|_|view!{
                        <a class="btn" rel="external" href="/api/v1/auth/oidc/start">"Connexion avec mon organisation"</a>
                    })}
                    <p class="muted" style="margin-bottom:24px">"Accédez à vos espaces de contenu."</p>
                    {move || error.get().map(|e| view! { <div class="banner banner-error" role="alert" style="margin-bottom:16px">{e}</div> })}
                    <div class="field"><label class="label" for="email">"E-mail"</label>
                        <input id="email" class="input" type="email" autocomplete="username" required prop:value=move || email.get() on:input=move |ev| email.set(event_target_value(&ev))/></div>
                    <div class="field"><label class="label" for="password">"Mot de passe"</label>
                        <input id="password" class="input" type="password" autocomplete="current-password" required prop:value=move || password.get() on:input=move |ev| password.set(event_target_value(&ev))/></div>
                    <button class="btn btn-primary" style="width:100%;margin-top:20px;height:40px" type="submit" disabled=move || busy.get()>
                        {move || if busy.get() { "Connexion…" } else { "Se connecter" }}
                    </button>
                </form>
            </div>
        </div>
    }
}

#[component]
fn NavLink(
    #[prop(into)] href: Signal<String>,
    #[prop(into)] icon: String,
    #[prop(into)] label: String,
    #[prop(optional)] exact: bool,
) -> impl IntoView {
    let location = use_location();
    let active = move || {
        let p = location.pathname.get();
        let h = href.get();
        if exact {
            p == h || p == format!("{h}/")
        } else {
            p.starts_with(&h)
        }
    };
    view! {
        <a class="nav-link" href=move || href.get() aria-current=move || active().then_some("page")>
            <Icon name=icon/><span>{label}</span>
        </a>
    }
}

#[component]
fn Shell() -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let space = current_space();
    // Keyed on the space id: switching spaces remounts the page, saving its settings does not.
    let found = Memo::new(move |_| space.with(|s| s.as_ref().map(|s| s.id)));
    let navigate = use_navigate();
    Effect::new(move |_| crate::state::local_set("epiccms-space", &slug.get()));
    let base = move || format!("/s/{}", slug.get());
    let logout = move |_| {
        spawn_local(async move {
            let _ = api::post::<_, serde_json::Value>("auth/logout", &serde_json::json!({})).await;
            if let Some(w) = web_sys::window() {
                let _ = w.location().set_href("/login");
            }
        });
    };
    let user = move || st.session.with(|s| s.as_ref().map(|s| s.user.clone()));
    view! {
        <div class="shell">
            <nav class="rail" aria-label="Navigation principale">
                <div class="brand"><BrandMark/>"EpicCMS"</div>
                <label class="space-switch" title="Changer d'espace">
                    <span class="space-dot"></span>
                    <select aria-label="Espace" on:change=move |ev| navigate(&format!("/s/{}", event_target_value(&ev)), Default::default()) prop:value=move || slug.get()>
                        {move || st.session.with(|s| s.as_ref().map(|s| s.spaces.iter().map(|sp| view! { <option value=sp.slug.clone()>{sp.name.clone()}</option> }).collect::<Vec<_>>()))}
                    </select>
                </label>
                <crate::projects::NewSpace/>
                <crate::search::Search/>
                <NavLink href=Signal::derive(base) icon="home" label="Accueil" exact=true/>
                <NavLink href=Signal::derive(move || format!("{}/contents", base())) icon="content" label="Contenus"/>
                <NavLink href=Signal::derive(move || format!("{}/campaigns", base())) icon="calendar" label="Campagnes"/>
                <NavLink href=Signal::derive(move || format!("{}/submissions", base())) icon="inbox" label="Réponses"/>
                <NavLink href=Signal::derive(move || format!("{}/experiments", base())) icon="split" label="Tests A/B"/>
                <NavLink href=Signal::derive(move || format!("{}/components", base())) icon="schema" label="Composants"/>
                <NavLink href=Signal::derive(move || format!("{}/media", base())) icon="media" label="Médias"/>
                <div class="rail-label">"Pilotage"</div>
                <NavLink href=Signal::derive(move || format!("{}/agents", base())) icon="agents" label="Agents"/>
                <NavLink href=Signal::derive(move || format!("{}/audit", base())) icon="audit" label="Journal"/>
                <NavLink href=Signal::derive(move || format!("{}/api", base())) icon="api" label="API"/>
                <NavLink href=Signal::derive(move || format!("{}/settings", base())) icon="settings" label="Paramètres"/>
                <div class="rail-footer">
                    <span class="avatar">{move || user().map(|u| u.display_name.chars().take(2).collect::<String>().to_uppercase())}</span>
                    <span class="grow small truncate"><strong>{move || user().map(|u| u.display_name)}</strong><br/>
                        <span style="opacity:.6">{move || space.get().and_then(|s| s.role).unwrap_or_default()}</span></span>
                    <button class="btn btn-ghost btn-icon btn-sm" style="color:inherit" title="Thème clair/sombre" aria-label="Changer de thème" on:click=move |_| st.toggle_theme()>
                        <Icon name=Signal::derive(move || if st.theme.get() == "dark" { "sun".to_string() } else { "moon".to_string() }).get_untracked()/>
                    </button>
                    <button class="btn btn-ghost btn-icon btn-sm" style="color:inherit" title="Déconnexion" aria-label="Déconnexion" on:click=logout><Icon name="logout"/></button>
                </div>
            </nav>
            <main class="main">
                {move || if found.get().is_some() { view! { <Outlet/> }.into_any() } else { view! { <div class="page"><crate::ui::Empty title="Espace introuvable" text="Cet espace n'existe pas ou vous n'y avez pas accès."/></div> }.into_any() }}
            </main>
        </div>
    }
}

/// Page header used by all shell pages.
#[component]
pub fn TopBar(
    #[prop(into)] title: String,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let space = current_space();
    view! {
        <header class="topbar">
            <div class="crumbs"><span>{move || space.get().map(|s| s.name)}</span><span class="sep">"/"</span><strong>{title}</strong></div>
            <span class="spacer"></span>
            {children.map(|c| c())}
        </header>
    }
}
