use super::*;
use crate::ui::{Modal, relative};

#[component]
pub fn DiscussionButton(model: Model) -> impl IntoView {
    let open = RwSignal::new(false);
    let close = Callback::new(move |()| open.set(false));
    view! {
        <button class="btn btn-sm" disabled=move || model.meta.with(Option::is_none) on:click=move |_|open.set(true)>"Discussion"</button>
        {move ||open.get().then(||view!{
            <Modal title="Discussion" on_close=close><Thread model=model/></Modal>
        })}
    }
}

#[component]
fn Thread(model: Model) -> impl IntoView {
    let path = move || {
        format!(
            "spaces/{}/contents/{}/discussion",
            model.slug(),
            model.content_id
        )
    };
    let message = RwSignal::new(String::new());
    let target = RwSignal::new(String::new());
    let refresh = RwSignal::new(0u32);
    let busy = RwSignal::new(false);
    let thread = LocalResource::new(move || {
        refresh.get();
        let url = format!("{}?locale={}", path(), api::enc(&model.locale.get()));
        async move { api::get::<Discussion>(&url).await }
    });
    let send = move |kind: &str| {
        let Some(Ok(data)) = thread.get_untracked() else {
            return;
        };
        let req = DiscussionRequest {
            locale: model.locale.get_untracked(),
            expected_version: model.version.get_untracked(),
            expected_event: data.events.first().map(|e| e.id),
            kind: kind.into(),
            recipient_id: target.get_untracked().parse().ok(),
            message: message.get_untracked(),
        };
        busy.set(true);
        spawn_local(async move {
            let result = api::post::<_, serde_json::Value>(&path(), &req).await;
            if busy.is_disposed() {
                return;
            }
            match result {
                Ok(_) => {
                    message.set(String::new());
                    target.set(String::new());
                }
                Err(e) => state().error(e.message()),
            }
            busy.set(false);
            refresh.update(|n| *n += 1);
        });
    };
    let disabled = move || {
        busy.get()
            || model.status.get() != SaveStatus::Saved
            || !matches!(thread.get(), Some(Ok(_)))
    };
    view! {
        <div class="dialog-body stack-4">
            <div class="row"><strong class="grow">{move ||format!("{} · révision {}",model.locale.get(),model.version.get())}</strong>
                <button class="btn btn-sm" on:click=move |_|refresh.update(|n|*n+=1)>"Actualiser"</button>
            </div>
            {move ||match thread.get(){
                None=>view!{<p>"Chargement…"</p>}.into_any(),
                Some(Err(e))=>view!{<p role="alert">{e.message()}</p>}.into_any(),
                Some(Ok(d))=>view!{
                    <p>{format!("Responsable : {}",d.assignee.unwrap_or_else(||"personne".into()))}</p>
                    {d.correction_pending.then(||view!{<span class="badge badge-warn">"Correction demandée"</span>})}
                    {model.can("content:write").then(||view!{
                        <label class="field">"Destinataire"
                            <select class="input" on:change=move |ev|target.set(event_target_value(&ev))>
                                <option value="">"Sans destinataire explicite"</option>
                                {d.members.into_iter().map(|(id,name)|view!{<option value=id.to_string() selected=target.get_untracked()==id.to_string()>{name}</option>}).collect_view()}
                            </select>
                        </label>
                        <textarea class="input" aria-label="Message" maxlength="2000" rows="3" prop:value=move ||message.get() on:input=move |ev|message.set(event_target_value(&ev))></textarea>
                        <div class="row-wrap">
                            <button class="btn btn-primary" disabled=disabled on:click=move |_|send("comment")>"Commenter"</button>
                            <button class="btn" disabled=disabled on:click=move |_|send("assign")>{move ||if target.get().is_empty(){"Retirer l’attribution"}else{"Attribuer"}}</button>
                            {if d.correction_pending{view!{<button class="btn" disabled=disabled on:click=move |_|send("resolved")>"Marquer comme corrigé"</button>}.into_any()}
                            else{view!{<button class="btn" disabled=disabled on:click=move |_|send("correction")>"Demander une correction"</button>}.into_any()}}
                        </div>
                    })}
                    <ul class="list">{d.events.into_iter().map(|e|view!{
                        <li class="list-item"><div class="grow">
                            <strong>{e.author}</strong>" · "{crate::pages::dashboard::event_label(&e.kind)}
                            {e.recipient.map(|r|format!(" → {r}"))}
                            <div class="small muted">{format!("Rév. {} · {}",e.revision,relative(&e.created_at))}</div>
                            <p style="white-space:pre-wrap;overflow-wrap:anywhere">{e.message}</p>
                        </div></li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </div>
    }
}
