//! Media library: multiple upload (drag & drop), search, details, alt text per locale,
//! references and deletion control.
use crate::api;
use crate::app::{TopBar, current_space, space_slug};
use crate::state::{can, state};
use crate::ui::{Empty, Icon, Loading, bytes, relative};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::BTreeMap;
use uuid::Uuid;

/// prepare -> PUT bytes -> complete (server verifies the real type, size, hash).
pub async fn upload_file(slug: &str, file: &web_sys::File) -> Result<AssetDto, String> {
    let req = PrepareUploadRequest {
        filename: file.name(),
        mime: Some(file.type_()).filter(|m| !m.is_empty()),
        size: Some(file.size() as i64),
        folder_id: None,
    };
    let ticket: UploadTicket = api::post(&format!("spaces/{slug}/assets/uploads"), &req)
        .await
        .map_err(|e| format!("{} : {}", file.name(), e.message()))?;
    api::upload(&ticket.upload_url, &ticket.upload_token, file)
        .await
        .map_err(|e| format!("{} : {}", file.name(), e.message()))?;
    api::post::<_, AssetDto>(
        &format!("spaces/{slug}/assets/{}/complete", ticket.asset.id),
        &serde_json::json!({}),
    )
    .await
    .map_err(|e| format!("{} : {}", file.name(), e.message()))
}

#[component]
pub fn Media() -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let space = current_space();
    let q = RwSignal::new(String::new());
    let reload = RwSignal::new(0);
    let selected = RwSignal::new(
        leptos_router::hooks::use_query_map()
            .with_untracked(|q| q.get("asset"))
            .and_then(|id| id.parse::<Uuid>().ok()),
    );
    let over = RwSignal::new(false);
    let uploading = RwSignal::new(0usize);
    let assets = LocalResource::new(move || {
        reload.track();
        let url = format!(
            "spaces/{}/assets?limit=100&q={}",
            slug.get(),
            api::enc(&q.get())
        );
        async move { api::get::<Page<AssetDto>>(&url).await }
    });
    let upload_many = move |files: web_sys::FileList| {
        let s = slug.get_untracked();
        for i in 0..files.length() {
            let Some(file) = files.get(i) else { continue };
            uploading.update(|n| *n += 1);
            let s = s.clone();
            spawn_local(async move {
                match upload_file(&s, &file).await {
                    Ok(a) => {
                        st.toast(format!("{} téléversé", a.filename));
                        selected.set(Some(a.id));
                    }
                    Err(e) => st.error(e),
                }
                uploading.update(|n| *n -= 1);
                reload.update(|n| *n += 1);
            });
        }
    };
    let writable = move || can(&space.get(), "assets:write");
    view! {
        <TopBar title="Médias">
            <label class="btn btn-primary" class:disabled=move || !writable()>{move || if uploading.get() > 0 { format!("Téléversement ({})…", uploading.get()) } else { "⇪ Téléverser".into() }}
                <input type="file" multiple class="sr-only" data-testid="media-upload" accept="image/jpeg,image/png,image/webp,image/gif,image/avif,application/pdf" disabled=move || !writable()
                    on:change=move |ev| { if let Some(f) = event_target::<web_sys::HtmlInputElement>(&ev).files() { upload_many(f); } }/></label>
        </TopBar>
        <div class="page"><div class="media-layout">
            <aside class="card"><div class="card-body" style="padding:10px">
                <div class="tree-row active"><Icon name="folder" class="nav-icon"/>"Tous les médias"</div>
                <div class="dropzone small" class:over=move || over.get() style="margin-top:12px"
                    on:dragover=move |ev: leptos::ev::DragEvent| { ev.prevent_default(); over.set(true); }
                    on:dragleave=move |_| over.set(false)
                    on:drop=move |ev: leptos::ev::DragEvent| { ev.prevent_default(); over.set(false); if let Some(f) = ev.data_transfer().and_then(|d| d.files()) { upload_many(f); } }>
                    "Déposez des fichiers ici"<br/><span class="xs">"JPEG, PNG, WebP, GIF, AVIF, PDF · type vérifié côté serveur"</span>
                </div>
            </div></aside>
            <section class="card">
                <div class="toolbar"><div class="search grow"><Icon name="search" class="nav-icon"/>
                    <input class="input" placeholder="Nom, texte alternatif…" aria-label="Rechercher un média" prop:value=move || q.get() on:input=move |ev| q.set(event_target_value(&ev))/></div></div>
                <Transition fallback=|| view! { <Loading/> }>
                {move || assets.get().map(|r| match r {
                    Err(e) => view! { <div class="banner banner-error" style="margin:16px">{e.message()}</div> }.into_any(),
                    Ok(p) if p.data.is_empty() => view! { <Empty title="Aucun média" text="Téléversez des images ou des PDF pour les utiliser dans vos contenus."/> }.into_any(),
                    Ok(p) => view! {
                        <div class="media-grid" data-testid="media-grid">
                            {p.data.into_iter().map(|a| { let id = a.id; view! {
                                <button class="media-card" class:selected=move || selected.get() == Some(id) on:click=move |_| selected.set(Some(id)) data-testid="media-card">
                                    <div class="media-thumb">{if a.mime.as_deref().is_some_and(|m| m.starts_with("image/")) { view! { <img src=a.url.clone() alt=a.alt.values().next().cloned().unwrap_or_default() loading="lazy"/> }.into_any() } else { view! { <span class="tag">"PDF"</span> }.into_any() }}</div>
                                    <div class="media-meta"><div class="small truncate"><strong>{a.filename.clone()}</strong></div>
                                        <div class="xs muted">{match (a.width, a.height) { (Some(w), Some(h)) => format!("{w}×{h} · {}", bytes(a.size)), _ => bytes(a.size) }}</div></div>
                                </button>
                            }}).collect::<Vec<_>>()}
                        </div>
                    }.into_any(),
                })}
                </Transition>
            </section>
            <aside class="card">
                {move || match selected.get() {
                    None => view! { <div class="card-body muted small">"Sélectionnez un média pour voir ses détails."</div> }.into_any(),
                    Some(id) => view! { <AssetDetail id on_changed=Callback::new(move |_| reload.update(|n| *n += 1)) on_deleted=Callback::new(move |_| { selected.set(None); reload.update(|n| *n += 1); })/> }.into_any(),
                }}
            </aside>
        </div></div>
    }
}

