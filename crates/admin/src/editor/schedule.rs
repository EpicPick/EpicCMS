use super::{Model, SaveStatus, inspector::iso_to_local};
use crate::{api, state::state, ui::Modal};
use epiccms_shared_contracts::{ContentDto, PublicationSchedule, ScheduleRequest};
use leptos::{prelude::*, task::spawn_local};

fn path(model: Model) -> String {
    format!("spaces/{}/contents/{}", model.slug(), model.content_id)
}

#[component]
pub fn Schedule(model: Model) -> impl IntoView {
    let open = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let date = RwSignal::new(String::new());
    let refresh = RwSignal::new(0u32);
    let close = Callback::new(move |()| open.set(false));
    let published = Memo::new(move |_| {
        model
            .meta
            .with(|m| m.as_ref().and_then(|m| m.published_version))
    });
    let job = LocalResource::new(move || {
        let checking = refresh.get() > 0;
        let locale = api::enc(&model.locale.get());
        let published = published.get();
        let base = path(model);
        async move {
            let result = api::get::<Option<PublicationSchedule>>(&format!(
                "{base}/schedule?locale={locale}"
            ))
            .await;
            // Only refresh publication metadata after execution. Keep local edits intact.
            if matches!(result, Ok(None))
                && checking
                && let Ok(content) =
                    api::get::<ContentDto>(&format!("{base}?locale={locale}")).await
                && content.published_version != published
            {
                model.meta.try_update(|m| {
                    if let Some(m) = m
                        && m.locale == content.locale
                        && m.published_version == published
                    {
                        m.published_version = content.published_version;
                        m.published_at = content.published_at;
                        m.state = content.state;
                    }
                });
            }
            result
        }
    });
    let timer = StoredValue::new_local(None);
    Effect::new(move |_| {
        timer.set_value(None);
        if let Some(Ok(Some(s))) = job.get()
            && s.failure.is_none()
        {
            let ms = ((s.publish_at - time::OffsetDateTime::now_utc()).whole_milliseconds())
                .clamp(3000, 60000);
            timer.set_value(Some(gloo_timers::callback::Timeout::new(
                ms as u32,
                move || refresh.update(|n| *n += 1),
            )));
        }
    });
    let submit = move |_| {
        let input = date.get_untracked();
        let d = js_sys::Date::new(&input.clone().into());
        let Some(publish_at) =
            time::OffsetDateTime::from_unix_timestamp_nanos(d.get_time() as i128 * 1_000_000)
                .ok()
                .filter(|t| {
                    *t > time::OffsetDateTime::now_utc()
                        && iso_to_local(
                            &t.format(&time::format_description::well_known::Rfc3339)
                                .unwrap_or_default(),
                        ) == input
                })
        else {
            state().error("Choisis une date future valide dans ton fuseau horaire.");
            return;
        };
        let req = ScheduleRequest {
            locale: Some(model.locale.get_untracked()),
            revision: model.version.get_untracked(),
            publish_at,
        };
        busy.set(true);
        spawn_local(async move {
            match api::post::<_, PublicationSchedule>(&format!("{}/schedule", path(model)), &req)
                .await
            {
                Ok(_) => {
                    state().toast("Publication programmée");
                    open.set(false);
                    date.set(String::new());
                }
                Err(e) => state().error(e.message()),
            }
            busy.set(false);
            refresh.update(|n| *n += 1);
        });
    };
    view! {
        <button class="btn btn-sm" data-testid="schedule" on:click=move |_| { open.set(true); refresh.update(|n| *n+=1); }>
            {move || match job.get() {
                Some(Ok(Some(s))) if s.failure.is_some() => "Échec de publication",
                Some(Ok(Some(_))) => "Programmée",
                _ => "Programmer",
            }}
        </button>
        {move || open.get().then(|| view! {
            <Modal title="Publication programmée" on_close=close>
                <div class="dialog-body schedule-body">
                    {move || match job.get() {
                        None => view! { <p>"Chargement…"</p> }.into_any(),
                        Some(Err(e)) => view! { <p role="alert">{e.message()}</p> }.into_any(),
                        Some(Ok(Some(s))) => {
                            let url = format!("{}/schedule/{}?locale={}",path(model),s.id,api::enc(&s.locale));
                            let failed = s.failure.is_some();
                            view! {
                                <p>{format!("Révision {} · {} · {} (heure locale)",s.revision,s.locale,iso_to_local(&s.publish_at.format(&time::format_description::well_known::Rfc3339).unwrap_or_default()).replace('T'," "))}</p>
                                {s.failure.map(|code|view! { <p role="alert">{format!("Publication impossible ({code}). Vérifie les droits et le contenu avant de reprogrammer.")}</p> })}
                                <p class="help">"Publier ou dépublier manuellement annule la programmation de cette langue."</p>
                                <button class="btn" disabled=move || busy.get() on:click=move |_| {
                                    busy.set(true);
                                    let url=url.clone();
                                    spawn_local(async move {
                                        match api::delete(&url).await {
                                            Ok(()) => { state().toast("Programmation retirée"); open.set(false); }
                                            Err(e) => state().error(e.message()),
                                        }
                                        busy.set(false);
                                        refresh.update(|n| *n+=1);
                                    });
                                }>{if failed {"Retirer"} else {"Annuler la programmation"}}</button>
                            }.into_any()
                        }
                        Some(Ok(None)) => view! {
                            <p>{move || format!("Révision {} · {}",model.version.get(),model.locale.get())}</p>
                            <p class="help">{move || if model.workflow.with(|w|w.steps.is_empty()){"Seule cette révision sera publiée. Les modifications suivantes resteront en brouillon."}else{"La révision doit rester validée et courante jusqu’à la publication. Toute nouvelle révision fera échouer cette programmation."}}</p>
                            <div class="field"><label class="label" for="publish-at">"Date et heure locales"</label>
                                <input class="input" type="datetime-local" id="publish-at" prop:value=move || date.get() on:input=move |ev| date.set(event_target_value(&ev))/>
                            </div>
                            <button class="btn btn-primary" on:click=submit disabled=move || !model.validated() || busy.get() || date.get().is_empty() || model.status.get()!=SaveStatus::Saved || model.meta.with(|m|m.as_ref().is_none_or(|m|m.published_version==Some(model.version.get())))>"Confirmer la programmation"</button>
                            <crate::pages::campaigns::PinToCampaign model on_done=Callback::new(move |()| open.set(false))/>
                        }.into_any(),
                    }}
                </div>
            </Modal>
        })}
    }
}
