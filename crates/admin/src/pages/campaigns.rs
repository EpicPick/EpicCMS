//! Campaigns: calendar, dates, contents pinned to an exact revision, and the site as it
//! will be during the campaign.
use crate::api;
use crate::app::{TopBar, current_space, space_slug};
use crate::state::{self, state};
use crate::ui::{Confirm, Empty, Icon, Loading, Modal};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

/// Value of a `datetime-local` input, in the browser's time zone.
pub fn to_input(t: OffsetDateTime) -> String {
    let d = js_sys::Date::new(&t.format(&Rfc3339).unwrap_or_default().into());
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes()
    )
}

pub fn from_input(value: &str) -> Option<OffsetDateTime> {
    let ms = js_sys::Date::new(&value.into()).get_time();
    if value.is_empty() || ms.is_nan() {
        return None;
    }
    OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000).ok()
}

fn readable(t: OffsetDateTime) -> String {
    let v = to_input(t);
    let (date, time) = v.split_once('T').unwrap_or((&v, ""));
    let mut parts = date.split('-');
    let (y, m, d) = (
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
    );
    format!("{d}/{m}/{y} à {time}")
}

pub fn status(c: &CampaignDto) -> (&'static str, &'static str) {
    match c.status.as_str() {
        "scheduled" => ("Programmée", "badge badge-info"),
        "live" => ("En ligne", "badge badge-published"),
        "ended" => ("Terminée", "badge"),
        "failed" => ("Échec", "badge badge-error"),
        _ => ("En préparation", "badge badge-draft"),
    }
}

#[component]
pub fn Campaigns() -> impl IntoView {
    let slug = space_slug();
    let refresh = RwSignal::new(0u32);
    let editing = RwSignal::new(None::<Option<CampaignDto>>);
    let open = RwSignal::new(None::<Uuid>);
    let reviews = RwSignal::new(None::<CampaignDto>);
    let data = LocalResource::new(move || {
        refresh.get();
        let url = format!("spaces/{}/campaigns", slug.get());
        async move { api::get::<CampaignsDto>(&url).await }
    });
    // starts and ends happen on the server: look again from time to time
    let timer = gloo_timers::callback::Interval::new(20_000, move || {
        // Replacing Detail would close the preview and discard its navigation.
        if document()
            .query_selector("[role=dialog]")
            .ok()
            .flatten()
            .is_some()
        {
            return;
        }
        refresh.try_update(|n| *n += 1);
    });
    let timer = StoredValue::new_local(Some(timer));
    on_cleanup(move || {
        timer.try_update_value(|t| t.take());
    });
    let space = current_space();
    let writable = Signal::derive(move || state::can(&space.get(), "content:write"));
    view! {
        <TopBar title="Campagnes"><button class="btn btn-primary" data-testid="new-campaign" disabled=move || !writable.get() on:click=move |_| editing.set(Some(None))>"＋ Nouvelle campagne"</button></TopBar>
        <div class="page"><div class="page-narrow stack-4">
            <Transition fallback=|| view! { <Loading/> }>
            {move || data.get().map(|r| match r {
                Err(e) => view! { <div class="banner banner-error">{e.message()}</div> }.into_any(),
                Ok(d) => {
                    let empty = d.campaigns.is_empty();
                    let selected = open.get().and_then(|id| d.campaigns.iter().find(|c| c.id == id).cloned());
                    view! {
                        <Calendar data=d.clone() open/>
                        {selected.map(|c| view! { <Detail campaign=c refresh editing reviews/> })}
                        {if empty {
                            view! { <Empty title="Aucune campagne" text="Regroupez des pages, des fiches et des blocs synchronisés : ils passent en ligne ensemble, puis le contenu d’avant revient à la date de fin."/> }.into_any()
                        } else { view! {
                            <section class="card"><table class="table" data-testid="campaigns"><thead><tr><th>"Campagne"</th><th>"État"</th><th>"Début"</th><th>"Fin"</th><th>"Contenus"</th></tr></thead><tbody>
                                {d.campaigns.into_iter().map(|c| { let (label, class) = status(&c); let id = c.id; view! {
                                    <tr class:selected=move || open.get() == Some(id)>
                                        <td><button class="link-btn" on:click=move |_| open.set(Some(id))>{c.name.clone()}</button></td>
                                        <td><span class=class>{label}</span></td>
                                        <td class="small">{c.starts_at.map(readable).unwrap_or_else(|| "Sans date".into())}</td>
                                        <td class="small">{c.ends_at.map(readable).unwrap_or_else(|| "Sans fin".into())}</td>
                                        <td>{c.items.len()}</td></tr>
                                }}).collect::<Vec<_>>()}
                            </tbody></table></section>
                        }.into_any() }}
                    }.into_any()
                }
            })}
            </Transition>
        </div></div>
        {move || editing.get().map(|c| view! { <EditCampaign campaign=c editing refresh open/> })}
        {move || reviews.get().map(|c|view!{<GroupReviews campaign=c reviews/>})}
    }
}

