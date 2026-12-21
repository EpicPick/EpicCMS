//! Forms of published pages: anonymous submissions checked against the published form,
//! then read, exported and deleted by the team.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::outbox::{self, events};
use crate::{App, SpaceAccess, audit, delivery};
use epiccms_domain::auth::Scope;
use epiccms_domain::ops::find_block;
use epiccms_domain::{Document, ValidationIssue};
use epiccms_persistence::cursor::{Cursor, page_size};
use epiccms_persistence::forms::{self as repo, SubmissionRow};
use epiccms_shared_contracts::*;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use uuid::Uuid;

const FORM: &str = "form";
const FIELD: &str = "form_field";
const MAX_ANSWER: usize = 5_000;
const MAX_PER_HOUR: i64 = 500;

fn text<'a>(fields: &'a Map<String, Value>, key: &str) -> &'a str {
    fields.get(key).and_then(Value::as_str).unwrap_or("").trim()
}

pub struct Received {
    /// Message written by the team for the visitor.
    pub message: String,
}

/// A visitor's answers: `f_<field id>` keys, plus the `website` trap and `elapsed`.
pub async fn submit(
    app: &App,
    space_ref: &str,
    content: Uuid,
    block: Uuid,
    locale: Option<&str>,
    answers: HashMap<String, String>,
) -> AppResult<Received> {
    let space = app.cached_space(space_ref).await?;
    epiccms_persistence::select_space(space.id);
    let access = SpaceAccess {
        custom_role: None,
        space,
        role: None,
        scopes: [Scope::ContentRead].into_iter().collect(),
    };
    let locales = delivery::candidates(&access, locale, delivery::Fallback::Chain)?;
    let mut row = None;
    for l in &locales {
        row = epiccms_persistence::delivery::published_by_id(&app.db, access.id(), content, l)
            .await?;
        if row.is_some() {
            break;
        }
    }
    let row = row.ok_or_else(|| AppError::not_found("form"))?;
    // the form may come from a synchronised block
    let mut docs = [Document::from_value(row.content).map_err(AppError::Internal)?];
    crate::saved::resolve(
        app,
        access.id(),
        &mut docs,
        &locales,
        crate::saved::Sources::Public,
    )
    .await?;
    let form = find_block(&docs[0].fields, block)
        .filter(|b| b["component"] == FORM)
        .and_then(|b| b["fields"].as_object())
        .ok_or_else(|| AppError::not_found("form"))?;
    let message = match text(form, "success") {
        "" => "Merci, votre message a bien été envoyé.",
        m => m,
    }
    .to_string();

    // robots fill the hidden field, or answer at once: they get the same reply
    let trapped = answers.get("website").is_some_and(|v| !v.is_empty());
    let hasty = answers
        .get("elapsed")
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|ms| ms < 1_500);
    if trapped || hasty {
        metrics::counter!("epiccms_forms_total", "result" => "spam").increment(1);
        return Ok(Received { message });
    }

    let mut issues = vec![];
    let mut kept = vec![];
    let fields = form.get("items").and_then(Value::as_array);
    for f in fields
        .into_iter()
        .flatten()
        .filter(|f| f["component"] == FIELD)
    {
        let (Some(id), Some(def)) = (f["id"].as_str(), f["fields"].as_object()) else {
            continue;
        };
        let key = format!("f_{id}");
        let value = answers.get(&key).map(|v| v.trim()).unwrap_or("");
        let label = text(def, "label");
        let mut refuse = |code: &str, message: String| {
            issues.push(ValidationIssue::new(format!("/{key}"), code, message));
        };
        if value.is_empty() {
            if def.get("required") == Some(&Value::Bool(true)) {
                refuse("required", format!("« {label} » est obligatoire."));
            }
            continue;
        }
        if value.chars().count() > MAX_ANSWER {
            refuse("too_long", format!("« {label} » est trop long."));
            continue;
        }
        let valid = match text(def, "kind") {
            "email" => looks_like_email(value),
            "choice" => text(def, "choices").lines().any(|c| c.trim() == value),
            _ => true,
        };
        if !valid {
            refuse("invalid", format!("« {label} » n’est pas valide."));
            continue;
        }
        let value = if text(def, "kind") == "checkbox" {
            "Oui"
        } else {
            value
        };
        kept.push(json!({"label": label, "value": value}));
    }
    let consent = text(form, "consent");
    if !consent.is_empty() {
        if answers.get("consent").is_none_or(|v| v.is_empty()) {
            issues.push(ValidationIssue::new(
                "/consent",
                "required",
                "Votre accord est nécessaire pour envoyer ce formulaire.",
            ));
        }
        kept.push(json!({"label": consent, "value": "Oui"}));
    }
    if !issues.is_empty() {
        return Err(AppError::Validation(issues));
    }
    if kept.is_empty() {
        return Err(AppError::bad("the form is empty"));
    }
    if repo::recent(&app.db, access.id()).await? >= MAX_PER_HOUR {
        metrics::counter!("epiccms_forms_total", "result" => "limited").increment(1);
        return Err(AppError::QuotaExceeded(
            "Trop de messages reçus. Réessayez plus tard.".into(),
        ));
    }
    let name = match text(form, "heading") {
        "" => row.name.as_str(),
        h => h,
    };
    let submission = SubmissionRow {
        id: Uuid::now_v7(),
        item_id: content,
        block_id: block,
        form: name.chars().take(200).collect(),
        path: row.path,
        locale: row.locale,
        answers: json!(kept),
        read_at: None,
        created_at: time::OffsetDateTime::now_utc(),
    };
    let mut tx = app.db.begin().await?;
    repo::insert(&mut *tx, access.id(), &submission).await?;
    // no personal data in the event: receivers read the answers with their own rights
    outbox::emit(
        &mut *tx,
        access.id(),
        events::FORM_SUBMITTED,
        json!({"submissionId": submission.id, "contentId": content, "blockId": block,
            "form": submission.form, "path": submission.path, "locale": submission.locale}),
    )
    .await?;
    tx.commit().await?;
    metrics::counter!("epiccms_forms_total", "result" => "ok").increment(1);
    Ok(Received { message })
}

