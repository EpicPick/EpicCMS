use super::*;
use epiccms_domain::compatibility::{supports, valid};
use epiccms_shared_contracts::preview::{BridgeCapabilities, Envelope, MessageType};

#[component]
pub(super) fn SiteCompatibility() -> impl IntoView {
    let space = current_space();
    let writable = can(&space.get_untracked(), "settings:write");
    let probe = RwSignal::new(None::<(String, String)>);
    let frame = NodeRef::<leptos::html::Iframe>::new();
    let notice = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let components = LocalResource::new(move || {
        let slug = space.get().map(|s| s.slug).unwrap_or_default();
        async move { api::get::<Vec<ComponentDto>>(&format!("spaces/{slug}/components")).await }
    });
    Effect::new(move |_| {
        let Some(s) = space.get() else { return };
        probe.set(None);
        notice.set(String::new());
        source.set(
            s.site_blocks
                .map(|b| serde_json::to_string(&b).unwrap_or_default())
                .unwrap_or_default(),
        );
    });
    let parsed = Memo::new(move |_| {
        let raw = source.get();
        if raw.trim().is_empty() {
            return Ok(None);
        }
        match serde_json::from_str::<SiteBlocks>(&raw) {
            Ok(b) if valid(&b) => Ok(Some(b)),
            _ => {
                Err("Déclaration invalide. Exemple : {\"hero\":[1,2],\"faq\":[1],\"faq_item\":[1]}")
            }
        }
    });
    let detect = move |_| {
        let Some(base) = space.get_untracked().and_then(|s| s.preview_url) else {
            return;
        };
        let base = base.split('#').next().unwrap_or_default();
        let sep = if base.contains('?') { '&' } else { '?' };
        let id = uuid::Uuid::new_v4().to_string();
        probe.set(Some((
            id.clone(),
            format!("{base}{sep}epic_preview={id}&path=/"),
        )));
        notice.set("Connexion au site…".into());
        gloo_timers::callback::Timeout::new(8000, move || {
            if probe
                .try_get_untracked()
                .flatten()
                .is_some_and(|(current, _)| current == id)
            {
                probe.set(None);
                notice.set(
                    "Le site ne répond pas. Vérifiez le SDK et les origines autorisées.".into(),
                );
            }
        })
        .forget();
    };
    // This probe never requests a preview token or sends editor_init.
    let handle = window_event_listener(leptos::ev::message, move |ev: web_sys::MessageEvent| {
        let Some((id, url)) = probe.get_untracked() else {
            return;
        };
        let Some(s) = space.get_untracked() else {
            return;
        };
        let origin = url
            .split('?')
            .next()
            .unwrap_or_default()
            .split('/')
            .take(3)
            .collect::<Vec<_>>()
            .join("/");
        if ev.origin() != origin || !s.preview_origins.contains(&origin) {
            return;
        }
        let (Some(src), Some(win)) = (
            ev.source(),
            frame.get_untracked().and_then(|f| f.content_window()),
        ) else {
            return;
        };
        if wasm_bindgen::JsValue::from(src) != wasm_bindgen::JsValue::from(win) {
            return;
        }
        let Some(data) = js_sys::JSON::stringify(&ev.data())
            .ok()
            .and_then(|s| s.as_string())
        else {
            return;
        };
        let Ok(msg) = serde_json::from_str::<Envelope>(&data) else {
            return;
        };
        if !msg.is_valid_for(&id) || msg.kind != MessageType::BridgeReady {
            return;
        }
        probe.set(None);
        let caps = serde_json::from_value::<BridgeCapabilities>(msg.payload).unwrap_or_default();
        if caps.space.is_some_and(|slug| slug != s.slug) {
            notice.set("Le site déclare un autre espace.".into());
        } else if let Some(b) = caps.site_blocks.filter(valid) {
            source.set(serde_json::to_string(&b).unwrap_or_default());
            notice.set(format!(
                "{} blocs détectés. Vérifiez la liste avant de l’appliquer.",
                b.len()
            ));
        } else {
            notice.set(
                "Le site répond sans déclaration valide. Ajoutez siteBlocks dans le SDK.".into(),
            );
        }
    });
    on_cleanup(move || handle.remove());
    let save = move |_| {
        if let Ok(value) = parsed.get_untracked() {
            spawn_local(save_space(UpdateSpaceRequest {
                site_blocks: Some(value),
                ..Default::default()
            }));
        }
    };
    view! {
        <section class="card" style="margin-top:20px" data-testid="site-compatibility">
            <div class="card-head"><h3>"Compatibilité du site"</h3>
                <span class="tag">{move ||space.get().and_then(|s|s.site_blocks).map_or_else(||"Inconnue".to_string(),|b|format!("{} blocs enregistrés",b.len()))}</span>
            </div>
            <div class="card-body">
                <p class="help">"Détectez les blocs à partir de l’URL d’aperçu enregistrée ou saisissez leurs versions. Une déclaration appliquée filtre les blocs pour Epic et l’éditeur et bloque la publication des versions non prises en charge."</p>
                <button class="btn" disabled=move ||probe.get().is_some() || space.get().is_none_or(|s|s.preview_url.is_none()) on:click=detect>"Détecter les blocs du site"</button>
                <span role="status" class="help">{move ||notice.get()}</span>
                {move ||probe.get().map(|(_,url)|view!{<iframe hidden title="Détection des blocs" node_ref=frame src=url referrerpolicy="no-referrer" sandbox="allow-scripts allow-same-origin"></iframe>})}
                <label class="field"><span class="label">"Blocs et versions (JSON)"</span>
                    <textarea class="textarea mono" rows="3" prop:value=move ||source.get() on:input=move |ev|source.set(event_target_value(&ev)) disabled=!writable></textarea>
                    <span class="help">"Un champ vide désactive le contrôle. {} indique qu’aucun bloc n’est disponible. Les types de contenu ne sont pas contrôlés."</span>
                </label>
                {move ||match parsed.get(){
                    Err(msg)=>view!{<div class="banner banner-error">{msg}</div>}.into_any(),
                    Ok(None)=>view!{<p class="help">"Compatibilité inconnue : vérifiez le rendu dans l’aperçu du site."</p>}.into_any(),
                    Ok(Some(b))=>match components.get(){
                        None=>view!{<Loading/>}.into_any(),
                        Some(Err(e))=>view!{<p>{e.message()}</p>}.into_any(),
                        Some(Ok(list))=>{
                            let mut rows=list.into_iter().filter(|c|c.kind=="nested").collect::<Vec<_>>();
                            rows.sort_by_key(|c|supports(&b,&c.key,c.latest_version));
                            let ok=rows.iter().filter(|c|supports(&b,&c.key,c.latest_version)).count();
                            view!{
                                <strong>{format!("{ok} / {} blocs compatibles à leur dernière version",rows.len())}</strong>
                                <ul class="site-report">{rows.into_iter().map(|c|{
                                    let status=if supports(&b,&c.key,c.latest_version){"Compatible"}else if b.contains_key(&c.key){"Version incompatible"}else{"Absent du site"};
                                    view!{<li class:site-blocked=status!="Compatible"><span>{format!("{} · {} v{}",c.name,c.key,c.latest_version)}</span><strong>{status}</strong></li>}
                                }).collect::<Vec<_>>()}</ul>
                            }.into_any()
                        }
                    }
                }}
                <button class="btn btn-primary" disabled=move ||!writable || parsed.get().is_err() || probe.get().is_some() on:click=save>"Appliquer la déclaration"</button>
                {move ||parsed.get().ok().flatten().map(|blocks|view!{<AffectedDrafts blocks=blocks/>})}
            </div>
        </section>
    }
}

