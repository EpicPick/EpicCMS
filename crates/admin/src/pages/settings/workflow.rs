use super::*;
use epiccms_domain::auth::Role;

const ROLES: [(Role, &str); 5] = [
    (Role::Owner, "Propriétaire"),
    (Role::Admin, "Administrateur"),
    (Role::Publisher, "Responsable de publication"),
    (Role::Editor, "Éditeur"),
    (Role::Developer, "Développeur"),
];

fn step(key: &str, label: &str) -> WorkflowStep {
    WorkflowStep {
        key: key.into(),
        label: label.into(),
        roles: ROLES
            .iter()
            .take(if key == "ready" { 3 } else { 5 })
            .map(|(r, _)| *r)
            .collect(),
    }
}

#[component]
pub fn SettingsPanel() -> impl IntoView {
    let space = current_space().get_untracked().expect("space");
    let writable = matches!(space.role.as_deref(), Some("owner" | "admin"));
    let path = StoredValue::new(format!("spaces/{}/workflow", space.slug));
    let draft = RwSignal::new(Workflow::default());
    let loaded = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let dirty = RwSignal::new(false);
    spawn_local(async move {
        let result = api::get::<Workflow>(&path.get_value()).await;
        if loaded.is_disposed() {
            return;
        }
        match result {
            Ok(flow) => {
                draft.set(flow);
                loaded.set(true);
            }
            Err(e) => error.set(e.message()),
        }
    });
    let save = move |_| {
        let flow = draft.get_untracked();
        if let Err(message) = flow.validate() {
            error.set(message.into());
            return;
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            let result = api::post::<_, Workflow>(&path.get_value(), &flow).await;
            if busy.is_disposed() {
                return;
            }
            match result {
                Ok(saved) => {
                    draft.set(saved);
                    dirty.set(false);
                    state().toast("Circuit de validation enregistré");
                }
                Err(e) => error.set(e.message()),
            }
            busy.set(false);
        })
    };
    view! {
        <section class="card">
            <div class="card-head"><h2>"Circuit de validation"</h2></div>
            <div class="card-body workflow-settings">
                <p>"Les étapes s’appliquent à chaque traduction. Toute nouvelle révision repart en brouillon. Seule la dernière étape permet de publier."</p>
                <label class="check"><input type="checkbox" disabled=move || !writable || busy.get() || !loaded.get()
                    prop:checked=move || draft.with(|w|!w.steps.is_empty())
                    on:change=move |ev|{
                        let enabled=event_target_checked(&ev);
                        draft.update(|w|w.steps=if enabled{vec![step("draft","Brouillon"),step("review","Relecture"),step("ready","Prêt à publier")]}else{vec![]});
                        dirty.set(true);
                    }/>"Activer le circuit de validation"</label>
                {move || {
                    let steps=draft.get().steps;
                    let count=steps.len();
                    steps.into_iter().enumerate().map(|(i,s)|{
                        let terminal=s.key=="ready";
                        let middle=i>0 && !terminal;
                        let roles=s.roles;
                        view!{
                            <fieldset class="workflow-step" disabled=move || !writable || busy.get()>
                                <legend>{format!("Étape {} sur {count}",i+1)}</legend>
                                <div class="row">
                                    <input class="input" aria-label=format!("Nom de l’étape {}",i+1) maxlength="60" prop:value=s.label
                                        on:input=move |ev|{draft.update_untracked(|w|w.steps[i].label=event_target_value(&ev));dirty.set(true);}/>
                                    {middle.then(||view!{
                                        <button class="btn btn-sm" aria-label="Monter" disabled=i==1 on:click=move |_|{draft.update(|w|w.steps.swap(i,i-1));dirty.set(true);}>"↑"</button>
                                        <button class="btn btn-sm" aria-label="Descendre" disabled=i+2==count on:click=move |_|{draft.update(|w|w.steps.swap(i,i+1));dirty.set(true);}>"↓"</button>
                                        <button class="btn btn-sm" on:click=move |_|{draft.update(|w|{w.steps.remove(i);});dirty.set(true);}>"Retirer"</button>
                                    })}
                                </div>
                                <p class="help">{if i==0{"Qui peut renvoyer en brouillon ?"}else{"Qui peut faire passer le contenu à cette étape ?"}}</p>
                                <div class="row-wrap">{ROLES.into_iter().take(if terminal{3}else{5}).map(|(role,name)|view!{
                                    <label class="check"><input type="checkbox" prop:checked=roles.contains(&role) on:change=move |ev|{
                                        draft.update_untracked(|w|{
                                            let r=&mut w.steps[i].roles;
                                            r.retain(|v|*v!=role);
                                            if event_target_checked(&ev){r.push(role);}
                                        });
                                        dirty.set(true);
                                    }/>{name}</label>
                                }).collect_view()}</div>
                            </fieldset>
                        }
                    }).collect_view()
                }}
                {move || draft.with(|w|(2..8).contains(&w.steps.len())).then(||view!{
                    <div><button class="btn" disabled=move || !writable || busy.get() on:click=move |_|{
                        draft.update(|w|{
                            let key=(1..=8).map(|i|format!("review_{i}")).find(|key|!w.steps.iter().any(|s|&s.key==key)).unwrap();
                            w.steps.insert(w.steps.len()-1,step(&key,"Nouvelle étape"));
                        }); dirty.set(true);
                    }>"Ajouter une étape"</button></div>
                })}
                {move || dirty.get().then(||view!{<p class="banner banner-warn">"Modifier ce circuit remet toutes les traductions en brouillon pour validation. Les versions publiques restent en ligne. Annulez d’abord les programmations en attente."</p>})}
                {move || (!error.get().is_empty()).then(||view!{<p class="banner banner-error" role="alert">{error.get()}</p>})}
                <div><button class="btn btn-primary" disabled=move || !writable || !dirty.get() || busy.get() on:click=save>"Enregistrer le circuit"</button></div>
            </div>
        </section>
    }
}