fn looks_like_email(v: &str) -> bool {
    v.split_once('@').is_some_and(|(user, host)| {
        !user.is_empty()
            && host.contains('.')
            && !host.starts_with('.')
            && !host.ends_with('.')
            && !v.contains(char::is_whitespace)
            && !host.contains('@')
    })
}

fn dto(r: SubmissionRow) -> SubmissionDto {
    SubmissionDto {
        id: r.id,
        content_id: r.item_id,
        block_id: r.block_id,
        form: r.form,
        path: r.path,
        locale: r.locale,
        answers: serde_json::from_value(r.answers).unwrap_or_default(),
        read: r.read_at.is_some(),
        created_at: r.created_at,
    }
}

pub async fn forms(app: &App, access: &SpaceAccess) -> AppResult<Vec<FormDto>> {
    access.require(Scope::SubmissionsRead)?;
    Ok(repo::forms(&app.db, access.id())
        .await?
        .into_iter()
        .map(|f| FormDto {
            block_id: f.block_id,
            content_id: f.item_id,
            name: f.form,
            path: f.path,
            total: f.total,
            unread: f.unread,
        })
        .collect())
}

pub async fn submissions(
    app: &App,
    access: &SpaceAccess,
    block: Option<Uuid>,
    cursor: Option<&str>,
    limit: Option<i64>,
) -> AppResult<Page<SubmissionDto>> {
    access.require(Scope::SubmissionsRead)?;
    let limit = page_size(limit, 50, 100);
    let after = cursor
        .map(|c| Cursor::decode(c).ok_or_else(|| AppError::bad("invalid cursor")))
        .transpose()?;
    let mut rows = repo::list(&app.db, access.id(), block, after, limit + 1).await?;
    let next_cursor = (rows.len() as i64 > limit).then(|| {
        rows.truncate(limit as usize);
        rows.last()
            .map(|r| {
                Cursor {
                    ts: r.created_at,
                    id: r.id,
                }
                .encode()
            })
            .unwrap_or_default()
    });
    Ok(Page {
        data: rows.into_iter().map(dto).collect(),
        next_cursor,
    })
}

