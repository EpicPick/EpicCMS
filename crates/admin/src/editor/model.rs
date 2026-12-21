//! Editing model shared by the tree, the inspector and the preview.
//! Local edits reuse the domain operations (same rules as the server) and are pushed to
//! the preview immediately; saves are debounced and use optimistic concurrency.
use crate::api;
use crate::state::state;
use epiccms_domain::document::{SchemaLookup, validate_document};
use epiccms_domain::experiment::{self, EXPERIMENT};
use epiccms_domain::ops::{
    self, LatestSchemas, NewBlock, Operation, block_positions, find_block, reassign_ids,
};
use epiccms_domain::saved::{self, SHARED, SYNCED};
use epiccms_domain::schema::{ComponentSchema, FieldKind};
use epiccms_domain::style::BlockStyle;
use epiccms_shared_contracts::preview::{Envelope, MessageType};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use uuid::Uuid;

pub const AUTOSAVE_MS: u32 = 900;
/// Typing in the same field within this delay is undone in one step.
const TYPING_MS: f64 = 1500.0;
const HISTORY: usize = 100;

/// Where blocks are inserted: parent block (None: the page), field, position (None: end).
pub type Target = (Option<Uuid>, String, Option<usize>);

/// Undo and redo stacks of the current editing session.
#[derive(Default)]
struct History {
    undo: Vec<Document>,
    redo: Vec<Document>,
    typing: Option<(Option<Uuid>, String, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SaveStatus {
    Saved,
    Dirty,
    Saving,
    Error(String),
    Conflict(Option<i32>),
}

#[derive(Debug, Clone, Default)]
pub struct ClientRegistry {
    pub all: HashMap<(String, i32), ComponentSchema>,
    pub latest: HashMap<String, i32>,
}

impl SchemaLookup for ClientRegistry {
    fn get(&self, key: &str, version: i32) -> Option<&ComponentSchema> {
        self.all.get(&(key.to_string(), version))
    }
}

impl LatestSchemas for ClientRegistry {
    fn latest(&self, key: &str) -> Option<&ComponentSchema> {
        self.latest
            .get(key)
            .and_then(|v| self.all.get(&(key.to_string(), *v)))
    }
}

/// Live link to the preview iframe.
#[derive(Clone, Default)]
pub struct PreviewLink {
    pub session: Option<PreviewSessionDto>,
    pub origin: Option<String>,
    pub ready: bool,
    pub incremental: bool,
    /// The site's bridge supports drag and drop and texts in place.
    pub editing: bool,
}

#[derive(Clone, Copy)]
pub struct Model {
    pub campaign: Option<Uuid>,
    pub campaigns: RwSignal<Vec<CampaignDto>>,
    pub live_blocks: RwSignal<Option<SiteBlocks>>,
    pub space: StoredValue<SpaceDto>,
    pub content_id: Uuid,
    pub locale: RwSignal<String>,
    pub meta: RwSignal<Option<ContentDto>>,
    pub workflow: RwSignal<Workflow>,
    pub assistant: RwSignal<AssistantStatusDto>,
    pub doc: RwSignal<Option<Document>>,
    pub version: RwSignal<i32>,
    pub status: RwSignal<SaveStatus>,
    pub selected: RwSignal<Option<Uuid>>,
    pub viewport: RwSignal<String>,
    pub screen_styles: RwSignal<bool>,
    pub registry: RwSignal<ClientRegistry>,
    pub components: RwSignal<Vec<ComponentDto>>,
    pub reload_key: RwSignal<u32>,
    pub preview: StoredValue<PreviewLink>,
    pub iframe: NodeRef<leptos::html::Iframe>,
    pub last_render_ms: RwSignal<Option<f64>>,
    pub rejected_messages: RwSignal<u32>,
    timer: StoredValue<Option<gloo_timers::callback::Timeout>, LocalStorage>,
    edit_started: StoredValue<f64>,
    history: StoredValue<History>,
    /// (undo available, redo available)
    pub steps: RwSignal<(bool, bool)>,
    pub saved: RwSignal<Vec<SavedBlockDto>>,
    /// Sources used by the last saved draft (their page counts change with it).
    sources: StoredValue<Vec<Uuid>>,
    /// Blocks dragged from the library, inserted where the page says they were dropped.
    pub library_drag: StoredValue<Vec<Value>>,
    pub dragging: RwSignal<bool>,
    pub experiments: RwSignal<Vec<ExperimentDto>>,
    /// Variant of the A/B tests shown by the preview.
    pub test_view: RwSignal<char>,
    /// Rich texts written in the page: the inspector must show them again.
    pub rich_edits: RwSignal<u32>,
    pub add_target: RwSignal<Option<Target>>,
    pub confirm_delete: RwSignal<Option<Uuid>>,
    /// Blocks to save for reuse: one block, or every section of the page (None).
    pub save_target: RwSignal<Option<Option<Uuid>>>,
}

impl Model {
    pub fn new(space: SpaceDto, content_id: Uuid, locale: String, campaign: Option<Uuid>) -> Self {
        Self {
            live_blocks: RwSignal::new(None),
            space: StoredValue::new(space),
            content_id,
            campaign,
            campaigns: RwSignal::new(vec![]),
            locale: RwSignal::new(locale),
            meta: RwSignal::new(None),
            workflow: RwSignal::new(Workflow::default()),
            assistant: RwSignal::new(AssistantStatusDto::default()),
            doc: RwSignal::new(None),
            version: RwSignal::new(0),
            status: RwSignal::new(SaveStatus::Saved),
            selected: RwSignal::new(None),
            viewport: RwSignal::new("desktop".into()),
            screen_styles: RwSignal::new(false),
            registry: RwSignal::new(ClientRegistry::default()),
            components: RwSignal::new(vec![]),
            reload_key: RwSignal::new(0),
            preview: StoredValue::new(PreviewLink::default()),
            iframe: NodeRef::new(),
            last_render_ms: RwSignal::new(None),
            rejected_messages: RwSignal::new(0),
            timer: StoredValue::new_local(None),
            edit_started: StoredValue::new(0.0),
            history: StoredValue::new(History::default()),
            steps: RwSignal::new((false, false)),
            saved: RwSignal::new(vec![]),
            sources: StoredValue::new(vec![]),
            library_drag: StoredValue::new(vec![]),
            dragging: RwSignal::new(false),
            experiments: RwSignal::new(vec![]),
            test_view: RwSignal::new('a'),
            rich_edits: RwSignal::new(0),
            add_target: RwSignal::new(None),
            confirm_delete: RwSignal::new(None),
            save_target: RwSignal::new(None),
        }
    }

    pub fn campaign_query(self, sep: char) -> String {
        self.campaign
            .map(|c| format!("{sep}campaignId={c}"))
            .unwrap_or_default()
    }

    pub fn slug(&self) -> String {
        self.space.with_value(|s| s.slug.clone())
    }

    pub fn can(&self, scope: &str) -> bool {
        self.space
            .with_value(|s| s.scopes.iter().any(|x| x == scope))
    }

    pub fn supports(&self, key: &str, version: i32) -> bool {
        let matches = |b: &SiteBlocks| epiccms_domain::compatibility::supports(b, key, version);
        self.space
            .with_value(|s| s.site_blocks.as_ref().is_none_or(matches))
            && self
                .live_blocks
                .with_untracked(|live| live.as_ref().is_none_or(matches))
    }

    pub fn site_issues(&self) -> Vec<String> {
        let live = self.live_blocks.get();
        let saved = self.space.with_value(|s| s.site_blocks.clone());
        if live.is_none() && saved.is_none() {
            return vec![];
        }
        self.doc.with(|d| {
            let Some(d) = d else {
                return vec![];
            };
            let refs = self.registry.with(|reg| validate_document(d, reg).1);
            let mut messages = vec![];
            for site in [saved, live].into_iter().flatten() {
                for issue in epiccms_domain::compatibility::issues(&site, &d.component, &refs) {
                    if !messages.contains(&issue.message) {
                        messages.push(issue.message);
                    }
                }
            }
            messages
        })
    }

    pub fn validated(&self) -> bool {
        if !self.site_issues().is_empty() {
            return false;
        }
        self.meta.with(|m| {
            m.as_ref().is_some_and(|c| {
                c.locale == self.locale.get()
                    && (self.workflow.with(|w| w.steps.is_empty()) || c.workflow_state == "ready")
            })
        })
    }

    /// Loads content, schemas (every version used by the document) and resets the model.
    pub async fn load(self) -> Result<(), api::ApiError> {
        let slug = self.slug();
        let locale = self.locale.get_untracked();
        let workflow: Workflow = api::get(&format!("spaces/{slug}/workflow")).await?;
        // The assistant is optional: an error simply leaves it disabled.
        let assistant: AssistantStatusDto = api::get(&format!("spaces/{slug}/assistant"))
            .await
            .unwrap_or_default();
        // Set before the content: a missing translation can still be proposed.
        self.assistant.set(if self.campaign.is_some() {
            Default::default()
        } else {
            assistant
        });
        if let Ok(data) = api::get::<CampaignsDto>(&format!("spaces/{slug}/campaigns")).await {
            self.campaigns.set(
                data.campaigns
                    .into_iter()
                    .filter(|c| {
                        matches!(c.status.as_str(), "draft" | "failed")
                            && c.items
                                .iter()
                                .any(|i| i.content_id == self.content_id && i.locale == locale)
                    })
                    .collect(),
            );
        }
        let content: ContentDto = api::get(&format!(
            "spaces/{slug}/contents/{}?locale={}{}",
            self.content_id,
            api::enc(&locale),
            self.campaign_query('&')
        ))
        .await?;
        let comps: Vec<ComponentDto> = api::get(&format!("spaces/{slug}/components")).await?;
        let saved = self.fetch_saved(&locale).await;
        if !experiment::keys(&content.document.fields).is_empty() {
            let tests = api::get(&format!("spaces/{slug}/experiments"))
                .await
                .unwrap_or_default();
            self.experiments.set(tests);
        }
        let mut reg = ClientRegistry::default();
        for c in &comps {
            reg.latest.insert(c.key.clone(), c.latest_version);
            reg.all
                .insert((c.key.clone(), c.latest_version), c.schema.clone());
        }
        let mut used: Vec<(String, i32)> = vec![(
            content.document.component.clone(),
            content.document.schema_version,
        )];
        used.extend(
            block_positions(&content.document)
                .into_iter()
                .filter_map(|p| {
                    find_block(&content.document.fields, p.id).and_then(|b| {
                        Some((
                            p.component.clone(),
                            b.get("schemaVersion")?.as_i64()? as i32,
                        ))
                    })
                }),
        );
        fn versions(v: &Value, out: &mut Vec<(String, i32)>) {
            if let (Some(key), Some(version)) = (
                v.get("component").and_then(Value::as_str),
                v.get("schemaVersion").and_then(Value::as_i64),
            ) {
                out.push((key.to_string(), version as i32));
            }
            match v {
                Value::Array(a) => a.iter().for_each(|x| versions(x, out)),
                Value::Object(o) => o.values().for_each(|x| versions(x, out)),
                _ => {}
            }
        }
        for b in saved.iter().flat_map(|s| &s.blocks) {
            versions(b, &mut used);
        }
        for (key, v) in used {
            if reg.all.contains_key(&(key.clone(), v)) {
                continue;
            }
            if let Ok(versions) = api::get::<Vec<ComponentVersionDto>>(&format!(
                "spaces/{slug}/components/{}/versions",
                api::enc(&key)
            ))
            .await
            {
                for ver in versions {
                    reg.all.insert((key.clone(), ver.version), ver.schema);
                }
            }
        }
        if self.locale.get_untracked() != locale {
            return Ok(());
        }
        self.workflow.set(workflow);
        self.registry.set(reg);
        self.components.set(comps);
        self.saved.set(saved);
        self.sources
            .set_value(saved::sources(&content.document.fields));
        self.clear_history();
        self.version.set(content.version);
        self.doc.set(Some(content.document.clone()));
        self.meta.set(Some(content));
        self.status.set(SaveStatus::Saved);
        self.reload_key.update(|k| *k += 1);
        Ok(())
    }

    async fn fetch_saved(&self, locale: &str) -> Vec<SavedBlockDto> {
        // optional: without it the editor still works, only the library is shorter
        api::get(&format!(
            "spaces/{}/saved-blocks?locale={}",
            self.slug(),
            api::enc(locale)
        ))
        .await
        .unwrap_or_default()
    }

    /// Loads components added since the editor was opened.
    pub async fn learn_components(self) {
        let url = format!("spaces/{}/components", self.slug());
        if let Ok(comps) = api::get::<Vec<ComponentDto>>(&url).await {
            self.registry.update(|r| {
                for c in &comps {
                    r.latest.insert(c.key.clone(), c.latest_version);
                    r.all
                        .insert((c.key.clone(), c.latest_version), c.schema.clone());
                }
            });
            self.components.set(comps);
        }
    }

    pub async fn refresh_saved(self) {
        let locale = self.locale.get_untracked();
        let saved = self.fetch_saved(&locale).await;
        self.saved.set(saved);
    }

    pub fn schema_of(&self, key: &str, version: i32) -> Option<ComponentSchema> {
        self.registry
            .with_untracked(|r| r.get(key, version).cloned())
    }

    pub fn component_name(&self, key: &str) -> String {
        self.components
            .with_untracked(|cs| cs.iter().find(|c| c.key == key).map(|c| c.name.clone()))
            .unwrap_or_else(|| key.to_string())
    }

    pub fn block(&self, id: Uuid) -> Option<Value> {
        self.doc
            .with(|d| d.as_ref().and_then(|d| find_block(&d.fields, id).cloned()))
    }

    /// (component key, schema version) of a block or of the root.
    pub fn component_of(&self, id: Option<Uuid>) -> Option<(String, i32)> {
        match id {
            None => self
                .doc
                .with(|d| d.as_ref().map(|d| (d.component.clone(), d.schema_version))),
            Some(id) => self.block(id).and_then(|b| {
                Some((
                    b.get("component")?.as_str()?.to_string(),
                    b.get("schemaVersion")?.as_i64()? as i32,
                ))
            }),
        }
    }

    pub fn fields_of(&self, id: Option<Uuid>) -> Map<String, Value> {
        match id {
            None => self
                .doc
                .with(|d| d.as_ref().map(|d| d.fields.clone()).unwrap_or_default()),
            Some(id) => self
                .block(id)
                .and_then(|b| b.get("fields").and_then(Value::as_object).cloned())
                .unwrap_or_default(),
        }
    }

    /// Short label of a block for the tree (preview field or first text field).
    pub fn block_label(&self, b: &Value) -> String {
        if let Some(source) = saved::source_of(b) {
            return self
                .source(source)
                .map(|s| s.name)
                .unwrap_or_else(|| "Bloc introuvable".into());
        }
        let key = b.get("component").and_then(Value::as_str).unwrap_or("");
        let version = b.get("schemaVersion").and_then(Value::as_i64).unwrap_or(1) as i32;
        let fields = b.get("fields").and_then(Value::as_object);
        let schema = self.schema_of(key, version);
        let pf = schema.as_ref().and_then(|s| {
            s.preview_field.clone().or_else(|| {
                s.fields
                    .iter()
                    .find(|f| matches!(f.kind, FieldKind::Text { .. }))
                    .map(|f| f.key.clone())
            })
        });
        pf.and_then(|k| {
            fields
                .and_then(|f| f.get(&k))
                // a product shows the label saved when it was picked
                .and_then(|v| {
                    v.as_str()
                        .or_else(|| v.get("label").and_then(Value::as_str))
                })
                .map(str::to_string)
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_default()
    }

    /// Position of a block: (parent id, field, index, sibling count).
    pub fn position(&self, id: Uuid) -> Option<(Option<Uuid>, String, usize, usize)> {
        self.doc.with_untracked(|d| {
            let d = d.as_ref()?;
            let pos = block_positions(d);
            let me = pos.iter().find(|p| p.id == id)?;
            let siblings = pos
                .iter()
                .filter(|p| p.parent_id == me.parent_id && p.field == me.field)
                .count();
            Some((me.parent_id, me.field.clone(), me.index, siblings))
        })
    }

    /// JSON pointer of a block's fields (for mapping validation issues).
    pub fn pointer(&self, id: Option<Uuid>) -> String {
        fn walk(v: &Value, id: Uuid, path: String) -> Option<String> {
            match v {
                Value::Object(o) => {
                    if o.get("id").and_then(Value::as_str) == Some(&id.to_string())
                        && o.contains_key("component")
                    {
                        return Some(format!("{path}/fields"));
                    }
                    o.iter()
                        .find_map(|(k, x)| walk(x, id, format!("{path}/{k}")))
                }
                Value::Array(a) => a
                    .iter()
                    .enumerate()
                    .find_map(|(i, x)| walk(x, id, format!("{path}/{i}"))),
                _ => None,
            }
        }
        match id {
            None => "/fields".into(),
            Some(id) => self
                .doc
                .with(|d| {
                    d.as_ref()
                        .and_then(|d| walk(&Value::Object(d.fields.clone()), id, "/fields".into()))
                })
                .unwrap_or_default(),
        }
    }

    pub fn issues(&self) -> Vec<ValidationIssue> {
        let reg = self.registry.get();
        self.doc.with(|d| {
            d.as_ref()
                .map(|d| validate_document(d, &reg).0)
                .unwrap_or_default()
        })
    }

    /// Applies structured operations locally (validated by the domain), then preview + autosave.
    pub fn apply(&self, ops_list: Vec<Operation>) -> Option<Vec<Uuid>> {
        let reg = self.registry.get_untracked();
        let current = self.doc.get_untracked()?;
        match ops::apply(&current, &ops_list, &reg) {
            Ok((next, outcome)) => {
                if next == current {
                    return Some(outcome.created_blocks);
                }
                let typing = match ops_list.as_slice() {
                    [
                        Operation::SetField {
                            block_id, field, ..
                        },
                    ] => Some((*block_id, field.clone(), js_sys::Date::now())),
                    _ => None,
                };
                self.remember(current, typing);
                self.edit_started.set_value(js_sys::Date::now());
                self.doc.set(Some(next));
                self.mark_dirty();
                Some(outcome.created_blocks)
            }
            Err(e) => {
                state().error(e.message);
                None
            }
        }
    }

    fn remember(&self, doc: Document, typing: Option<(Option<Uuid>, String, f64)>) {
        self.history.update_value(|h| {
            let same = matches!((&h.typing, &typing), (Some(a), Some(b))
                if a.0 == b.0 && a.1 == b.1 && b.2 - a.2 < TYPING_MS);
            if !same || h.undo.is_empty() {
                h.undo.push(doc);
                if h.undo.len() > HISTORY {
                    h.undo.remove(0);
                }
            }
            h.typing = typing;
            h.redo.clear();
        });
        self.steps.set((true, false));
    }

    fn clear_history(&self) {
        self.history.set_value(History::default());
        self.steps.set((false, false));
    }

    pub fn undo(&self) {
        self.step(true);
    }

    pub fn redo(&self) {
        self.step(false);
    }

    fn step(&self, back: bool) {
        let Some(current) = self
            .doc
            .get_untracked()
            .filter(|_| self.can("content:write"))
        else {
            return;
        };
        let mut target = None;
        self.history.update_value(|h| {
            let (from, to) = if back {
                (&mut h.undo, &mut h.redo)
            } else {
                (&mut h.redo, &mut h.undo)
            };
            target = from.pop();
            if target.is_some() {
                to.push(current);
            }
            h.typing = None;
        });
        let Some(doc) = target else { return };
        self.steps.set(
            self.history
                .with_value(|h| (!h.undo.is_empty(), !h.redo.is_empty())),
        );
        self.doc.set(Some(doc));
        let selected = self
            .selected
            .get_untracked()
            .filter(|id| untrack(|| self.block(*id)).is_some());
        self.mark_dirty();
        self.select(selected, true);
        // the inspector's rich text editors hold their own copy
        self.reload_key.update(|k| *k += 1);
    }

    // ------------------------------------------------------------ reusable blocks

    /// Synchronised source, by content id.
    pub fn source(&self, id: Uuid) -> Option<SavedBlockDto> {
        self.saved.with(|l| {
            l.iter()
                .find(|s| s.mode == SavedMode::Synced && s.id == id)
                .cloned()
        })
    }

    /// Whether `blocks` may be placed in a blocks field. `moved`: already in the page.
    pub fn accepts(
        &self,
        parent: Option<Uuid>,
        field: &str,
        blocks: &[Value],
        moved: Option<Uuid>,
    ) -> bool {
        untrack(|| {
            let Some(schema) = self
                .component_of(parent)
                .and_then(|(key, version)| self.schema_of(&key, version))
            else {
                return false;
            };
            let Some(FieldKind::Blocks {
                allow, max_items, ..
            }) = schema.field(field).map(|f| f.kind.clone())
            else {
                return false;
            };
            let here = self
                .fields_of(parent)
                .get(field)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let stays = moved.is_some_and(|id| {
                here.iter()
                    .any(|b| b.get("id").and_then(Value::as_str) == Some(&id.to_string()))
            });
            if !stays && max_items.is_some_and(|m| here.len() + blocks.len() > m) {
                return false;
            }
            blocks.iter().all(|b| {
                let mut key = b
                    .get("component")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if key == SYNCED {
                    if parent.is_some() || schema.key == SHARED {
                        return false;
                    }
                    if let Some(k) =
                        saved::source_of(b)
                            .and_then(|id| self.source(id))
                            .and_then(|s| {
                                Some(s.blocks.first()?.get("component")?.as_str()?.to_string())
                            })
                    {
                        key = k;
                    }
                }
                if key == EXPERIMENT && (parent.is_some() || schema.key == SHARED) {
                    // tests are sections, and their results must not be mixed
                    return schema.key == SHARED && parent.is_none();
                }
                if schema.key == EXPERIMENT {
                    // a variant replaces the test in the page: the page must accept it
                    let page = self
                        .component_of(None)
                        .and_then(|(k, v)| self.schema_of(&k, v))
                        .into_iter()
                        .flat_map(|s| s.fields)
                        .find_map(|f| match f.kind {
                            FieldKind::Blocks { allow, .. } => Some(allow),
                            _ => None,
                        })
                        .unwrap_or_default();
                    return key != EXPERIMENT && (page.is_empty() || page.contains(&key));
                }
                allow.is_empty() || allow.contains(&key) || key == EXPERIMENT
            })
        })
    }

    /// Every blocks field of the page accepting `blocks`, for the page's drop lines.
    fn drop_lists(&self, blocks: &[Value], moved: Option<Uuid>) -> Vec<Value> {
        fn fields_in(schema: Option<ComponentSchema>) -> Vec<String> {
            schema
                .map(|s| s.fields)
                .unwrap_or_default()
                .into_iter()
                .filter(|f| matches!(f.kind, FieldKind::Blocks { .. }))
                .map(|f| f.key)
                .collect()
        }
        let mut out = vec![];
        let mut parents = vec![None];
        while let Some(parent) = parents.pop() {
            let Some((key, version)) = untrack(|| self.component_of(parent)) else {
                continue;
            };
            let values = untrack(|| self.fields_of(parent));
            for field in fields_in(self.schema_of(&key, version)) {
                let ids: Vec<Uuid> = values
                    .get(&field)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|b| Uuid::parse_str(b.get("id")?.as_str()?).ok())
                    .collect();
                // a block never goes inside itself
                parents.extend(
                    ids.iter()
                        .filter(|id| Some(**id) != moved)
                        .map(|id| Some(*id)),
                );
                if self.accepts(parent, &field, blocks, moved) {
                    out.push(json!({"parentId": parent, "field": field, "blocks": ids}));
                }
            }
        }
        out
    }

    /// Answers the page, which started to drag one of its blocks.
    pub fn drag_block(&self, id: Uuid) {
        if let Some(block) = untrack(|| self.block(id)).filter(|_| self.can("content:write")) {
            let lists = self.drop_lists(std::slice::from_ref(&block), Some(id));
            self.post(
                MessageType::DragTargets,
                json!({"blockId": id, "label": "", "lists": lists}),
            );
        }
    }

    /// Starts dragging library blocks over the page.
    pub fn drag_library(&self, label: &str, blocks: Vec<Value>) {
        let lists = self.drop_lists(&blocks, None);
        self.library_drag.set_value(blocks);
        self.post(
            MessageType::DragTargets,
            json!({"blockId": null, "label": label, "lists": lists}),
        );
    }

    /// The page reports a drop: applied only where the CMS allows it.
    pub fn dropped(&self, id: Option<Uuid>, parent: Option<Uuid>, field: String, index: usize) {
        if !self.can("content:write") {
            return;
        }
        match id {
            Some(id) => self.move_to(id, parent, field, index),
            None => {
                let blocks = self.library_drag.get_value();
                self.library_drag.set_value(vec![]);
                self.insert(blocks, (parent, field, Some(index)));
            }
        }
    }

    /// Moves a block before the current `index` of a list.
    pub fn move_to(&self, id: Uuid, parent: Option<Uuid>, field: String, mut index: usize) {
        let Some(block) = untrack(|| self.block(id)) else {
            return;
        };
        if parent.is_some_and(|p| p == id || find_in(&block, p)) {
            return;
        }
        if !self.accepts(parent, &field, std::slice::from_ref(&block), Some(id)) {
            let name =
                self.component_name(block.get("component").and_then(Value::as_str).unwrap_or(""));
            state().error(format!("Le bloc « {name} » ne peut pas être placé ici."));
            return;
        }
        if let Some((p, f, i, _)) = self.position(id)
            && p == parent
            && f == field
            && i < index
        {
            index -= 1;
        }
        self.apply(vec![Operation::MoveBlock {
            block_id: id,
            parent_id: parent,
            field,
            index: Some(index),
        }]);
        self.select(Some(id), true);
    }

    /// Default insertion point: after the selected block, else at the end of the page.
    pub fn insertion_point(&self) -> Option<Target> {
        if let Some((parent, field, index, _)) = self
            .selected
            .get_untracked()
            .and_then(|id| self.position(id))
        {
            return Some((parent, field, Some(index + 1)));
        }
        self.sections_field().map(|f| (None, f, None))
    }

    /// First blocks field of the page.
    pub fn sections_field(&self) -> Option<String> {
        untrack(|| self.component_of(None))
            .and_then(|(key, version)| self.schema_of(&key, version))?
            .fields
            .into_iter()
            .find(|f| matches!(f.kind, FieldKind::Blocks { .. }))
            .map(|f| f.key)
    }

    /// Inserts copies of `blocks` with fresh ids.
    pub fn insert(&self, blocks: Vec<Value>, (parent, field, index): Target) -> bool {
        if blocks.is_empty() {
            return false;
        }
        if !self.accepts(parent, &field, &blocks, None) {
            state().error("Ce bloc ne peut pas être ajouté à cet endroit.".to_string());
            return false;
        }
        let ops = blocks
            .into_iter()
            .enumerate()
            .filter_map(|(i, mut b)| {
                reassign_ids(&mut b);
                Some(Operation::AddBlock {
                    parent_id: parent,
                    field: field.clone(),
                    index: index.map(|n| n + i),
                    block: NewBlock {
                        component: b.get("component")?.as_str()?.to_string(),
                        schema_version: b
                            .get("schemaVersion")
                            .and_then(Value::as_i64)
                            .map(|v| v as i32),
                        style: style_of(&b),
                        fields: b
                            .get("fields")
                            .and_then(Value::as_object)
                            .cloned()
                            .unwrap_or_default(),
                        id: None,
                    },
                })
            })
            .collect();
        let created = self.apply(ops).unwrap_or_default();
        if let Some(id) = created.first() {
            self.select(Some(*id), true);
        }
        !created.is_empty()
    }

    /// Replaces a block by others at the same place, in one undoable step.
    pub fn replace(
        &self,
        id: Uuid,
        component: &str,
        version: Option<i32>,
        mut fields: Map<String, Value>,
        style: Option<BlockStyle>,
    ) {
        let Some((parent, field, index, _)) = self.position(id) else {
            return;
        };
        fields.values_mut().for_each(reassign_ids);
        let created = self.apply(vec![
            Operation::RemoveBlock { block_id: id },
            Operation::AddBlock {
                parent_id: parent,
                field,
                index: Some(index),
                block: NewBlock {
                    component: component.to_string(),
                    schema_version: version,
                    fields,
                    id: None,
                    style,
                },
            },
        ]);
        if let Some(new) = created.and_then(|c| c.first().copied()) {
            self.select(Some(new), true);
        }
    }

    /// Blocks inserted by a library entry.
    pub fn library_blocks(&self, s: &SavedBlockDto) -> Vec<Value> {
        if s.mode != SavedMode::Synced {
            return s.blocks.clone();
        }
        let version = self
            .registry
            .with_untracked(|r| r.latest.get(SYNCED).copied())
            .unwrap_or(1);
        vec![
            json!({"id": Uuid::now_v7(), "component": SYNCED, "schemaVersion": version,
            "fields": saved::reference(s.id)}),
        ]
    }

    /// A plain text written in the page.
    pub fn text_edited(&self, id: Uuid, field: &str, value: &Value) {
        if !self.can("content:write") {
            return;
        }
        let kind = untrack(|| self.component_of(Some(id)))
            .and_then(|(key, version)| self.schema_of(&key, version))
            .and_then(|s| s.field(field).map(|f| f.kind.clone()));
        let value = match (kind, value) {
            (Some(FieldKind::Text { .. } | FieldKind::Textarea { .. }), Value::String(s)) => {
                if s.is_empty() { Value::Null } else { json!(s) }
            }
            (Some(FieldKind::Richtext { .. }), Value::Null) => Value::Null,
            (Some(FieldKind::Richtext { .. }), doc) => {
                let mut issues = vec![];
                epiccms_domain::richtext::validate(doc, "", None, &mut issues);
                if !issues.is_empty() {
                    return;
                }
                // the inspector's editor holds its own copy
                self.rich_edits.update(|n| *n += 1);
                doc.clone()
            }
            _ => return,
        };
        self.set_field(Some(id), field, value);
    }

    pub fn set_field(&self, block: Option<Uuid>, field: &str, value: Value) {
        self.apply(vec![Operation::SetField {
            block_id: block,
            field: field.to_string(),
            value,
        }]);
    }

    pub fn set_seo(&self, seo: Seo) {
        self.apply(vec![Operation::SetSeo { seo }]);
    }

    fn mark_dirty(&self) {
        if !matches!(self.status.get_untracked(), SaveStatus::Conflict(_)) {
            self.status.set(SaveStatus::Dirty);
        }
        self.push_preview(false);
        let me = *self;
        self.timer.update_value(|t| {
            *t = Some(gloo_timers::callback::Timeout::new(
                AUTOSAVE_MS,
                move || me.save(),
            ));
        });
    }

    /// Saves the current document as a new revision (expected version = current).
    pub fn save(&self) {
        let me = *self;
        if matches!(
            me.status.get_untracked(),
            SaveStatus::Saving | SaveStatus::Conflict(_) | SaveStatus::Saved
        ) {
            if me.status.get_untracked() == SaveStatus::Saving {
                // retry after the in-flight save
                me.timer.update_value(|t| {
                    *t = Some(gloo_timers::callback::Timeout::new(400, move || me.save()))
                });
            }
            return;
        }
        let Some(doc) = me.doc.get_untracked() else {
            return;
        };
        me.status.set(SaveStatus::Saving);
        let sent = doc.clone();
        let slug = me.slug();
        spawn_local(async move {
            let req = SaveRevisionRequest {
                locale: Some(me.locale.get_untracked()),
                expected_version: Some(me.version.get_untracked()),
                document: Some(sent.clone()),
                ..Default::default()
            };
            match api::post::<_, SaveRevisionResult>(
                &format!(
                    "spaces/{slug}/contents/{}/revisions{}",
                    me.content_id,
                    me.campaign_query('?')
                ),
                &req,
            )
            .await
            {
                Ok(res) => {
                    me.adopt_version(&res);
                    let sources = saved::sources(&sent.fields);
                    if me.sources.with_value(|s| *s != sources) {
                        me.sources.set_value(sources);
                        spawn_local(me.refresh_saved());
                    }
                    let still_same = me.doc.with_untracked(|d| d.as_ref() == Some(&sent));
                    if still_same {
                        me.status.set(SaveStatus::Saved);
                        me.push_preview(true);
                    } else {
                        me.status.set(SaveStatus::Dirty);
                        me.timer.update_value(|t| {
                            *t = Some(gloo_timers::callback::Timeout::new(200, move || me.save()))
                        });
                    }
                }
                Err(e) if e.is_conflict() => {
                    me.status.set(SaveStatus::Conflict(e.current_version()))
                }
                Err(e) => {
                    me.status.set(SaveStatus::Error(e.message()));
                    state().error(format!("Échec de la sauvegarde : {}", e.message()));
                }
            }
        });
    }

    /// Records the version of a revision saved on the server (status of the metadata).
    fn adopt_version(&self, res: &SaveRevisionResult) {
        self.version.set(res.version);
        self.meta.update(|m| {
            if let Some(m) = m {
                m.version = res.version;
                if res.changed {
                    m.workflow_state = "draft".into();
                }
                if m.published_version.is_some() {
                    m.state = if m.published_version == Some(res.version) {
                        "published".into()
                    } else {
                        "changed".into()
                    };
                }
            }
        });
    }

    /// Adopts a revision saved outside the local edit loop (e.g. an accepted assistant
    /// proposal): the server document becomes the local one, then preview and inspector
    /// are refreshed.
    pub fn adopt_saved(&self, res: SaveRevisionResult) {
        self.adopt_version(&res);
        if let Some(before) = self.doc.get_untracked().filter(|d| *d != res.document) {
            self.remember(before, None);
        }
        self.doc.set(Some(res.document));
        self.status.set(SaveStatus::Saved);
        self.reload_key.update(|k| *k += 1);
        self.push_preview(true);
    }

    /// Explicit user choice after a conflict: keep local changes on top of the server version.
    pub fn overwrite_after_conflict(&self) {
        if let SaveStatus::Conflict(Some(v)) = self.status.get_untracked() {
            self.version.set(v);
            self.status.set(SaveStatus::Dirty);
            self.save();
        }
    }

    // ------------------------------------------------------------ preview messaging

    pub fn post(&self, kind: MessageType, payload: Value) {
        let link = self.preview.get_value();
        let (Some(session), Some(origin)) = (link.session, link.origin) else {
            return;
        };
        let Some(frame) = self.iframe.get_untracked() else {
            return;
        };
        let Some(win) = frame.content_window() else {
            return;
        };
        let msg = Envelope::new(session.session_id.to_string(), kind, payload);
        if let Ok(js) = serde_wasm_value(&msg) {
            let _ = win.post_message(&js, &origin);
        }
    }

    pub fn send_init(&self) {
        let link = self.preview.get_value();
        let Some(session) = link.session else { return };
        let Some((doc, locked)) = self.outgoing() else {
            return;
        };
        let editing = self
            .can("content:write")
            .then(|| json!({"textFields": self.text_fields()}));
        let api_base = web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default();
        self.post(
            MessageType::EditorInit,
            json!({
                "token": session.token, "space": session.space, "contentId": self.content_id, "locale": self.locale.get_untracked(),
                "revision": self.version.get_untracked(), "apiBase": api_base, "document": doc, "selectedBlockId": self.selected.get_untracked(),
                "editing": editing, "locked": locked,
            }),
        );
    }

    /// Document as the page must show it: synchronised blocks replaced by their source,
    /// and field names in the texts still to be written. Returns the replaced blocks too.
    fn outgoing(&self) -> Option<(Document, Map<String, Value>)> {
        let mut doc = self.doc.get_untracked()?;
        let mut locked = Map::new();
        untrack(|| {
            for p in block_positions(&doc) {
                if p.component == SYNCED
                    && let Some(b) = find_block(&doc.fields, p.id)
                {
                    locked.insert(p.id.to_string(), json!(self.block_label(b)));
                }
            }
            saved::inline(&mut doc.fields, &|id| {
                self.source(id)?.blocks.first().cloned()
            });
        });
        self.registry
            .with_untracked(|r| saved::placeholders(&mut doc.fields, r));
        let show = self.test_view.get_untracked().to_string();
        for id in experiment::keys(&doc.fields) {
            show_variant_of(&mut doc.fields, id, &show);
        }
        Some((doc, locked))
    }

    /// Plain texts that can be written in the page, by component.
    fn text_fields(&self) -> Value {
        let mut out: HashMap<String, Map<String, Value>> = HashMap::new();
        self.registry.with_untracked(|r| {
            for s in r.all.values() {
                let fields = out.entry(s.key.clone()).or_default();
                for f in &s.fields {
                    let multiline = matches!(f.kind, FieldKind::Textarea { .. });
                    let rich = matches!(f.kind, FieldKind::Richtext { .. });
                    if rich || multiline || matches!(f.kind, FieldKind::Text { .. }) {
                        fields.insert(
                            f.key.clone(),
                            json!({"placeholder": saved::placeholder(f), "multiline": multiline, "rich": rich}),
                        );
                    }
                }
            }
        });
        json!(out)
    }

    pub fn push_preview(&self, saved: bool) {
        if !self.preview.with_value(|p| p.ready) {
            return;
        }
        if let Some((doc, locked)) = self.outgoing() {
            self.post(
                MessageType::ContentUpdated,
                json!({"document": doc, "revision": self.version.get_untracked(), "saved": saved, "locked": locked}),
            );
        }
    }

    /// Shows one variant of the tests of the page.
    pub fn show_variant(&self, which: char) {
        if self.test_view.get_untracked() != which {
            self.test_view.set(which);
            self.push_preview(false);
        }
    }

    /// Variant holding a block, when it belongs to an A/B test.
    fn variant_of(&self, id: Uuid) -> Option<char> {
        untrack(|| {
            let mut current = id;
            loop {
                let (parent, field, ..) = self.position(current)?;
                let parent = parent?;
                if self.component_of(Some(parent))?.0 == EXPERIMENT {
                    return field.chars().next();
                }
                current = parent;
            }
        })
    }

    /// Whether a block is itself a variant of a test.
    pub fn in_test(&self, id: Uuid) -> bool {
        self.position(id)
            .and_then(|(parent, ..)| untrack(|| self.component_of(Some(parent?))))
            .is_some_and(|(key, _)| key == EXPERIMENT)
    }

    pub fn keep_experiment(&self, e: ExperimentDto) {
        self.experiments.update(|l| {
            l.retain(|x| x.id != e.id);
            l.push(e);
        });
    }

    pub fn select(&self, id: Option<Uuid>, notify: bool) {
        if let Some(v) = id.and_then(|id| self.variant_of(id)) {
            self.show_variant(v);
        }
        self.selected.set(id);
        if notify {
            self.post(MessageType::SelectBlock, json!({"blockId": id}));
        }
    }

    pub fn note_render_complete(&self) {
        let start = self.edit_started.get_value();
        if start > 0.0 {
            self.last_render_ms.set(Some(js_sys::Date::now() - start));
            self.edit_started.set_value(0.0);
        }
    }
}

fn show_variant_of(fields: &mut Map<String, Value>, id: Uuid, show: &str) {
    fn walk(v: &mut Value, id: Uuid, show: &str) {
        if v.get("component").and_then(Value::as_str) == Some(EXPERIMENT)
            && experiment::key_of(v) == Some(id)
        {
            v["experiment"] = json!({ "id": id, "show": show });
        }
        match v {
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, id, show)),
            Value::Object(o) => o.values_mut().for_each(|x| walk(x, id, show)),
            _ => {}
        }
    }
    fields.values_mut().for_each(|v| walk(v, id, show));
}

pub fn style_of(block: &Value) -> Option<BlockStyle> {
    block
        .get("style")
        .and_then(|s| serde_json::from_value(s.clone()).ok())
}

fn find_in(block: &Value, id: Uuid) -> bool {
    block
        .get("fields")
        .and_then(Value::as_object)
        .is_some_and(|f| find_block(f, id).is_some())
}

/// Serialises a value to a plain JS object (structured-clone friendly).
pub fn serde_wasm_value<T: serde::Serialize>(v: &T) -> Result<wasm_bindgen::JsValue, ()> {
    let text = serde_json::to_string(v).map_err(|_| ())?;
    js_sys::JSON::parse(&text).map_err(|_| ())
}