/// Midnight of a day, in the browser's time zone.
fn day_start(year: i32, month: i32, day: i32) -> f64 {
    js_sys::Date::new_with_year_month_day(year as u32, month, day).get_time()
}

fn millis(t: OffsetDateTime) -> f64 {
    (t.unix_timestamp_nanos() / 1_000_000) as f64
}

const MONTHS: [&str; 12] = [
    "Janvier",
    "Février",
    "Mars",
    "Avril",
    "Mai",
    "Juin",
    "Juillet",
    "Août",
    "Septembre",
    "Octobre",
    "Novembre",
    "Décembre",
];

#[component]
fn Calendar(data: CampaignsDto, open: RwSignal<Option<Uuid>>) -> impl IntoView {
    let today = js_sys::Date::new_0();
    // kept across refreshes of the list
    let month = use_context::<RwSignal<i32>>().unwrap_or_else(|| {
        RwSignal::new(today.get_full_year() as i32 * 12 + today.get_month() as i32)
    });
    let data = StoredValue::new(data);
    let now = today.get_time();
    let slug = space_slug();
    view! {
        <section class="card calendar" data-testid="calendar">
            <div class="toolbar"><strong>{move || { let m = month.get(); format!("{} {}", MONTHS[m.rem_euclid(12) as usize], m.div_euclid(12)) }}</strong><span class="spacer"></span>
                <button class="btn btn-sm btn-icon" aria-label="Mois précédent" on:click=move |_| month.update(|m| *m -= 1)><Icon name="back" class="nav-icon"/></button>
                <button class="btn btn-sm btn-icon flip" aria-label="Mois suivant" on:click=move |_| month.update(|m| *m += 1)><Icon name="back" class="nav-icon"/></button>
            </div>
            <div class="cal-grid">
                {["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."].into_iter().map(|d| view! { <div class="cal-head">{d}</div> }).collect::<Vec<_>>()}
                {move || {
                    let m = month.get();
                    let (year, month) = (m.div_euclid(12), m.rem_euclid(12));
                    let first = js_sys::Date::new_with_year_month_day(year as u32, month, 1);
                    let lead = (first.get_day() as i32 + 6) % 7;
                    let days = js_sys::Date::new_with_year_month_day(year as u32, month + 1, 0).get_date() as i32;
                    let cells = (lead + days + 6) / 7 * 7;
                    (0..cells).map(|i| {
                        let day = i - lead + 1;
                        let (from, to) = (day_start(year, month, day), day_start(year, month, day + 1));
                        let outside = day < 1 || day > days;
                        let is_today = now >= from && now < to;
                        let number = js_sys::Date::new_with_year_month_day(year as u32, month, day).get_date();
                        let entries = data.with_value(|d| d.campaigns.iter()
                            .filter(|c| c.status != "failed" && c.starts_at.is_some_and(|s| millis(s) < to && c.ends_at.map(millis).unwrap_or(if c.status == "live" { now } else { millis(s) + 1.0 }) > from))
                            .map(|c| (c.id, c.name.clone(), c.status.clone())).collect::<Vec<_>>());
                        let single = data.with_value(|d| d.publications.iter().filter(|p| { let t = millis(p.publish_at); t >= from && t < to }).cloned().collect::<Vec<_>>());
                        view! {
                            <div class="cal-day" class:outside=outside class:today=is_today>
                                <span class="cal-num">{number}</span>
                                {entries.into_iter().map(|(id, name, status)| view! { <button class=format!("cal-item cal-{status}") title=name.clone() on:click=move |_| open.set(Some(id))>{name.clone()}</button> }).collect::<Vec<_>>()}
                                {single.into_iter().map(|p| view! { <a class="cal-item cal-page" title=format!("Publication de {} à {}", p.name, to_input(p.publish_at).split('T').next_back().unwrap_or("")) href=format!("/s/{}/edit/{}?locale={}", slug.get_untracked(), p.content_id, p.locale)>{p.name.clone()}</a> }).collect::<Vec<_>>()}
                            </div>
                        }
                    }).collect::<Vec<_>>()
                }}
            </div>
        </section>
    }
}

