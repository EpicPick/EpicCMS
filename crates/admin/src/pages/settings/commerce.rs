//! Shop connected to the space (ADR-010): Shopware sales channel used by the product
//! picker. The access key is write-only: it is never shown again once saved.
use super::*;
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
    let key = RwSignal::new(String::new());
    let private = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(Some(c))) = current.get() {
            url.set(c.store_url.clone());
            private.set(c.allow_private_network);
        }
    });
    let save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = slug.get_untracked();
        let k = key.get_untracked();
        let req = PutCommerceRequest {
            provider: "shopware".into(),
            store_url: url.get_untracked(),
            access_key: (!k.trim().is_empty()).then(|| k.trim().to_string()),
            allow_private_network: private.get_untracked(),
        };
        spawn_local(async move {
            match api::send::<_, CommerceDto>(Method::PUT, &format!("spaces/{s}/commerce"), &req)
                .await
            {
                Ok(_) => {
                    key.set(String::new());
                    reload.update(|n| *n += 1);
                    st.toast("Boutique connectée");
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    let disconnect = move |_| {
        let s = slug.get_untracked();
        spawn_local(async move {
            match api::delete(&format!("spaces/{s}/commerce")).await {
                Ok(_) => {
                    url.set(String::new());
                    reload.update(|n| *n += 1);
                    st.toast("Boutique déconnectée");
                }
                Err(e) => st.error(e.message()),
            }
        });
    };
    view! {
        <section class="card" data-testid="commerce-settings"><div class="card-head"><h3>"Boutique Shopware"</h3></div>
            <div class="card-body">
                <p class="muted small">"Les rédacteurs choisissent des produits de la boutique dans le bloc « Produits ». EpicCMS n’enregistre que leur référence : nom, prix et stock restent dans Shopware."</p>
                {move || current.get().map(|r| match r {
                    Ok(Some(c)) => view! { <div class="banner banner-ok" style="margin:12px 0">"Connectée à "<code>{c.store_url}</code>{if c.has_access_key { " · clé d’accès enregistrée" } else { "" }}</div> }.into_any(),
                    Ok(None) => view! { <div class="banner" style="margin:12px 0">"Aucune boutique connectée."</div> }.into_any(),
                    Err(e) => view! { <div class="banner banner-error" style="margin:12px 0">{e.message()}</div> }.into_any(),
                })}
                <form class="form-grid" on:submit=save>
                    <div class="field"><label class="label" for="shop-url">"URL de la boutique"</label>
                        <input id="shop-url" class="input mono" type="url" required placeholder="https://boutique.exemple.fr" disabled=move || !writable() prop:value=move || url.get() on:input=move |ev| url.set(event_target_value(&ev))/></div>
                    <div class="field"><label class="label" for="shop-key">"Clé d’accès du canal de vente (Store API)"</label>
                        <input id="shop-key" class="input mono" autocomplete="off" placeholder=move || if matches!(current.get(), Some(Ok(Some(_)))) { "Laisser vide pour conserver la clé" } else { "SWSC…" } disabled=move || !writable() prop:value=move || key.get() on:input=move |ev| key.set(event_target_value(&ev))/></div>
                    <label class="row small"><input type="checkbox" disabled=move || !writable() prop:checked=move || private.get() on:change=move |ev| private.set(event_target_checked(&ev))/>"Autoriser une adresse privée (boutique locale, droit « membres » requis)"</label>
                    <div class="row">
                        <button class="btn btn-primary" type="submit" disabled=move || !writable()>"Enregistrer"</button>
                        {move || matches!(current.get(), Some(Ok(Some(_)))).then(|| view! { <button class="btn btn-ghost" type="button" disabled=move || !writable() on:click=disconnect>"Déconnecter"</button> })}
                    </div>
                </form>
            </div>
        </section>
    }
}
