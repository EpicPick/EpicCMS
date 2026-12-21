//! "Style" panel of a section: named choices applied immediately in the preview.
use super::model::{Model, style_of};
use epiccms_domain::ops::Operation;
use epiccms_domain::style::BlockStyle;
use leptos::prelude::*;
use serde_json::{Value, json};
use uuid::Uuid;

type Choice = (&'static str, &'static str);

const ROWS: [(&str, &str, &[Choice]); 6] = [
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
    let current = move |key: &str| {
        json!(style.get())
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let set = move |key: &str, value: &str| {
        let mut next = json!(style.get_untracked());
        next[key] = if value.is_empty() {
            Value::Null
        } else {
            json!(value)
        };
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
                {move || (!style.get().is_empty() && !readonly).then(|| view! { <button class="btn btn-sm btn-ghost" on:click=move |_| { model.apply(vec![Operation::SetStyle { block_id: id, style: None }]); }>"Réinitialiser"</button> })}
            </div>
            {ROWS.into_iter().map(|(key, label, choices)| view! {
                <div class="style-row"><span>{label}</span>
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