#[component]
fn EditCampaign(
    campaign: Option<CampaignDto>,
    editing: RwSignal<Option<Option<CampaignDto>>>,
    refresh: RwSignal<u32>,
    open: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let slug = space_slug();
    let id = campaign.as_ref().map(|c| c.id);
    let live = campaign.as_ref().is_some_and(|c| c.status == "live");
    let start = campaign.as_ref().and_then(|c| c.starts_at);
    let name = RwSignal::new(
        campaign
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_default(),
    );
    let from = RwSignal::new(start.map(to_input).unwrap_or_default());
    let to = RwSignal::new(match &campaign {
        Some(c) => c.ends_at.map(to_input).unwrap_or_default(),
        None => String::new(),
    });
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let close = Callback::new(move |()| editing.set(None));
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        // an unchanged start keeps its seconds
        let starts_at = if from.get_untracked() == start.map(to_input).unwrap_or_default() {
            start
        } else {
            from_input(&from.get_untracked())
        };
        let req = SaveCampaignRequest {
            name: name.get_untracked(),
            starts_at,
            ends_at: from_input(&to.get_untracked()),
        };
        busy.set(true);
        let base = format!("spaces/{}/campaigns", slug.get_untracked());
        spawn_local(async move {
            let result = match id {
                Some(id) => api::patch::<_, CampaignDto>(&format!("{base}/{id}"), &req).await,
                None => api::post::<_, CampaignDto>(&base, &req).await,
            };
            match result {
                Ok(c) => {
                    open.set(Some(c.id));
                    editing.set(None);
                    refresh.update(|n| *n += 1);
                }
                Err(e) => {
                    error.set(Some(e.message()));
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <Modal title=if id.is_some() { "Modifier la campagne" } else { "Nouvelle campagne" } on_close=close>
            <form on:submit=submit>
                <div class="dialog-body stack-4">
                    <label class="field"><span class="label">"Nom"</span><input class="input" required maxlength="120" autofocus prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/></label>
                    <div class="row" style="align-items:flex-start">
                        <label class="field grow"><span class="label">"Début (facultatif)"</span><input class="input" type="datetime-local" disabled=live prop:value=move || from.get() on:input=move |ev| from.set(event_target_value(&ev))/></label>
                        <label class="field grow"><span class="label">"Fin"</span><input class="input" type="datetime-local" prop:value=move || to.get() on:input=move |ev| to.set(event_target_value(&ev))/><span class="help">"Vide : le contenu reste en ligne."</span></label>
                    </div>
                    {move || error.get().map(|e| view! { <p class="banner banner-error" role="alert">{e}</p> })}
                </div>
                <div class="dialog-foot"><button class="btn" type="button" on:click=move |_| close.run(())>"Annuler"</button>
                    <button class="btn btn-primary" type="submit" disabled=move || busy.get() || name.get().trim().is_empty()>"Enregistrer"</button></div>
            </form>
        </Modal>
    }
}

#[component]
fn Conflict(
    id: Uuid,
    item: CampaignItemDto,
    publisher: bool,
    refresh: RwSignal<u32>,
) -> impl IntoView {
    let slug = space_slug();
    let req = StoredValue::new(ConfirmCampaignRequest {
        content_id: item.content_id,
        locale: item.locale.clone(),
        revision: item.revision,
        online_revision: item.online_revision,
    });
    let accept = move |_| {
        let url = format!("spaces/{}/campaigns/{id}/confirm", slug.get_untracked());
        spawn_local(async move {
            if let Err(e) = api::post::<_, CampaignDto>(&url, &req.get_value()).await {
                state().error(e.message());
            }
            refresh.update(|n| *n += 1);
        });
    };
    let diff = LocalResource::new(move || async move {
        let r = req.get_value();
        let Some(from) = r.online_revision else {
            return Ok(None);
        };
        api::get::<CompareResult>(&format!(
            "spaces/{}/contents/{}/compare?locale={}&from={from}&to={}",
            slug.get_untracked(),
            r.content_id,
            r.locale,
            r.revision
        ))
        .await
        .map(Some)
    });
    view! {
        <div class="card-body" data-testid="campaign-conflict">
            <strong>{format!("{} ({}) : la publication a changé.",item.path,item.locale)}</strong>
            {move ||diff.get().map(|result|match result {
                Err(e)=>view!{<p>{e.message()}</p>}.into_any(),
                Ok(comparison)=>view!{
                    {match comparison{Some(c)=>crate::editor::history::comparison(c).into_any(),None=>view!{<p>"Cette page a été dépubliée. Elle sera remise en ligne."</p>}.into_any()}}
                    {publisher.then(||view!{<button class="btn btn-sm btn-danger" on:click=accept>"Confirmer le remplacement"</button>})}
                }.into_any()
            })}
        </div>
    }
}

#[component]
fn GroupReviews(campaign: CampaignDto, reviews: RwSignal<Option<CampaignDto>>) -> impl IntoView {
    let url = StoredValue::new(format!(
        "spaces/{}/campaigns/{}/reviews",
        space_slug().get_untracked(),
        campaign.id
    ));
    let label = StoredValue::new(campaign.name);
    let address = RwSignal::new(None::<String>);
    let count = RwSignal::new(0);
    let links = LocalResource::new(move || {
        count.get();
        async move { api::get::<Vec<CampaignReview>>(&url.get_value()).await }
    });
    let create = move |_| {
        spawn_local(async move {
            let req = CreateReviewLinkRequest {
                label: label.get_value(),
                locale: None,
                days: 14,
            };
            match api::post::<_, ReviewLinkDto>(&url.get_value(), &req).await {
                Ok(link) => {
                    address.set(link.url);
                    count.update(|n| *n += 1);
                }
                Err(e) => state().error(e.message()),
            }
        })
    };
    let revoke = move |id: Uuid| {
        spawn_local(async move {
            match api::delete(&format!("{}/{id}", url.get_value())).await {
                Ok(()) => {
                    address.set(None);
                    count.update(|n| *n += 1);
                }
                Err(e) => state().error(e.message()),
            }
        })
    };
    view! {
        <Modal title="Relecture de la campagne" on_close=Callback::new(move |()|reviews.set(None))>
            <div class="dialog-body stack-4">
                {matches!(campaign.status.as_str(),"draft"|"failed"|"scheduled").then(||view!{
                    <button class="btn btn-primary" on:click=create>"Créer un lien pour 14 jours"</button>
                })}
                {move ||address.get().map(|a|view!{
                    <label class="field">"Copiez ce lien maintenant. Il ne sera plus affiché après fermeture."
                        <input class="input" aria-label="Lien de relecture" readonly value=a/>
                    </label>
                })}
                {move ||links.get().map(|result|match result{
                    Err(e)=>view!{<p>{e.message()}</p>}.into_any(),
                    Ok(rows)=>rows.into_iter().map(|row|{
                        let group=row.group;
                        let r=row.review;
                        view!{
                            {(group==r.id).then(||view!{<div class="row"><strong>{format!("{} · fin {}",r.label,readable(r.expires_at))}</strong>
                                <button class="btn btn-sm btn-danger" on:click=move |_|revoke(group)>"Révoquer le lien"</button></div>})}
                            <div><strong>{format!("{} ({})",row.page.path,row.page.locale)}</strong>
                                {r.decision.map(|d|format!(" · {} par {} (rév. {})",if d.decision=="approved"{"Validée"}else{"Modifications demandées"},d.by,d.revision))}
                                {r.comments.into_iter().map(|c|view!{<p>{format!("{} (rév. {}) : {}",c.author,c.revision,c.message)}</p>}).collect::<Vec<_>>()}
                            </div>
                        }
                    }).collect::<Vec<_>>().into_any()
                })}
            </div>
        </Modal>
    }
}

#[component]
fn Detail(
    reviews: RwSignal<Option<CampaignDto>>,
    campaign: CampaignDto,
    refresh: RwSignal<u32>,
    editing: RwSignal<Option<Option<CampaignDto>>>,
) -> impl IntoView {
    let slug = space_slug();
    let id = campaign.id;
    let review_copy = campaign.clone();
    let (label, class) = status(&campaign);
    let space = current_space().get_untracked();
    let writer = state::can(&space, "content:write");
    let publisher = state::can(&space, "content:publish");
    let editable = matches!(campaign.status.as_str(), "draft" | "failed") && writer;
    let blocked = campaign.items.iter().any(|i| i.conflict);
    let adding = RwSignal::new(false);
    let confirm = RwSignal::new(None::<&'static str>);
    let session = RwSignal::new(None::<PreviewSessionDto>);
    let busy = RwSignal::new(false);
    let call = move |action: &'static str| {
        busy.set(true);
        let url = format!("spaces/{}/campaigns/{id}", slug.get_untracked());
        spawn_local(async move {
            let result = if action == "delete" {
                api::delete(&url).await
            } else {
                api::post::<_, CampaignDto>(&format!("{url}/{action}"), &serde_json::json!({}))
                    .await
                    .map(|_| ())
            };
            match result {
                Ok(()) => state().toast(match action {
                    "schedule" => "Campagne programmée",
                    "publish" => "Campagne publiée",
                    "delete" => "Campagne supprimée",
                    _ => "Campagne arrêtée",
                }),
                Err(e) => state().error(e.message()),
            }
            busy.try_set(false);
            refresh.update(|n| *n += 1);
        });
    };
    let show = move |content_id: Uuid, locale: String| {
        let url = format!("spaces/{}/preview-sessions", slug.get_untracked());
        spawn_local(async move {
            let req = CreatePreviewSessionRequest {
                content_id,
                locale: Some(locale),
                campaign_id: Some(id),
            };
            match api::post::<_, PreviewSessionDto>(&url, &req).await {
                Ok(s) if s.preview_url.is_none() => state().error(
                    "Configurez l’URL d’aperçu du site dans Paramètres → Aperçu.".to_string(),
                ),
                Ok(s) => session.set(Some(s)),
                Err(e) => state().error(e.message()),
            }
        });
    };
    let remove = move |content: Uuid, locale: String| {
        let url = format!(
            "spaces/{}/campaigns/{id}/items/{content}?locale={}",
            slug.get_untracked(),
            api::enc(&locale)
        );
        spawn_local(async move {
            if let Err(e) = api::delete(&url).await {
                state().error(e.message());
            }
            refresh.update(|n| *n += 1);
        });
    };
    let copy = campaign.clone();
    let status_now = campaign.status.clone();
    let live = status_now == "live";
    view! {
        <section class="card" data-testid="campaign">
            <div class="toolbar"><h2>{campaign.name.clone()}</h2><span class=class>{label}</span>
                <span class="small muted">{format!("{} → {}", campaign.starts_at.map(readable).unwrap_or_else(|| "Sans date".into()), campaign.ends_at.map(readable).unwrap_or_else(|| "sans fin".into()))}</span>
                <span class="spacer"></span>
                {(editable || live && publisher).then(|| view! { <button class="btn btn-sm" on:click=move |_| editing.set(Some(Some(copy.clone())))>"Dates et nom"</button> })}
                {(editable && publisher && campaign.starts_at.is_some()).then(|| view! { <button class="btn btn-sm" data-testid="schedule-campaign" disabled=move || blocked || busy.get() on:click=move |_| call("schedule")>"Programmer"</button> })}
                {(editable && publisher).then(|| view! { <button class="btn btn-sm btn-success" disabled=move || blocked || busy.get() on:click=move |_| call("publish")>"Publier maintenant"</button> })}
                {(status_now == "scheduled" && publisher).then(|| view! { <button class="btn btn-sm" disabled=move || busy.get() on:click=move |_| call("stop")>"Annuler la programmation"</button> })}
                {(live && publisher).then(|| view! { <button class="btn btn-sm btn-danger" disabled=move || busy.get() on:click=move |_| confirm.set(Some("stop"))>"Annuler la publication"</button> })}
                {(matches!(status_now.as_str(), "draft" | "failed" | "ended") && writer).then(|| view! { <button class="btn btn-sm btn-ghost btn-icon" aria-label="Supprimer la campagne" title="Supprimer la campagne" on:click=move |_| confirm.set(Some("delete"))><Icon name="trash" class="nav-icon"/></button> })}
            </div>
            {writer.then(||view!{<div class="toolbar"><button class="btn btn-sm" on:click=move |_|reviews.set(Some(review_copy.clone()))>"Relecture client"</button></div>})}
            {campaign.failure.clone().map(|f| view! { <div class="banner banner-error" style="margin:0 16px 12px">{format!("Rien n’a été publié : {f}")}</div> })}
            {campaign.items.iter().filter(|i|editable && i.conflict).cloned().map(|item|view!{<Conflict id item publisher refresh/>}).collect::<Vec<_>>()}
            {if campaign.items.is_empty() {
                view! { <p class="muted" style="padding:0 16px 16px">"Ajoutez les pages, fiches et blocs synchronisés dans leur version de campagne."</p> }.into_any()
            } else { view! {
                <table class="table"><thead><tr><th>"Contenu"</th><th>"Langue"</th><th>"Version"</th><th></th></tr></thead><tbody>
                    {campaign.items.iter().cloned().map(|i| {
                        let (l1, l2) = (i.locale.clone(), i.locale.clone());
                        view! {
                            <tr data-campaign-item=i.path.clone()><td><a href=format!("/s/{}/edit/{}?locale={}{}", slug.get_untracked(), i.content_id, i.locale,if editable{format!("&campaignId={id}")}else{String::new()})>{i.name.clone()}</a><br/><span class="xs muted mono">{i.path.clone()}</span></td>
                                <td>{i.locale.clone()}</td><td>{format!("rév. {}", i.revision)}{i.preserved.then_some(" · modification manuelle conservée")}{(i.current_revision != i.revision).then(|| view! { <span class="xs muted">{format!(" · brouillon rév. {}", i.current_revision)}</span> })}</td>
                                <td class="row" style="justify-content:flex-end"><button class="btn btn-sm" on:click=move |_| show(i.content_id, l1.clone())>"Voir"</button>
                                    {editable.then(|| view! { <button class="btn btn-sm btn-ghost btn-icon" aria-label=format!("Retirer {}", i.name) on:click=move |_| remove(i.content_id, l2.clone())><Icon name="close" class="nav-icon"/></button> })}</td></tr>
                        }
                    }).collect::<Vec<_>>()}
                </tbody></table>
            }.into_any() }}
            {editable.then(|| view! { <div class="toolbar"><button class="btn btn-sm" data-testid="add-campaign-item" on:click=move |_| adding.set(true)>"＋ Ajouter un contenu"</button>
                <span class="help">"Le dernier brouillon enregistré est retenu. Depuis l’éditeur, « Programmer » permet aussi d’ajouter une page."</span></div> })}
        </section>
        {move || adding.get().then(|| view! { <AddItem id adding refresh/> })}
        {move || confirm.get().map(|action| view! {
            <Confirm title=if action == "stop" { "Arrêter la campagne ?" } else { "Supprimer la campagne ?" }
                message=if action == "stop" { "Le contenu d’avant la campagne revient en ligne immédiatement.".to_string() } else { "Les contenus et leurs versions sont conservés.".to_string() }
                confirm_label=if action == "stop" { "Arrêter" } else { "Supprimer" }
                on_confirm=Callback::new(move |_| { confirm.set(None); call(action); }) on_cancel=Callback::new(move |_| confirm.set(None))/>
        })}
        {move || session.get().map(|s| view! {
            <Modal title="Pendant la campagne" wide=true on_close=Callback::new(move |()| session.set(None))>
                <div class="dialog-body site-frame" data-testid="campaign-preview"><epic-site-frame data-navigate="site" data-session=serde_json::to_string(&s).unwrap_or_default()></epic-site-frame></div>
            </Modal>
        })}
    }
}

#[component]
fn AddItem(id: Uuid, adding: RwSignal<bool>, refresh: RwSignal<u32>) -> impl IntoView {
    let slug = space_slug();
    let query = RwSignal::new(String::new());
    let results = LocalResource::new(move || {
        let url = format!(
            "spaces/{}/contents?limit=30&q={}",
            slug.get(),
            api::enc(&query.get())
        );
        async move {
            api::get::<Page<ContentSummaryDto>>(&url)
                .await
                .map(|p| p.data)
                .unwrap_or_default()
        }
    });
    let close = Callback::new(move |()| adding.set(false));
    let add = move |c: ContentSummaryDto| {
        let url = format!("spaces/{}/campaigns/{id}/items", slug.get_untracked());
        spawn_local(async move {
            let req = CampaignItemRequest {
                content_id: c.id,
                locale: Some(c.locale),
                revision: None,
                reset_draft: false,
            };
            match api::send::<_, CampaignDto>(gloo_net::http::Method::PUT, &url, &req).await {
                Ok(_) => adding.set(false),
                Err(e) => state().error(e.message()),
            }
            refresh.update(|n| *n += 1);
        });
    };
    view! {
        <Modal title="Ajouter un contenu" on_close=close>
            <div class="dialog-body stack-4">
                <input class="input" placeholder="Rechercher une page, une fiche, un bloc" aria-label="Rechercher un contenu" autofocus prop:value=move || query.get() on:input=move |ev| query.set(event_target_value(&ev))/>
                <div class="pal-list" style="max-height:50vh;overflow:auto">
                    <Transition>{move || results.get().map(|list| list.into_iter().map(|c| { let c2 = c.clone(); view! {
                        <button type="button" class="pal-item" style="cursor:pointer" data-content-path=c.path.clone() on:click=move |_| add(c2.clone())>
                            <span class="col grow" style="gap:0"><strong>{c.name.clone()}</strong><span class="xs muted mono">{format!("{} · {} · {}", c.content_type, c.path, c.locale)}</span></span>
                        </button>
                    }}).collect::<Vec<_>>())}</Transition>
                </div>
            </div>
        </Modal>
    }
}

/// In the editor's schedule dialog: pins the saved draft in a campaign being prepared.
#[component]
pub fn PinToCampaign(model: crate::editor::model::Model, on_done: Callback<()>) -> impl IntoView {
    let list = LocalResource::new(move || {
        let url = format!("spaces/{}/campaigns", model.slug());
        async move {
            api::get::<CampaignsDto>(&url)
                .await
                .map(|d| d.campaigns)
                .unwrap_or_default()
                .into_iter()
                .filter(|c| matches!(c.status.as_str(), "draft" | "failed"))
                .collect::<Vec<_>>()
        }
    });
    let choice = RwSignal::new(String::new());
    let reset = RwSignal::new(true);
    let busy = RwSignal::new(false);
    let online = move || {
        model
            .meta
            .with(|m| m.as_ref().is_some_and(|m| m.published_version.is_some()))
    };
    let pin = move |_| {
        let url = format!(
            "spaces/{}/campaigns/{}/items",
            model.slug(),
            choice.get_untracked()
        );
        let req = CampaignItemRequest {
            content_id: model.content_id,
            locale: Some(model.locale.get_untracked()),
            revision: Some(model.version.get_untracked()),
            reset_draft: reset.get_untracked() && untrack(online),
        };
        busy.set(true);
        spawn_local(async move {
            match api::send::<_, CampaignDto>(gloo_net::http::Method::PUT, &url, &req).await {
                Ok(c) => {
                    state().toast(format!("Version ajoutée à « {} »", c.name));
                    if req.reset_draft {
                        let _ = model.load().await;
                        model.push_preview(true);
                    } else {
                        model.campaigns.update(|list| {
                            list.retain(|entry| entry.id != c.id);
                            list.push(c);
                        });
                    }
                    on_done.run(());
                }
                Err(e) => state().error(e.message()),
            }
            busy.try_set(false);
        });
    };
    view! {
        <hr class="divider"/>
        <div class="field"><label class="label" for="campaign-choice">"Ou ajouter cette version à une campagne"</label>
            {move || list.get().map(|l| if l.is_empty() {
                view! { <p class="help"><a href=format!("/s/{}/campaigns", model.slug())>"Créez d’abord une campagne"</a></p> }.into_any()
            } else { view! {
                <select class="select" id="campaign-choice" on:change=move |ev| choice.set(event_target_value(&ev))>
                    <option value="">"Choisir…"</option>
                    {l.into_iter().map(|c| view! { <option value=c.id.to_string()>{c.name.clone()}</option> }).collect::<Vec<_>>()}
                </select>
                {move || online().then(|| view! { <label class="row small" style="margin:8px 0"><input type="checkbox" prop:checked=move || reset.get() on:change=move |ev| reset.set(event_target_checked(&ev))/>"Remettre ensuite le brouillon sur la version en ligne"</label> })}
                <button class="btn" disabled=move || busy.get() || choice.get().is_empty() || model.status.get() != crate::editor::model::SaveStatus::Saved on:click=pin>"Ajouter à la campagne"</button>
            }.into_any() })}
        </div>
    }
}
