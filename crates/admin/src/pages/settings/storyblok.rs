use super::*;
use std::collections::BTreeMap;

#[component]
pub fn Import() -> impl IntoView {
    let slug = space_slug();
    let space = current_space();
    let writable = can(&space.get_untracked(), "import:write");
    let file = StoredValue::new_local(None::<web_sys::File>);
    let ready = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let report = RwSignal::new(None::<StoryblokReport>);
    let error = RwSignal::new(String::new());
    let mapping = RwSignal::new(BTreeMap::<String, String>::new());
    let edited = RwSignal::new(false);
    let remote = RwSignal::new(false);
    let sync = RwSignal::new(false);
    let region = RwSignal::new("eu".to_string());
    let id = RwSignal::new(String::new());
    let secret = RwSignal::new(String::new());
    let reset = move || {
        report.set(None);
        error.set(String::new());
        edited.set(false);
        mapping.set(BTreeMap::new());
    };
    let run = move |apply: bool| {
        let mut path = format!("spaces/{}/import/storyblok", slug.get_untracked());
        let input = if remote.get_untracked() {
            path.push_str("/remote");
            wasm_bindgen::JsValue::from_str(&serde_json::json!({"region":region.get_untracked(),"spaceId":id.get_untracked().trim(),"token":secret.get_untracked().trim()}).to_string())
        } else if let Some(input) = file.get_value() {
            input.into()
        } else {
            return;
        };
        let changes = mapping.get_untracked();
        let mut params = Vec::new();
        if sync.get_untracked() {
            params.push("sync=true".into());
        }
        if !changes.is_empty() {
            params.push(format!(
                "mapping={}",
                api::enc(&serde_json::to_string(&changes).unwrap_or_default())
            ));
        }
        let confirm = if apply {
            let Some(token) = report.get_untracked().and_then(|r| r.confirmation) else {
                return;
            };
            Some(token)
        } else {
            None
        };
        if !params.is_empty() {
            path.push('?');
            path.push_str(&params.join("&"));
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            let result = api::storyblok(&path, input, confirm).await;
            if busy.is_disposed() {
                return;
            }
            match result {
                Ok(r) => {
                    if r.applied {
                        secret.set(String::new());
                    }
                    report.set(Some(r));
                    edited.set(false);
                }
                Err(e) => {
                    error.set(e.message());
                    edited.set(true);
                }
            }
            busy.set(false);
        });
    };
    view! {
        <section class="card" data-testid="storyblok-import">
            <div class="card-head"><h2>"Importer depuis Storyblok"</h2></div>
            <div class="card-body sb-import">
                <h3>"1. Source des données"</h3>
                <select class="input" aria-label="Source Storyblok" disabled=move || !writable || busy.get()
                    on:change=move |ev|{
                        reset(); sync.set(false); secret.set(String::new()); ready.set(false); file.set_value(None);
                        remote.set(event_target_value(&ev)=="api");
                    }>
                    <option value="file">"Fichier JSON ou ZIP"</option>
                    <option value="api">"Connexion API Storyblok"</option>
                </select>
                {move || if remote.get(){view!{
                    <label class="field">"Région du Space"
                        <select class="input" prop:value=move || region.get() disabled=move || busy.get() on:change=move |ev|{region.set(event_target_value(&ev));reset();}>
                            <option value="eu">"Union européenne"</option><option value="us">"États-Unis"</option>
                            <option value="ca">"Canada"</option><option value="ap">"Australie"</option><option value="cn">"Chine"</option>
                        </select>
                    </label>
                    <label class="field">"Space ID"<input class="input" inputmode="numeric" prop:value=move || id.get() disabled=move || busy.get()
                        on:input=move |ev|{id.set(event_target_value(&ev));reset();}/></label>
                    <label class="field">"Jeton personnel Storyblok"<input class="input" type="password" autocomplete="off" prop:value=move || secret.get() disabled=move || busy.get()
                        on:input=move |ev|{secret.set(event_target_value(&ev));reset();}/></label>
                    <p class="help">"Utilisez un jeton de la Management API avec accès en lecture. EpicCMS ne l’enregistre pas. L’analyse et la confirmation relisent les stories et leurs médias publics. Cela peut prendre plusieurs minutes."</p>
                }.into_any()}else{view!{
                <p>"Choisissez un JSON contenant components et stories, ou un ZIP avec components.json, stories.json et les fichiers dans assets/."</p>
                <input type="file" class="input" aria-label="Export Storyblok" accept=".json,.zip" disabled=move || !writable || busy.get()
                    on:change=move |ev| {
                        let input=event_target::<web_sys::HtmlInputElement>(&ev).files().and_then(|f| f.get(0));
                        ready.set(input.is_some());
                        file.set_value(input);
                        reset();
                    }/>
                <p class="help">"200 Mio maximum. L’analyse ne modifie rien. Aucun fichier distant ne sera téléchargé."</p>
                }.into_any()}}
                <label class="row"><input type="checkbox" prop:checked=move || sync.get() disabled=move || !writable || busy.get()
                    on:change=move |ev|{sync.set(event_target_checked(&ev));report.set(None);edited.set(false);error.set(String::new());}/>
                    "Synchroniser les brouillons déjà importés"</label>
                {move || sync.get().then(||view!{<p class="help">"Les champs du brouillon seront remplacés par ceux de la source. Les modifications locales sont protégées. Les traductions absentes de la source restent intactes."</p>})}
                <div class="row"><button class="btn" disabled=move || !writable || busy.get() || if remote.get(){id.get().trim().parse::<std::num::NonZeroU64>().is_err() || secret.get().trim().is_empty()}else{!ready.get()} on:click=move |_|run(false)>{move || if remote.get(){"Analyser le Space"}else{"Analyser le fichier"}}</button>
                    <span role="status">{move || busy.get().then_some("Traitement en cours…")}</span>
                </div>
                {(!writable).then(||view!{<p class="banner banner-warn">"Droit d’import requis."</p>})}
                {move || (!error.get().is_empty()).then(|| view!{<p role="alert" class="banner banner-error">{error.get()}</p>})}
                {move || report.get().map(|r|view! {
                    <h3>"2. Correspondances des composants"</h3>
                    <p class="help">"Indiquez une clé existante compatible ou une nouvelle clé. Les schémas existants restent inchangés."</p>
                    {r.mapping.into_iter().map(|(name,key)| {
                        let source=name.clone();
                        let new=r.new_components.contains(&key);
                        view! {
                            <label class="row"><span class="grow mono">{name}</span>" → "
                                <input class="input mono" aria-label=format!("Clé cible pour {source}") prop:value=key disabled=move || busy.get() || r.applied
                                    on:input=move |ev| {mapping.update(|m|{m.insert(source.clone(),event_target_value(&ev));});edited.set(true);}/>
                                <span class="tag">{if new {"Nouveau"}else{"Existant"}}</span>
                            </label>
                        }
                    }).collect_view()}
                    <h3>{if r.applied {"Import terminé"}else{"3. Simulation"}}</h3>
                    <p data-testid="import-summary">{format!("{} brouillon(s) · {} déjà importé(s) · {} traduction(s) · {} dossier(s) · {} média(s) · {} lien(s) interne(s)",r.stories,r.skipped,r.translations,r.folders,r.assets,r.links)}</p>
                    {r.updates.into_iter().map(|label|view!{<p>{format!("Mise à jour : {label}")}</p>}).collect_view()}
                    {r.baselines.into_iter().map(|label|view!{<p>{format!("Brouillon identique : {label}. Utilisé comme référence pour les prochaines synchronisations.")}</p>}).collect_view()}
                    {r.protected.into_iter().map(|label|view!{<p class="banner banner-warn">{format!("Brouillon protégé : {label}")}</p>}).collect_view()}
                    {r.errors.into_iter().map(|e|view!{<p class="banner banner-error">{e}</p>}).collect_view()}
                    {r.warnings.into_iter().map(|w|view!{<p class="banner banner-warn">{w}</p>}).collect_view()}
                    {if r.applied {view!{<a class="btn" href=format!("/s/{}/contents",slug.get_untracked())>"Voir les contenus"</a>}.into_any()}else{
                        let blocked=r.confirmation.is_none();
                        view!{
                            <p class="help">{move || if sync.get(){"Les mises à jour créent de nouvelles révisions. Aucun contenu ne sera publié."}else{"Les contenus existants seront ignorés. Aucun contenu ne sera publié."}}</p>
                            <div class="row">{move || if edited.get() {
                                view!{<button class="btn" disabled=move || busy.get() on:click=move |_|run(false)>"Relancer la simulation"</button>}.into_any()
                            }else{
                                view!{<button class="btn btn-primary" disabled=move || blocked || busy.get() on:click=move |_|run(true)>"Importer les brouillons"</button>}.into_any()
                            }}</div>
                        }.into_any()
                    }}
                })}
            </div>
        </section>
    }
}
