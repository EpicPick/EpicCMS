//! "Style" panel of a section: named choices applied immediately in the preview.
use super::model::{Model, style_of};
use epiccms_domain::ops::Operation;
use epiccms_domain::style::BlockStyle;
use leptos::prelude::*;
use serde_json::{Value, json};
use uuid::Uuid;

type Choice = (&'static str, &'static str);

const ROWS: [(&str, &str, &[Choice]); 8] = [
    (
        "background",
        "Fond",
        &[
            ("", "Auto"),
            ("soft", "Teinté"),
            ("accent", "Couleur"),
            ("dark", "Sombre"),
        ],
    ),
    (
        "spaceTop",
        "Espace haut",
        &[
            ("none", "0"),
            ("small", "S"),
            ("", "Auto"),
            ("large", "L"),
            ("huge", "XL"),
        ],
    ),
    (
        "spaceBottom",
        "Espace bas",
        &[
            ("none", "0"),
            ("small", "S"),
            ("", "Auto"),
            ("large", "L"),
            ("huge", "XL"),
        ],
    ),
    (
        "align",
        "Alignement",
        &[
            ("", "Auto"),
            ("left", "Gauche"),
            ("center", "Centre"),
            ("right", "Droite"),
        ],
    ),
    (
        "width",
        "Largeur",
        &[
            ("narrow", "Étroite"),
            ("", "Auto"),
            ("wide", "Large"),
            ("full", "Pleine"),
        ],
    ),
    (
        "hideOn",
        "Masquer sur",
        &[
            ("", "Aucun"),
            ("mobile", "Mobile"),
            ("desktop", "Ordinateur"),
        ],
    ),
    (
        "textSize",
        "Texte",
        &[
            ("", "Auto"),
            ("small", "S"),
            ("medium", "M"),
            ("large", "L"),
        ],
    ),
    (
        "visibility",
        "Visibilité",
        &[("", "Auto"), ("visible", "Visible"), ("hidden", "Masqué")],
    ),
];

#[component]
pub fn StyleSection(model: Model, id: Uuid) -> impl IntoView {
    let style = Memo::new(move |_| {
        model
            .block(id)
            .as_ref()
            .and_then(style_of)
            .unwrap_or_default()
    });
    let scope = move || {
        if model.screen_styles.get() {
            model.viewport.get()
        } else {
            String::new()
        }
    };
    let current = move |key: &str| {
        let all = json!(style.get());
        let device = scope();
        let values = if device.is_empty() {
            &all
        } else {
            &all[&device]
        };
        values
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let set = move |key: &str, value: &str| {
        let mut next = json!(style.get_untracked());
        let device = untrack(scope);
        let target = if device.is_empty() {
            &mut next
        } else {
            &mut next[&device]
        };
        if value.is_empty() {
            if let Some(obj) = target.as_object_mut() {
                obj.remove(key);
            }
        } else {
            target[key] = json!(value);
        }
        if !device.is_empty() && next[&device].as_object().is_none_or(|o| o.is_empty()) {
            next.as_object_mut().unwrap().remove(&device);
        }
        if let Ok(style) = serde_json::from_value::<BlockStyle>(next) {
            model.apply(vec![Operation::SetStyle {
                block_id: id,
                style: Some(style),
            }]);
        }
    };
    let readonly = !model.can("content:write");
    view! {
        <div class="insp-section" data-testid="style-section">
            <div class="insp-title row"><h3 class="grow">"Style"</h3>
                {move || (!style.get().is_empty() && !readonly).then(|| view! { <button class="btn btn-sm btn-ghost" on:click=move |_| {
                    let mut next=style.get_untracked();
                    match untrack(scope).as_str(){
                        "desktop"=>next.desktop=None,"tablet"=>next.tablet=None,"mobile"=>next.mobile=None,
                        _=>next=BlockStyle{desktop:next.desktop,tablet:next.tablet,mobile:next.mobile,..Default::default()}
                    }
                    model.apply(vec![Operation::SetStyle { block_id: id, style: Some(next) }]); }>"Réinitialiser"</button> })}
            </div>
            <div class="segmented" role="group" aria-label="Style par écran">
                {[("","Tous"),("desktop","Bureau"),("tablet","Tablette"),("mobile","Mobile")].into_iter().map(|(key,label)|view!{
                    <button type="button" aria-pressed=move ||(scope()==key).to_string() on:click=move |_|{
                        model.screen_styles.set(!key.is_empty());
                        if !key.is_empty(){model.viewport.set(key.into());}
                    }>{label}</button>
                }).collect_view()}
            </div>
            <p class="help">{move ||if scope().is_empty(){"Style commun à tous les écrans."}else{"Auto reprend le style commun. Réinitialiser ne touche que cet écran."}}</p>
            {ROWS.into_iter().map(|(key, label, choices)| view! {
                <div class="style-row" style:display=move ||if match key{
                    "background"|"hideOn"=>!scope().is_empty(),
                    "textSize"|"visibility"=>scope().is_empty(),
                    _=>false,
                }{"none"}else{""}><span>{label}</span>
                    <div class="segmented" role="group" aria-label=label data-style=key>
                        {choices.iter().map(|(value, text)| view! {
                            <button type="button" disabled=readonly data-value=*value aria-pressed=move || (current(key) == *value).to_string() on:click=move |_| set(key, value)>{*text}</button>
                        }).collect::<Vec<_>>()}
                    </div>
                </div>
            }).collect::<Vec<_>>()}
        </div>
    }
}
