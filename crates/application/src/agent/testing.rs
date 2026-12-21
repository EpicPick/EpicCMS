//! A/B tests handled by Epic: a new variant, and what to do with a running test. Both are
//! staged; what visitors see changes only when a person applies the plan, with their right
//! to publish.
use super::*;
use epiccms_domain::experiment::{EXPERIMENT, variant};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperimentInput {
    pub content_id: Uuid,
    #[serde(default)]
    pub locale: Option<String>,
    /// Section to test, or an existing test whose version B is replaced.
    pub block_id: Uuid,
    /// Version B, described like a block of a page.
    pub variant: Value,
    pub name: String,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub share: Option<i32>,
    /// What changes and why it could work better.
    pub hypothesis: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperimentDecision {
    pub experiment_id: Uuid,
    #[serde(default)]
    pub share: Option<i32>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub winner: Option<String>,
    pub reason: String,
}

/// Lines of the plan for a change of a test.
pub(super) fn describe(req: &SaveExperimentRequest) -> (String, Vec<String>) {
    let name = req.name.clone().unwrap_or_default();
    let live = "Visible en ligne dès l’application du plan".to_string();
    let mut details = vec![];
    let title = match (req.action.as_deref(), req.winner.as_deref()) {
        (Some("finish"), Some(w)) => {
            format!("Terminer le test « {name} » : garder {}", w.to_uppercase())
        }
        (Some("start"), _) => format!("Lancer le test « {name} »"),
        (Some("pause"), _) => format!("Mettre en pause le test « {name} »"),
        _ if req.goal.is_some() => format!("Préparer le test A/B « {name} »"),
        _ => format!("Changer la répartition du test « {name} »"),
    };
    if let Some(share) = req.share {
        details.push(format!(
            "A : {} % des visiteurs · B : {share} %",
            100 - share
        ));
    }
    if let Some(note) = req.note.as_ref().filter(|n| !n.is_empty()) {
        details.push(note.clone());
    }
    details.push(if req.goal.is_some() && req.action.is_none() {
        "Pas encore lancé : publiez la page, puis lancez le test".into()
    } else {
        live
    });
    (title, details)
}

pub async fn stage_experiment(
    app: &App,
    session: Uuid,
    input: ExperimentInput,
) -> AppResult<Value> {
    let (_, access) = session_access(app, session).await?;
    access.require(Scope::ContentWrite)?;
    let reg = staged_registry(app, session, &access).await?;
    if !reg.latest.contains_key(EXPERIMENT) {
        return Err(AppError::conflict(
            "A/B tests are not enabled in this space: the kit must be installed again in Composants",
        ));
    }
    let share = input.share.unwrap_or(50);
    if !(1..=99).contains(&share) {
        return Err(issues(
            "invalid_share",
            "/share",
            "share is the percentage of visitors who see B, 1 to 99",
        ));
    }
    let goal = input.goal.unwrap_or_else(|| "click".into());
    if !matches!(goal.as_str(), "click" | "form") {
        return Err(issues(
            "invalid_goal",
            "/goal",
            "goal must be click or form",
        ));
    }
    let locale = resolve_locale(&access, input.locale.as_deref())?;
    let content = contents::get(app, &access, input.content_id, Some(&locale)).await?;
    // the page as this plan leaves it
    let pending: Vec<Operation> = app
        .agent
        .staged(session)
        .into_iter()
        .filter_map(|a| match a {
            Staged::Changes {
                content_id,
                locale: l,
                operations,
                ..
            } if content_id == input.content_id && l == locale => Some(operations),
            _ => None,
        })
        .flatten()
        .collect();
    let (doc, _) = ops::apply(&content.document, &pending, &reg).map_err(op_error)?;
    let block =
        ops::find_block(&doc.fields, input.block_id).ok_or_else(|| AppError::not_found("block"))?;
    let known = crate::experiments::list(app, &access).await?;
    let mut operations = vec![];
    let test = if block["component"] == EXPERIMENT {
        if known
            .iter()
            .any(|e| e.id == input.block_id && e.started_at.is_some())
        {
            return Err(AppError::conflict(
                "this test already has results: changing version B would mix them. Finish it first, then propose a new test",
            ));
        }
        if let Some(id) = variant(block, 'b')
            .and_then(|b| b["id"].as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
        {
            operations.push(Operation::RemoveBlock { block_id: id });
        }
        input.block_id
    } else {
        let position = ops::block_positions(&doc)
            .into_iter()
            .find(|p| p.id == input.block_id && p.parent_id.is_none())
            .ok_or_else(|| {
                issues(
                    "not_a_section",
                    "/block_id",
                    "only a section placed directly in the page can be tested",
                )
            })?;
        let test = Uuid::now_v7();
        operations.push(Operation::AddBlock {
            parent_id: None,
            field: position.field,
            index: Some(position.index),
            block: NewBlock {
                component: EXPERIMENT.into(),
                schema_version: None,
                fields: Map::new(),
                id: Some(test),
                style: None,
            },
        });
        operations.push(Operation::MoveBlock {
            block_id: input.block_id,
            parent_id: Some(test),
            field: "a".into(),
            index: None,
        });
        test
    };
    block_ops(
        &reg,
        Some(test),
        "b",
        &json!([input.variant]),
        "/variant",
        &mut operations,
        &mut vec![],
    )?;
    let request = SaveExperimentRequest {
        content_id: Some(input.content_id),
        name: Some(input.name.trim().chars().take(120).collect()),
        goal: Some(goal),
        share: Some(share),
        note: Some(input.hypothesis.trim().chars().take(1000).collect()),
        ..Default::default()
    };
    // staged first: the preview of the page then shows version B
    let index = app.agent.push(
        session,
        Staged::Experiment {
            id: test,
            request: Box::new(request),
        },
        None,
    )?;
    let changes = ChangesInput {
        content_id: input.content_id,
        locale: Some(locale),
        operations,
    };
    match stage_changes(app, session, changes).await {
        Ok(mut v) => {
            v["experiment"] = json!(test);
            v["note"] = json!(
                "Staged only. Once applied, the user publishes the page then starts the test; until then every visitor sees version A."
            );
            Ok(v)
        }
        Err(e) => {
            app.agent.remove_action(session, index)?;
            Err(e)
        }
    }
}

pub async fn stage_decision(
    app: &App,
    session: Uuid,
    input: ExperimentDecision,
) -> AppResult<Value> {
    let (_, access) = session_access(app, session).await?;
    access.require(Scope::ContentPublish)?;
    let test = crate::experiments::get(app, &access, input.experiment_id).await?;
    if test.status == "ended" {
        return Err(AppError::conflict("this test is finished"));
    }
    if input.share.is_none() && input.action.is_none() {
        return Err(issues("empty", "/", "give a share, an action, or both"));
    }
    if input.share.is_some_and(|s| !(1..=99).contains(&s)) {
        return Err(issues(
            "invalid_share",
            "/share",
            "share is the percentage of visitors who see B, 1 to 99",
        ));
    }
    let valid = match input.action.as_deref() {
        None | Some("start" | "pause") => input.winner.is_none(),
        Some("finish") => {
            test.started_at.is_some() && matches!(input.winner.as_deref(), Some("a" | "b"))
        }
        _ => false,
    };
    if !valid {
        return Err(issues(
            "invalid_action",
            "/action",
            "action is start, pause, or finish with winner a or b",
        ));
    }
    let request = SaveExperimentRequest {
        name: Some(test.name.clone()),
        share: input.share,
        action: input.action,
        winner: input.winner,
        note: Some(input.reason.trim().chars().take(1000).collect()),
        ..Default::default()
    };
    let index = app.agent.push(
        session,
        Staged::Experiment {
            id: test.id,
            request: Box::new(request),
        },
        None,
    )?;
    Ok(json!({
        "staged": true, "action": index + 1, "experiment": test.name, "verdict": test.verdict,
        "note": "Staged only. It changes what visitors see as soon as the user applies the plan: say so.",
    }))
}

/// Tests whose version B was just proposed: the preview shows it.
pub(super) fn show_proposed(app: &App, session: Uuid, fields: &mut Map<String, Value>) {
    fn walk(v: &mut Value, tests: &[Uuid]) {
        if v["component"] == EXPERIMENT
            && let Some(id) = epiccms_domain::experiment::key_of(v)
            && tests.contains(&id)
        {
            v["experiment"] = json!({"id": id, "show": "b"});
        }
        match v {
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, tests)),
            Value::Object(o) => o.values_mut().for_each(|x| walk(x, tests)),
            _ => {}
        }
    }
    let tests: Vec<Uuid> = app
        .agent
        .staged(session)
        .iter()
        .filter_map(|a| match a {
            Staged::Experiment { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    if !tests.is_empty() {
        fields
            .values_mut()
            .filter(|v| v.is_array())
            .for_each(|v| walk(v, &tests));
    }
}
