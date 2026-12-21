use crate::{
    api,
    app::space_slug,
    ui::{Icon, Modal},
};
use epiccms_shared_contracts::SearchHit;
use leptos::prelude::*;

#[component]
pub fn Search(#[prop(optional)] editor: bool) -> impl IntoView {
    let open = RwSignal::new(false);
    let shortcut = window_event_listener(leptos::ev::keydown, move |ev| {
        if (ev.ctrl_key() || ev.meta_key()) && ev.key().eq_ignore_ascii_case("k") {
            ev.prevent_default();
            if document()
                .query_selector("[role=dialog]")
                .ok()
                .flatten()
                .is_none()
            {
                open.set(true);
            }
        }
    });
    on_cleanup(move || shortcut.remove());
    view! {
        {(!editor).then(||view!{<button class="nav-link" aria-label="Recherche globale" title="Ctrl ou ⌘ + K" on:click=move |_|open.set(true)><Icon name="search"/><span>"Rechercher"</span><kbd>"Ctrl K"</kbd></button>})}
        <Show when=move ||open.get()>
            <Modal title="Recherche globale" on_close=Callback::new(move |_|open.set(false))><Results editor/></Modal>
        </Show>
    }
}

#[component]
fn Results(editor: bool) -> impl IntoView {
    let slug = space_slug();
    let query = RwSignal::new(String::new());
    let hits = RwSignal::new(None::<Result<Vec<SearchHit>, String>>);
    let input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(el) = input.get() {
            let _ = el.focus();
        }
    });
    Effect::new(move |_| {
        let s = slug.get();
        let raw = query.get();
        hits.set(None);
        if raw.trim().chars().count() < 2 {
            return;
        }
        let timer = gloo_timers::callback::Timeout::new(220, move || {
            leptos::task::spawn_local(async move {
                let result = api::get::<Vec<SearchHit>>(&format!(
                    "spaces/{s}/search?q={}",
                    api::enc(raw.trim())
                ))
                .await;
                if query.try_get_untracked() == Some(raw) && slug.try_get_untracked() == Some(s) {
                    hits.try_set(Some(result.map_err(|e| e.message())));
                }
            })
        });
        let timer = StoredValue::new_local(Some(timer));
        on_cleanup(move || timer.set_value(None));
    });
    view! {
        <div class="dialog-body col">
            <input node_ref=input class="input" type="search" aria-label="Rechercher dans cet espace" maxlength="100" placeholder="Page, texte, bloc, média ou composant…" on:input=move |ev|query.set(event_target_value(&ev))/>
            <div class="pal-list" style="max-height:55vh;overflow:auto" aria-live="polite">
                {move ||match hits.get(){
                    None=>view!{<p class="help">{if query.get().trim().chars().count()<2{"Saisissez au moins deux caractères."}else{"Recherche…"}}</p>}.into_any(),
                    Some(Err(e))=>view!{<p class="banner banner-error">{e}</p>}.into_any(),
                    Some(Ok(list)) if list.is_empty()=>view!{<p>"Aucun résultat dans cet espace."</p>}.into_any(),
                    Some(Ok(list))=>list.into_iter().map(|h|{
                        let base=format!("/s/{}",slug.get());
                        let id=h.id;
                        let locale=h.locale.unwrap_or_default();
                        let (label,url)=match h.kind.as_str(){
                            "asset"=>("Média",Some(format!("{base}/media?asset={id}"))),
                            "component"=>("Composant",Some(format!("{base}/components?component={}",api::enc(&h.detail)))),
                            "saved"=>("Mes blocs",None),
                            _=>{
                                let mut url=format!("{base}/edit/{id}?locale={}",api::enc(&locale));
                                if let Some(c)=h.campaign_id{url.push_str(&format!("&campaignId={c}"));}
                                if let Some(b)=h.block_id{url.push_str(&format!("&block={b}"));}
                                ("Contenu",Some(url))
                            }
                        };
                        let detail=if url.is_none(){"Disponible dans la bibliothèque de l’éditeur".into()}else{h.detail};
                        view!{<a class="pal-item" rel="external noopener" target=editor.then_some("_blank") href=url>
                            <span class="tag">{label}</span><span class="col grow"><strong>{h.title}</strong><span class="small muted">{detail}" "{locale}</span></span>
                        </a>}
                    }).collect_view().into_any()
                }}
            </div>
        </div>
    }
}
