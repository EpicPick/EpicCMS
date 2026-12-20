//! Shopware or PrestaShop catalogue connected to the space (ADR-010).
//! The access key is write-only: it is never shown again once saved.
use super::*;
use crate::ui::{Confirm, Icon};
use gloo_net::http::Method;

#[component]
pub fn Panel() -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let writable = move || can(&current_space().get(), "settings:write");
    let reload = RwSignal::new(0);
    let current = LocalResource::new(move || {
        reload.track();
        let s = slug.get();
        async move { api::get::<Option<CommerceDto>>(&format!("spaces/{s}/commerce")).await }
    });
    let url = RwSignal::new(String::new());
    let provider = RwSignal::new("shopware".to_string());
    let confirm = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let disabled = move || !writable() || busy.get() || !matches!(current.get(), Some(Ok(_)));
    let keep_key = move || matches!(current.get(),Some(Ok(Some(c))) if c.has_access_key && c.provider == provider.get() && c.store_url == url.get().trim_end_matches('/'));
    let key = RwSignal::new(String::new());
    let private = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(Some(c))) = current.get() {
            url.set(c.store_url.clone());
            provider.set(c.provider.clone());
            private.set(c.allow_private_network);
        }
    });
    let save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = slug.get_untracked();
        let k = key.get_untracked();
        let req = PutCommerceRequest {
            provider: provider.get_untracked(),
            store_url: url.get_untracked(),
            access_key: (!k.trim().is_empty()).then(|| k.trim().to_string()),
            allow_private_network: private.get_untracked(),
        };
        busy.set(true);
        spawn_local(async move {
            match api::send::<_, CommerceDto>(Method::PUT, &format!("spaces/{s}/commerce"), &req)
                .await
            {
                Ok(_) => {
                    key.set(String::new());
                    reload.update(|n| *n += 1);
                    st.toast("Connexion enregistrée");
                }
                Err(e) => st.error(e.message()),
            }
            busy.set(false);
        });
    };
    let disconnect = move |_: ()| {
        confirm.set(false);
        busy.set(true);
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::delete(&format!("spaces/{s}/commerce")).await {
                Ok(_) => {
                    url.set(String::new());
                    private.set(false);
                    key.set(String::new());
                    reload.update(|n| *n += 1);
                    st.toast("Boutique déconnectée");
                }
                Err(e) => st.error(e.message()),
            }
            busy.set(false);
        });
    };
    view! {
        <section class="card shop-settings" data-testid="commerce-settings">
            <header class="card-head">
                <span class="shop-symbol"><Icon name="shop" class="nav-icon"/></span>
                <div class="grow"><h3>"Catalogue de la boutique"</h3>
                    <p class="muted small">"Choisissez vos produits dans l’éditeur. Les prix et les stocks restent gérés en boutique."</p>
                </div>
                {move || current.get().map(|r| match r {
                    Ok(Some(_)) => view! { <span class="badge badge-published">"Configurée"</span> }.into_any(),
                    Ok(None) => view! { <span class="badge">"Non configurée"</span> }.into_any(),
                    Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
                })}
            </header>
            <form on:submit=save>
                <div class="shop-fields">
                    <div class="field"><label class="label" for="shop-provider">"Plateforme"</label>
                        <select id="shop-provider" class="input" disabled=disabled prop:value=move || provider.get() on:change=move |ev| {provider.set(event_target_value(&ev));key.set(String::new());}>
                            <option value="shopware">"Shopware"</option><option value="prestashop">"PrestaShop"</option>
                        </select></div>
                    <div class="field"><label class="label" for="shop-url">"URL de la boutique"</label>
                        <input id="shop-url" class="input" type="url" required placeholder="https://boutique.exemple.fr" disabled=disabled prop:value=move || url.get() on:input=move |ev| url.set(event_target_value(&ev))/></div>
                    <div class="field"><label class="label" for="shop-key">{move || if provider.get()=="shopware" {"Clé du canal de vente · Store API"} else {"Clé du module EpicCMS"}}</label>
                        <input id="shop-key" class="input" type="password" autocomplete="new-password" required=move || !keep_key() placeholder=move || if keep_key() { "Clé enregistrée · saisir pour remplacer" } else { "Saisir la clé d’accès" } disabled=disabled prop:value=move || key.get() on:input=move |ev| key.set(event_target_value(&ev))/></div>
                </div>
                <label class="shop-private"><input type="checkbox" disabled=move || disabled() || !can(&current_space().get(),"members:write") prop:checked=move || private.get() on:change=move |ev| private.set(event_target_checked(&ev))/>
                    <span><strong>"Autoriser une adresse privée"</strong><span class="muted small">"Pour une boutique locale ou sur un réseau interne. Nécessite le droit de gérer les membres."</span></span>
                </label>
                <footer class="shop-actions">
                    {move || matches!(current.get(), Some(Ok(Some(_)))).then(|| view! { <button class="btn btn-danger" type="button" disabled=disabled on:click=move |_|confirm.set(true)>"Déconnecter"</button> })}
                    <button class="btn btn-primary" type="submit" disabled=disabled>"Enregistrer"</button>
                </footer>
            </form>
            {move || confirm.get().then(||view!{<Confirm title="Déconnecter la boutique ?" message="Les références déjà insérées seront conservées. La recherche de produits et de catégories sera désactivée." confirm_label="Déconnecter" on_confirm=Callback::new(disconnect) on_cancel=Callback::new(move |_|confirm.set(false))/>})}
        </section>
    }
}