#[component]
fn AssetDetail(id: Uuid, on_changed: Callback<()>, on_deleted: Callback<()>) -> impl IntoView {
    let st = state();
    let slug = space_slug();
    let space = current_space();
    let data = LocalResource::new(move || {
        let s = slug.get();
        async move {
            let a = api::get::<AssetDto>(&format!("spaces/{s}/assets/{id}")).await?;
            let usage = api::get::<Vec<AssetUsage>>(&format!("spaces/{s}/assets/{id}/usage"))
                .await
                .unwrap_or_default();
            Ok::<_, api::ApiError>((a, usage))
        }
    });
    view! {
        <Suspense fallback=|| view! { <Loading/> }>
        {move || data.get().map(|r| match r {
            Err(e) => view! { <div class="card-body banner banner-error">{e.message()}</div> }.into_any(),
            Ok((a, usage)) => {
                let alts: BTreeMap<String, RwSignal<String>> = space.get().map(|s| s.locales).unwrap_or_default().into_iter().map(|l| { let v = a.alt.get(&l).cloned().unwrap_or_default(); (l, RwSignal::new(v)) }).collect();
                let attribution = RwSignal::new(a.attribution.clone().unwrap_or_default());
                let focus = RwSignal::new(a.focus);
                let alts2 = alts.clone();
                let save = move |_| {
                    let req = UpdateAssetRequest { alt: Some(alts2.iter().map(|(k, v)| (k.clone(), v.get_untracked())).collect()), focus: Some(focus.get_untracked()), attribution: Some(Some(attribution.get_untracked()).filter(|s| !s.is_empty())), ..Default::default() };
                    let s = slug.get_untracked();
                    spawn_local(async move {
                        match api::patch::<_, AssetDto>(&format!("spaces/{s}/assets/{id}"), &req).await {
                            Ok(_) => { st.toast("Média enregistré"); on_changed.run(()); }
                            Err(e) => st.error(e.message()),
                        }
                    });
                };
                let delete = move |_| {
                    let s = slug.get_untracked();
                    spawn_local(async move {
                        match api::delete(&format!("spaces/{s}/assets/{id}")).await {
                            Ok(()) => { st.toast("Média archivé"); on_deleted.run(()); }
                            Err(e) => st.error(e.message()),
                        }
                    });
                };
                let referenced = !usage.is_empty();
                let is_image = a.mime.as_deref().is_some_and(|m| m.starts_with("image/"));
                view! {
                    {is_image.then(|| view! {
                        <crate::framing::FocusPicker url=a.url.clone() focus=focus.into() on_change=Callback::new(move |f| focus.set(Some(f))) readonly=!can(&space.get_untracked(), "assets:write")/>
                        <div class="row card-body" style="padding-bottom:0"><p class="help grow">"Cliquez sur ce qui doit rester visible quand l’image est recadrée."</p>
                            {move || focus.get().is_some().then(|| view! { <button class="btn btn-sm btn-ghost" on:click=move |_| focus.set(None)>"Centrer"</button> })}</div>
                    })}
                    <div class="card-body" data-testid="asset-detail">
                        <h3 class="truncate">{a.filename.clone()}</h3>
                        <dl class="kv" style="margin:12px 0">
                            <dt>"Type"</dt><dd>{format!("{} (vérifié)", a.mime.clone().unwrap_or_default())}</dd>
                            <dt>"Dimensions"</dt><dd>{match (a.width, a.height) { (Some(w), Some(h)) => format!("{w} × {h}"), _ => "—".into() }}</dd>
                            <dt>"Taille"</dt><dd>{bytes(a.size)}</dd>
                            <dt>"SHA-256"</dt><dd class="mono xs">{a.sha256.clone().map(|h| format!("{}…{}", &h[..8], &h[h.len() - 6..])).unwrap_or_default()}</dd>
                            <dt>"Ajouté"</dt><dd>{relative(&a.created_at)}</dd>
                            <dt>"Références"</dt><dd>{format!("{} contenu(s)", usage.len())}</dd>
                        </dl>
                        {matches!(a.mime.as_deref(),Some("image/jpeg"|"image/png")).then(||view! {
                            <ImageFormats asset=a.clone()/>
                        })}
                        {alts.into_iter().map(|(l, sig)| view! {
                            <div class="field"><label class="label">{format!("Texte alternatif · {l}")}</label>
                                <input class="input" prop:value=move || sig.get() on:input=move |ev| sig.set(event_target_value(&ev)) data-testid="alt-input"/></div>
                        }).collect::<Vec<_>>()}
                        <div class="field"><label class="label">"Attribution"</label><input class="input" prop:value=move || attribution.get() on:input=move |ev| attribution.set(event_target_value(&ev))/></div>
                        <div class="row" style="margin-top:16px">
                            <button class="btn btn-primary" on:click=save disabled=move || !can(&space.get(), "assets:write")>"Enregistrer"</button>
                            <span class="spacer"></span>
                            <button class="btn btn-danger" on:click=delete disabled=referenced title=if referenced { "Référencé par des contenus" } else { "" }>"Supprimer"</button>
                        </div>
                        {referenced.then(|| view! { <p class="xs muted" style="margin-top:8px">"Suppression impossible : média référencé par des contenus (brouillon ou publié)."</p> })}
                    </div>
                }.into_any()
            }
        })}
        </Suspense>
    }
}

