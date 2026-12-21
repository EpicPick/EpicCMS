use super::*;
use epiccms_domain::auth::Role;

#[component]
pub fn ReviewBar(model: Model) -> impl IntoView {
    let role = model.space.with_value(|s| {
        s.role.as_deref().map(|r| {
            r.parse::<Role>().unwrap_or_else(|_| {
                if model.can("content:publish") {
                    Role::Publisher
                } else if model.can("content:write") {
                    Role::Editor
                } else {
                    Role::Viewer
                }
            })
        })
    });
    let busy = RwSignal::new(false);
    view! {
        {move || {
            let flow=model.workflow.get();
            let (from,version,locale)=model.meta.with(|m|m.as_ref().map(|m|(m.workflow_state.clone(),m.version,m.locale.clone())))?;
            if flow.steps.is_empty() || locale!=model.locale.get(){return None}
            let current=flow.steps.iter().position(|s|s.key==from)?;
            let targets=role.map(|r|flow.targets(&from,r)).unwrap_or_default();
            Some(view!{
                <section class="workflow-bar row-wrap" aria-label="Circuit de validation">
                    <span class="muted">{format!("Validation · {}/{}",current+1,flow.steps.len())}</span>
                    <strong role="status" data-testid="workflow-step">{flow.steps[current].label.clone()}</strong>
                    <span class="spacer"></span>
                    {targets.is_empty().then(||view!{<span class="help">"Aucune transition disponible pour votre rôle."</span>})}
                    {targets.into_iter().map(|s|{
                        let req=TransitionRequest{locale:locale.clone(),expected_version:version,workflow_version:flow.version,from:from.clone(),to:s.key.clone()};
                        let label=if s.key=="draft"{format!("Retour : {}",s.label)}else{format!("Passer à : {}",s.label)};
                        view!{
                            <button class="btn btn-sm" disabled=move || busy.get() || model.status.get()!=SaveStatus::Saved on:click=move |_|{
                                let req=req.clone();
                                let path=format!("spaces/{}/contents/{}/transitions{}",model.slug(),model.content_id,model.campaign_query('?'));
                                busy.set(true);
                                spawn_local(async move{
                                    let result=api::post::<_,ContentDto>(&path,&req).await;
                                    if busy.is_disposed(){return}
                                    match result{
                                        Ok(content)=>model.meta.update(|m|{
                                            if let Some(m)=m && m.locale==content.locale && m.version==content.version{
                                                m.workflow_state=content.workflow_state;
                                            }
                                        }),
                                        Err(e)=>state().error(e.message())
                                    }
                                    busy.set(false);
                                });
                            }>{label}</button>
                        }
                    }).collect_view()}
                </section>
            })
        }}
    }
}