pub async fn set_read(app: &App, access: &SpaceAccess, id: Uuid, read: bool) -> AppResult<()> {
    access.require(Scope::SubmissionsRead)?;
    if repo::set_read(&app.db, access.id(), id, read).await? {
        Ok(())
    } else {
        Err(AppError::not_found("submission"))
    }
}

pub async fn delete(app: &App, actor: &Actor, access: &SpaceAccess, id: Uuid) -> AppResult<()> {
    access.require(Scope::SubmissionsRead)?;
    access.require(Scope::ContentDestructive)?;
    let mut tx = app.db.begin().await?;
    if !repo::delete(&mut *tx, access.id(), id).await? {
        return Err(AppError::not_found("submission"));
    }
    record(&mut tx, actor, access, "form.submission_deleted", id).await?;
    tx.commit().await?;
    Ok(())
}

async fn record(
    tx: &mut sqlx::PgConnection,
    actor: &Actor,
    access: &SpaceAccess,
    action: &str,
    id: Uuid,
) -> AppResult<()> {
    audit::record(
        tx,
        actor,
        Some(access.id()),
        action,
        Some(("form", id)),
        json!({}),
    )
    .await?;
    Ok(())
}

/// Answers of one form as CSV (semicolons, UTF-8 with BOM: opens in spreadsheets).
pub async fn export(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    block: Uuid,
) -> AppResult<String> {
    access.require(Scope::SubmissionsRead)?;
    let rows: Vec<SubmissionDto> = repo::list(&app.db, access.id(), Some(block), None, 10_000)
        .await?
        .into_iter()
        .map(dto)
        .collect();
    let mut tx = app.db.begin().await?;
    record(&mut tx, actor, access, "form.exported", block).await?;
    tx.commit().await?;
    Ok(csv(&rows))
}

fn csv(rows: &[SubmissionDto]) -> String {
    let mut labels: Vec<&str> = vec![];
    for a in rows.iter().flat_map(|r| &r.answers) {
        if !labels.contains(&a.label.as_str()) {
            labels.push(&a.label);
        }
    }
    let mut out = String::from("\u{feff}");
    let mut line = |cells: Vec<String>| {
        out.push_str(&cells.join(";"));
        out.push_str("\r\n");
    };
    line(
        ["Date", "Page", "Langue"]
            .into_iter()
            .chain(labels.iter().copied())
            .map(cell)
            .collect(),
    );
    for r in rows {
        let date = r
            .created_at
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        let mut cells = vec![cell(&date), cell(&r.path), cell(&r.locale)];
        cells.extend(labels.iter().map(|l| {
            cell(
                r.answers
                    .iter()
                    .find(|a| a.label == *l)
                    .map(|a| a.value.as_str())
                    .unwrap_or(""),
            )
        }));
        line(cells);
    }
    out
}

/// A cell starting like a formula is neutralised: visitors write these values.
fn cell(v: &str) -> String {
    let guard = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", v.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_cells_are_inert() {
        assert_eq!(cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(cell("a;b"), "\"a;b\"");
    }

    #[test]
    fn emails() {
        assert!(looks_like_email("a.b@exemple.fr"));
        for bad in ["a", "@b.fr", "a@b", "a@.fr", "a b@c.fr", "a@b@c.fr"] {
            assert!(!looks_like_email(bad), "{bad}");
        }
    }
}