#[component]
fn ImageFormats(asset: AssetDto) -> impl IntoView {
    let slug = space_slug().get_untracked();
    let path = format!("spaces/{slug}/assets/{}", asset.id);
    let pending = asset.variants_pending;
    let original = asset.size.unwrap_or_default();
    let variants = RwSignal::new((!pending).then_some(asset.variants));
    if pending {
        // Updating the format list must not reset unsaved alt text or attribution.
        spawn_local(async move {
            for _ in 0..30 {
                gloo_timers::future::TimeoutFuture::new(2000).await;
                if variants.is_disposed() {
                    return;
                }
                match api::get::<AssetDto>(&path).await {
                    Ok(a) if a.variants_pending => continue,
                    Ok(a) => {
                        variants.try_set(Some(a.variants));
                    }
                    Err(_) => {}
                }
                break;
            }
        });
    }
    view! {
        <section class="image-formats" aria-live="polite" data-testid="image-formats">
            <h4>"Formats optimisés"</h4>
            {move || match variants.get() {
                None => view! { <p class="help">"Conversion en attente…"</p> }.into_any(),
                Some(v) if v.is_empty() => view! { <p class="help">"Original uniquement"</p> }.into_any(),
                Some(v) => v.into_iter().map(|f| {
                    let label = if f.mime=="image/avif" {"AVIF"} else {"WebP"};
                    let gain = match f.size.cmp(&original) {
                        std::cmp::Ordering::Less => {
                            let percent = 100 * (original - f.size) / original;
                            if percent == 0 { "< 1 %".into() } else { format!("−{percent} %") }
                        }
                        std::cmp::Ordering::Equal => "Même taille".into(),
                        std::cmp::Ordering::Greater => "Plus lourd".into(),
                    };
                    view! {
                        <a class="row small" href=f.url target="_blank" rel="noopener noreferrer">
                            <strong>{label}</strong>
                            <span class="xs muted">{format!("{} × {}",f.width,f.height)}</span>
                            <span class="spacer"></span>{bytes(Some(f.size))}
                            <span class="tag">{gain}</span>
                        </a>
                    }
                }).collect_view().into_any(),
            }}
        </section>
    }
}
