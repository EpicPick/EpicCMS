//! Editing model shared by the tree, the inspector and the preview.
//! Local edits reuse the domain operations (same rules as the server) and are pushed to
//! the preview immediately; saves are debounced and use optimistic concurrency.
use crate::api;
use crate::state::state;
use epiccms_domain::document::{SchemaLookup, validate_document};
use epiccms_domain::ops::{self, LatestSchemas, Operation, block_positions, find_block};
use epiccms_domain::schema::{ComponentSchema, FieldKind};
use epiccms_shared_contracts::preview::{Envelope, MessageType};
use epiccms_shared_contracts::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use uuid::Uuid;

pub const AUTOSAVE_MS: u32 = 900;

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
}

#[derive(Clone, Copy)]
pub struct Model {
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
    pub registry: RwSignal<ClientRegistry>,
    pub components: RwSignal<Vec<ComponentDto>>,
    pub reload_key: RwSignal<u32>,
    pub preview: StoredValue<PreviewLink>,
    pub iframe: NodeRef<leptos::html::Iframe>,
    pub last_render_ms: RwSignal<Option<f64>>,
    pub rejected_messages: RwSignal<u32>,
    timer: StoredValue<Option<gloo_timers::callback::Timeout>, LocalStorage>,
    edit_started: StoredValue<f64>,
}

impl Model {
    pub fn new(space: SpaceDto, content_id: Uuid, locale: String) -> Self {
        Self {
            live_blocks: RwSignal::new(None),
            space: StoredValue::new(space),
            content_id,
            locale: RwSignal::new(locale),
            meta: RwSignal::new(None),
            workflow: RwSignal::new(Workflow::default()),
            assistant: RwSignal::new(AssistantStatusDto::default()),
            doc: RwSignal::new(None),
            version: RwSignal::new(0),
            status: RwSignal::new(SaveStatus::Saved),
            selected: RwSignal::new(None),
            registry: RwSignal::new(ClientRegistry::default()),
            components: RwSignal::new(vec![]),
            reload_key: RwSignal::new(0),
            preview: StoredValue::new(PreviewLink::default()),
            iframe: NodeRef::new(),
            last_render_ms: RwSignal::new(None),
            rejected_messages: RwSignal::new(0),
            timer: StoredValue::new_local(None),
            edit_started: StoredValue::new(0.0),
        }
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
        self.assistant.set(assistant);
        let content: ContentDto = api::get(&format!(
            "spaces/{slug}/contents/{}?locale={}",
            self.content_id,
            api::enc(&locale)
        ))
        .await?;
        let comps: Vec<ComponentDto> = api::get(&format!("spaces/{slug}/components")).await?;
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
        self.version.set(content.version);
        self.doc.set(Some(content.document.clone()));
        self.meta.set(Some(content));
        self.status.set(SaveStatus::Saved);
        self.reload_key.update(|k| *k += 1);
        Ok(())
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
                &format!("spaces/{slug}/contents/{}/revisions", me.content_id),
                &req,
            )
            .await
            {
                Ok(res) => {
                    me.adopt_version(&res);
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
        let Some(doc) = self.doc.get_untracked() else {
            return;
        };
        let api_base = web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default();
        self.post(
            MessageType::EditorInit,
            json!({
                "token": session.token, "space": session.space, "contentId": self.content_id, "locale": self.locale.get_untracked(),
                "revision": self.version.get_untracked(), "apiBase": api_base, "document": doc, "selectedBlockId": self.selected.get_untracked(),
            }),
        );
    }

    pub fn push_preview(&self, saved: bool) {
        if !self.preview.with_value(|p| p.ready) {
            return;
        }
        if let Some(doc) = self.doc.get_untracked() {
            self.post(
                MessageType::ContentUpdated,
                json!({"document": doc, "revision": self.version.get_untracked(), "saved": saved}),
            );
        }
    }

    pub fn select(&self, id: Option<Uuid>, notify: bool) {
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

/// Serialises a value to a plain JS object (structured-clone friendly).
pub fn serde_wasm_value<T: serde::Serialize>(v: &T) -> Result<wasm_bindgen::JsValue, ()> {
    let text = serde_json::to_string(v).map_err(|_| ())?;
    js_sys::JSON::parse(&text).map_err(|_| ())
}
