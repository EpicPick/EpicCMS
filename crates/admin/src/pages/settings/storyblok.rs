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
    let run = move |apply: bool| {
        let Some(input) = file.get_value() else {
            return;
        };
        let mut path = format!("spaces/{}/import/storyblok", slug.get_untracked());
        let changes = mapping.get_untracked();
        let mut params = Vec::new();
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
                <p>"1. Choisissez un JSON contenant components et stories, ou un ZIP avec components.json, stories.json et les fichiers dans assets/."</p>
                <input type="file" class="input" aria-label="Export Storyblok" accept=".json,.zip" disabled=move || !writable || busy.get()
                    on:change=move |ev| {
                        let input=event_target::<web_sys::HtmlInputElement>(&ev).files().and_then(|f| f.get(0));
                        ready.set(input.is_some());
                        file.set_value(input);
                        report.set(None);
                        error.set(String::new());
                        mapping.set(BTreeMap::new());
                    }/>
                <p class="help">"200 Mio maximum. L’analyse ne modifie rien. Aucun fichier distant ne sera téléchargé."</p>
                <div class="row"><button class="btn" disabled=move || !ready.get() || busy.get() on:click=move |_|run(false)>"Analyser le fichier"</button>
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
                    {r.errors.into_iter().map(|e|view!{<p class="banner banner-error">{e}</p>}).collect_view()}
                    {r.warnings.into_iter().map(|w|view!{<p class="banner banner-warn">{w}</p>}).collect_view()}
                    {if r.applied {view!{<a class="btn" href=format!("/s/{}/contents",slug.get_untracked())>"Voir les contenus"</a>}.into_any()}else{
                        let blocked=r.confirmation.is_none();
                        view!{
                            <p class="help">"Les contenus existants seront ignorés. Aucun contenu ne sera publié."</p>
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