#[component]
fn AffectedDrafts(blocks: SiteBlocks) -> impl IntoView {
    let space = current_space();
    let run = RwSignal::new(false);
    let report = LocalResource::new(move || {
        let target = space.get();
        let active = run.get();
        let blocks = blocks.clone();
        async move {
            let Some(s) = target.filter(|_| active) else {
                return Ok::<_, String>(vec![]);
            };
            let mut rows = vec![];
            for locale in s.locales {
                let mut cursor = String::new();
                loop {
                    let path = format!(
                        "spaces/{}/contents?locale={locale}&limit=200{cursor}",
                        s.slug
                    );
                    let result = api::get::<Page<ContentSummaryDto>>(&path)
                        .await
                        .map_err(|e| e.message())?;
                    for row in result.data {
                        let mut missing = vec![];
                        for (key, versions) in row.block_versions {
                            for v in versions {
                                if !supports(&blocks, &key, v) {
                                    missing.push(format!("{key} v{v}"));
                                }
                            }
                        }
                        if !missing.is_empty() {
                            rows.push((
                                format!("/s/{}/edit/{}?locale={locale}", s.slug, row.id),
                                format!("{} · {locale}", row.path),
                                missing.join(", "),
                            ));
                        }
                    }
                    let Some(next) = result.next_cursor else {
                        break;
                    };
                    cursor = format!("&cursor={next}");
                }
            }
            Ok(rows)
        }
    });
    move || {
        if !run.get() {
            view!{<button class="btn" on:click=move |_|run.set(true)>"Voir les brouillons concernés"</button>}.into_any()
        } else {
            match report.get() {
                None => view! {<Loading/>}.into_any(),
                Some(Err(e)) => view! {<p class="banner banner-error">{e}</p>}.into_any(),
                Some(Ok(rows)) => view! {
                    <p>{format!("Brouillons concernés : {}",rows.len())}</p>
                    <ul class="site-report">{rows.into_iter().map(|(href,label,missing)|view!{
                        <li><a href=href>{label}</a><span>{missing}</span></li>
                    }).collect::<Vec<_>>()}</ul>
                }
                .into_any(),
            }
        }
    }
}
