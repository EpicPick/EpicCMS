//! Offline Storyblok adapter. Analysis and commit use the same validated plan.
use super::*;
use crate::assets;
use epiccms_domain::{
    document::accepts_mime,
    ops::LatestSchemas,
    storyblok::{self, Converter},
    text::{normalize_locale, normalize_path},
};
use std::collections::BTreeSet;
mod remote;

pub enum Input {
    File(bytes::Bytes),
    Api(bytes::Bytes),
}

struct Source {
    components: Vec<Value>,
    stories: Vec<Value>,
    files: HashMap<String, Vec<u8>>,
}

fn array(mut value: Value, key: &str) -> AppResult<Vec<Value>> {
    if value.is_object() {
        value = value[key].take();
    }
    match value {
        Value::Array(values) => Ok(values),
        _ => Err(AppError::bad(format!("Tableau « {key} » attendu."))),
    }
}

fn parse(data: &[u8]) -> AppResult<Source> {
    if data.len() > MAX_IMPORT_BYTES {
        return Err(AppError::PayloadTooLarge("Archive trop volumineuse".into()));
    }
    let json = |bytes: &[u8]| -> AppResult<Value> {
        if bytes.len() > 16 * 1024 * 1024 {
            return Err(AppError::PayloadTooLarge("JSON limité à 16 Mio".into()));
        }
        serde_json::from_slice(bytes).map_err(|e| {
            AppError::bad(format!(
                "JSON invalide ligne {}, colonne {}",
                e.line(),
                e.column()
            ))
        })
    };
    let (components, stories, files) = if data.starts_with(b"PK") {
        let mut files = unpack(data)?;
        let mut read = |key: &str| -> AppResult<Vec<Value>> {
            let name = format!("{key}.json");
            let bytes = files
                .remove(&name)
                .ok_or_else(|| AppError::bad(format!("{name} absent du ZIP")))?;
            array(json(&bytes)?, key)
        };
        (read("components")?, read("stories")?, files)
    } else {
        let mut root = json(data)?;
        if !root.is_object() {
            return Err(AppError::bad("Objet JSON attendu."));
        }
        (
            array(root["components"].take(), "components")?,
            array(root["stories"].take(), "stories")?,
            HashMap::new(),
        )
    };
    if components.is_empty() || components.len() > 500 || stories.is_empty() || stories.len() > 5000
    {
        return Err(AppError::bad(
            "Fournir entre 1 et 500 composants et entre 1 et 5 000 entrées stories.",
        ));
    }
    Ok(Source {
        components,
        stories,
        files,
    })
}

#[derive(Default)]
struct Plan {
    changes: BTreeMap<(Uuid, String), Change>,
    report: StoryblokReport,
    converter: Converter,
    contents: BTreeMap<Uuid, ExportedContent>,
    folders: BTreeMap<String, Option<Uuid>>,
    ids: BTreeMap<Uuid, Uuid>,
    media: BTreeMap<String, (Uuid, Vec<u8>, String)>,
}

#[derive(Serialize)]
enum Change {
    Save { version: i32, revision: Uuid },
    Translate { from: String },
}

// For exports without a valid _uid, keep the current block identity at the
// same position when the component still matches.
fn align_blocks(next: &mut Value, old: &Value, generated: &BTreeSet<Uuid>) {
    match (next, old) {
        (Value::Array(a), Value::Array(b)) => {
            for (n, o) in a.iter_mut().zip(b) {
                align_blocks(n, o, generated)
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            if let Some(component) = a.get("component") {
                if Some(component) != b.get("component") {
                    return;
                }
                if a.get("id")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse::<Uuid>().ok())
                    .is_some_and(|id| generated.contains(&id))
                    && let Some(id) = b.get("id")
                {
                    a.insert("id".into(), id.clone());
                }
            }
            for (key, n) in a {
                if let Some(o) = b.get(key) {
                    align_blocks(n, o, generated)
                }
            }
        }
        _ => {}
    }
}

impl Plan {
    fn components(
        &mut self,
        components: &[Value],
        mapping: &BTreeMap<String, String>,
        reg: &mut schemas::Registry,
    ) {
        let mut targets = BTreeSet::new();
        for component in components {
            let Some(name) = component["name"].as_str().filter(|n| !n.is_empty()) else {
                self.report.errors.push("Composant sans nom".into());
                continue;
            };
            let target = mapping
                .get(name)
                .cloned()
                .unwrap_or_else(|| storyblok::key(name));
            if self
                .report
                .mapping
                .insert(name.into(), target.clone())
                .is_some()
                || !targets.insert(target.clone())
            {
                self.report
                    .errors
                    .push(format!("{name} : nom ou clé cible en double."));
                continue;
            }
            let schema = match storyblok::schema(component, &target, &mut self.converter.warnings) {
                Ok(s) => s,
                Err(e) => {
                    self.report.errors.push(e);
                    continue;
                }
            };
            for issue in schema.validate() {
                self.report
                    .errors
                    .push(format!("{name} {} : {}", issue.path, issue.message));
            }
            let actual = if let Some(current) = reg.latest(&target) {
                if current.kind != schema.kind
                    || schema.fields.iter().any(|field| {
                        !current.field(&field.key).is_some_and(|existing| {
                            existing.kind.type_name() == field.kind.type_name()
                        })
                    })
                {
                    self.report.errors.push(format!(
                        "{name} : schéma incompatible avec « {target} ». Choisissez une autre clé."
                    ));
                }
                current.clone()
            } else {
                self.report.new_components.push(target.clone());
                reg.latest.insert(target.clone(), 1);
                reg.all.insert((target, 1), schema.clone());
                schema
            };
            self.converter.schemas.insert(name.into(), actual);
        }
    }

    fn story(&mut self, story: &Value, access: &SpaceAccess) -> Result<(), String> {
        let raw = story["full_slug"]
            .as_str()
            .or_else(|| story["slug"].as_str())
            .ok_or("Slug absent")?;
        let path = normalize_path(raw).ok_or("Chemin invalide")?;
        if path.trim_matches('/') != raw.trim_matches('/') {
            self.converter
                .warnings
                .insert(format!("Chemin normalisé : {raw} → {path}"));
        }
        let folder = if story["is_folder"] == true {
            path.as_str()
        } else {
            path.rsplit_once('/').unwrap().0
        };
        let mut parent = String::new();
        for segment in folder.split('/').filter(|s| !s.is_empty()) {
            if segment.len() > 120 {
                return Err(format!("Dossier trop long : {segment}"));
            }
            parent.push('/');
            parent.push_str(segment);
            self.folders.insert(parent.clone(), None);
        }
        if story["is_folder"] == true {
            return Ok(());
        }
        let id = story["uuid"]
            .as_str()
            .and_then(|id| id.parse::<Uuid>().ok())
            .ok_or_else(|| format!("{path} : UUID de story absent ou invalide"))?;
        let name = story["name"].as_str().unwrap_or_default().trim();
        if name.is_empty() || name.chars().count() > 200 {
            return Err(format!("{path} : nom invalide"));
        }
        let locale = match story["lang"].as_str() {
            None | Some("" | "default") => access.space.default_locale.clone(),
            Some(raw) => {
                let tag =
                    normalize_locale(raw).ok_or_else(|| format!("{path} : langue invalide"))?;
                let matches: Vec<_> = access
                    .space
                    .locales
                    .iter()
                    .filter(|l| l.starts_with(&format!("{tag}-")))
                    .collect();
                if access.space.locales.contains(&tag) {
                    tag
                } else if let [only] = matches.as_slice() {
                    (*only).clone()
                } else {
                    return Err(format!(
                        "{path} : langue {tag} absente ou ambiguë dans cet espace"
                    ));
                }
            }
        };
        let draft = self
            .converter
            .document(&story["content"])
            .map_err(|e| format!("{path} : {e}"))?;
        let item = self.contents.entry(id).or_insert_with(|| ExportedContent {
            id,
            name: name.into(),
            content_type: draft.component.clone(),
            folder: (!folder.is_empty()).then(|| folder.into()),
            external_id: Some(format!("storyblok:{id}")),
            locales: vec![],
        });
        if item.content_type != draft.component || item.locales.iter().any(|l| l.locale == locale) {
            return Err(format!(
                "{path} : traduction en double ou type incompatible pour {id}"
            ));
        }
        item.locales.push(ExportedLocale {
            locale,
            path,
            draft,
            published: None,
            published_revision: None,
        });
        Ok(())
    }

    async fn media(
        &mut self,
        app: &App,
        access: &SpaceAccess,
        mut files: HashMap<String, Vec<u8>>,
    ) -> AppResult<()> {
        if !self.converter.assets.is_empty() {
            access.require(Scope::AssetsWrite)?;
        }
        for (source, id) in &self.converter.assets {
            let name = source
                .split(['?', '#'])
                .next()
                .unwrap_or_default()
                .rsplit('/')
                .next()
                .unwrap_or_default();
            let Ok(filename) = assets::sanitize_filename(name) else {
                self.report.errors.push("Nom de média invalide".into());
                continue;
            };
            let Some(data) = files.remove(&format!("assets/{filename}")) else {
                self.report.errors.push(format!(
                    "assets/{filename} manquant ou nom ambigu dans le ZIP."
                ));
                continue;
            };
            let info = match assets::inspect(&data, app.config.max_upload_bytes, None) {
                Ok(info) => info,
                Err(e) => {
                    self.report.errors.push(format!("{filename} : {e}"));
                    continue;
                }
            };
            let existing:Option<Uuid>=sqlx::query_scalar("SELECT id FROM assets WHERE space_id=$1 AND sha256=$2 AND filename=$3 AND status='ready' ORDER BY created_at LIMIT 1")
                .bind(access.id()).bind(info.sha256).bind(&filename).fetch_optional(&app.db).await?;
            if let Some(target) = existing {
                self.ids.insert(*id, target);
            }
            self.media.insert(filename, (*id, data, info.mime));
        }
        self.report.assets = self
            .media
            .values()
            .filter(|(id, _, _)| !self.ids.contains_key(id))
            .count();
        Ok(())
    }

    async fn check(
        &mut self,
        app: &App,
        access: &SpaceAccess,
        reg: &schemas::Registry,
        sync: bool,
    ) -> AppResult<()> {
        for folder in folder_repo::list(&app.db, access.id()).await? {
            if let Some(target) = self.folders.get_mut(&folder.path) {
                *target = Some(folder.id);
            }
        }
        self.report.folders = self.folders.values().filter(|id| id.is_none()).count();
        let mut paths = BTreeSet::new();
        let media: HashMap<_, _> = self
            .media
            .values()
            .map(|(id, _, mime)| (*id, mime))
            .collect();
        for c in self.contents.values() {
            let existing:Vec<(Uuid,String,bool)>=sqlx::query_as("SELECT i.id,d.key,i.archived_at IS NOT NULL FROM content_items i JOIN component_definitions d ON d.space_id=i.space_id AND d.id=i.content_type_id WHERE i.space_id=$1 AND i.external_id=$2 LIMIT 2")
                .bind(access.id()).bind(&c.external_id).fetch_all(&app.db).await?;
            if existing.len() > 1 || existing.first().is_some_and(|row| row.2) {
                self.report.errors.push(format!(
                    "{} : identifiant externe ambigu ou archivé.",
                    c.name
                ));
            } else if let Some((id, kind, _)) = existing.first() {
                if kind != &c.content_type {
                    self.report
                        .errors
                        .push(format!("{} : type déjà importé différent.", c.name));
                }
                self.ids.insert(c.id, *id);
            }
        }
        let types: HashMap<_, _> = self
            .contents
            .values()
            .map(|c| (c.id, c.content_type.clone()))
            .collect();
        for c in self.contents.values_mut() {
            let target = self.ids.get(&c.id).copied();
            let locales = if let Some(id) = target {
                if !sync {
                    self.report.skipped += 1;
                    continue;
                }
                content_repo::list_locales(&app.db, access.id(), id).await?
            } else {
                self.report.stories += 1;
                self.report.translations += c.locales.len() - 1;
                Vec::new()
            };
            let before = self.changes.len();
            for l in &mut c.locales {
                let mut new_path = true;
                if let Some(id) = target {
                    let label = format!("{} [{}]", l.path, l.locale);
                    let change = if let Some(loc) =
                        locales.iter().find(|row| row.locale == l.locale)
                    {
                        new_path = false;
                        if loc.path != l.path || loc.archived {
                            self.report
                                .protected
                                .push(format!("{label} : chemin différent ou traduction archivée"));
                            continue;
                        }
                        let rev = content_repo::find_revision(
                            &app.db,
                            access.id(),
                            loc.draft_revision_id,
                        )
                        .await?
                        .ok_or_else(|| AppError::not_found("revision"))?;
                        let baseline:Option<Uuid>=sqlx::query_scalar("SELECT storyblok_revision_id FROM content_locales WHERE space_id=$1 AND item_id=$2 AND locale=$3 AND draft_revision_id=$4")
                            .bind(access.id()).bind(id).bind(&l.locale).bind(loc.draft_revision_id).fetch_optional(&app.db).await?.ok_or_else(||AppError::conflict("Brouillon modifié pendant la simulation."))?;
                        let mut incoming = l.draft.to_value();
                        align_blocks(&mut incoming, &rev.content, &self.converter.generated_ids);
                        l.draft =
                            Document::from_value(incoming.clone()).map_err(AppError::Internal)?;
                        rewrite_ids(&mut incoming, &self.ids);
                        if incoming == rev.content {
                            if baseline == Some(loc.draft_revision_id) {
                                continue;
                            }
                            self.report.baselines.push(label);
                        } else if baseline != Some(loc.draft_revision_id) {
                            self.report.protected.push(format!(
                                "{label} : modification locale ou import antérieur sans référence"
                            ));
                            continue;
                        } else {
                            self.report.updates.push(label);
                        }
                        Change::Save {
                            version: loc.version,
                            revision: loc.draft_revision_id,
                        }
                    } else {
                        let from = locales
                            .first()
                            .ok_or_else(|| AppError::conflict("Contenu sans langue source."))?
                            .locale
                            .clone();
                        self.report.translations += 1;
                        Change::Translate { from }
                    };
                    self.changes.insert((c.id, l.locale.clone()), change);
                }
                if new_path {
                    let taken:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM content_locales WHERE space_id=$1 AND locale=$2 AND path=$3 AND NOT archived)")
                    .bind(access.id()).bind(&l.locale).bind(&l.path).fetch_one(&app.db).await?;
                    if taken || !paths.insert((&l.locale, &l.path)) {
                        self.report
                            .errors
                            .push(format!("{} [{}] : chemin déjà utilisé.", l.path, l.locale));
                    }
                }
                let (issues, refs) = validate_document(&l.draft, reg);
                for issue in issues {
                    let message = format!(
                        "{} [{}] {} : {}",
                        l.path, l.locale, issue.path, issue.message
                    );
                    if matches!(issue.code.as_str(), "required" | "too_few_items") {
                        self.converter.warnings.insert(message);
                    } else {
                        self.report.errors.push(message);
                    }
                }
                for a in refs.assets {
                    if let Some(mime) = media.get(&a.asset_id)
                        && !accepts_mime(&a.accept, mime)
                    {
                        self.report
                            .errors
                            .push(format!("{} : média incompatible avec {}", l.path, a.path));
                    }
                }
                for r in refs.contents {
                    if let Some(target) = types.get(&r.content_id)
                        && !r.allowed_types.is_empty()
                        && !r.allowed_types.contains(target)
                    {
                        self.report.errors.push(format!(
                            "{} : relation incompatible avec {}",
                            l.path, r.path
                        ));
                    }
                }
            }
            if target.is_some() && self.changes.len() == before {
                self.report.skipped += 1;
            }
        }
        for id in &self.converter.links {
            if !self.contents.contains_key(id) {
                self.report
                    .errors
                    .push(format!("Lien vers une story absente : {id}"));
            }
        }
        self.report.links = self.converter.links.len();
        self.report.warnings = std::mem::take(&mut self.converter.warnings)
            .into_iter()
            .collect();
        Ok(())
    }

    async fn apply(
        &mut self,
        app: &App,
        actor: &Actor,
        access: &SpaceAccess,
        reg: &schemas::Registry,
    ) -> AppResult<()> {
        for key in &self.report.new_components {
            let schema = reg.latest(key).expect("planned component").clone();
            schemas::create(
                app,
                actor,
                access,
                CreateComponentRequest {
                    schema,
                    organization: Default::default(),
                },
            )
            .await?;
        }
        for path in self.folders.keys().cloned().collect::<Vec<_>>() {
            if self.folders[&path].is_some() {
                continue;
            }
            let (parent, slug) = path.rsplit_once('/').unwrap();
            let dto = folders::create(
                app,
                actor,
                access,
                CreateFolderRequest {
                    name: slug.into(),
                    slug: Some(slug.into()),
                    parent_id: self.folders.get(parent).copied().flatten(),
                },
            )
            .await?;
            self.folders.insert(path, Some(dto.id));
        }
        for (filename, (id, data, mime)) in std::mem::take(&mut self.media) {
            if self.ids.contains_key(&id) {
                continue;
            }
            let ticket = assets::prepare(
                app,
                actor,
                access,
                PrepareUploadRequest {
                    filename,
                    mime: Some(mime),
                    size: Some(data.len() as i64),
                    folder_id: None,
                },
            )
            .await?;
            assets::upload(
                app,
                &access.space.slug,
                ticket.asset.id,
                &ticket.upload_token,
                data.into(),
            )
            .await?;
            let asset = assets::complete(app, actor, access, ticket.asset.id).await?;
            self.ids.insert(id, asset.id);
        }
        // Allocate every page first, so even cyclic links resolve. Remember the
        // version we created, never a later editor's version.
        let mut writes = Vec::new();
        for c in self.contents.values() {
            if let Some(&id) = self.ids.get(&c.id) {
                for l in &c.locales {
                    let Some(change) = self.changes.get(&(c.id, l.locale.clone())) else {
                        continue;
                    };
                    let version = match change {
                        Change::Save { version, .. } => *version,
                        Change::Translate { from } => {
                            contents::create_translation(
                                app,
                                actor,
                                access,
                                id,
                                CreateTranslationRequest {
                                    source_locale: from.clone(),
                                    target_locale: l.locale.clone(),
                                    path: Some(l.path.clone()),
                                    expected_source_version: None,
                                },
                            )
                            .await?
                            .version
                        }
                    };
                    writes.push((id, version, l));
                }
                continue;
            }
            let first = &c.locales[0];
            let page = contents::create(
                app,
                actor,
                access,
                CreateContentRequest {
                    content_type: c.content_type.clone(),
                    name: c.name.clone(),
                    locale: Some(first.locale.clone()),
                    path: Some(first.path.clone()),
                    external_id: c.external_id.clone(),
                    folder_id: c.folder.as_ref().and_then(|path| self.folders[path]),
                    ..Default::default()
                },
            )
            .await?;
            self.ids.insert(c.id, page.id);
            writes.push((page.id, page.version, first));
            for l in &c.locales[1..] {
                let translation = contents::create_translation(
                    app,
                    actor,
                    access,
                    page.id,
                    CreateTranslationRequest {
                        source_locale: first.locale.clone(),
                        target_locale: l.locale.clone(),
                        path: Some(l.path.clone()),
                        expected_source_version: None,
                    },
                )
                .await?;
                writes.push((page.id, translation.version, l));
            }
        }
        for (id, version, l) in writes {
            let mut value = l.draft.to_value();
            rewrite_ids(&mut value, &self.ids);
            contents::save_storyblok_revision(
                app,
                actor,
                access,
                id,
                SaveRevisionRequest {
                    locale: Some(l.locale.clone()),
                    expected_version: Some(version),
                    document: Some(Document::from_value(value).map_err(AppError::Internal)?),
                    message: Some("Import Storyblok".into()),
                    ..Default::default()
                },
            )
            .await?;
        }
        audit::record(&app.db,actor,Some(access.id()),"space.imported",Some(("space",access.id())),
            json!({"format":"storyblok","created":self.report.stories,"skipped":self.report.skipped,"updates":self.report.updates.len(),"protected":self.report.protected.len()})).await?;
        self.report.applied = true;
        Ok(())
    }
}

pub async fn import(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    input: Input,
    mapping: BTreeMap<String, String>,
    sync: bool,
    confirm: Option<&str>,
) -> AppResult<StoryblokReport> {
    for scope in [
        Scope::ImportWrite,
        Scope::SchemasWrite,
        Scope::ContentRead,
        Scope::ContentWrite,
    ] {
        access.require(scope)?;
    }
    let (mut source, hash, client) = match input {
        Input::File(data) => {
            tokio::task::spawn_blocking(move || parse(&data).map(|s| (s, sha256_hex(&data), None)))
                .await
                .map_err(|_| AppError::bad("Archive illisible"))??
        }
        Input::Api(data) => {
            let (source, hash, client) = remote::load(&data).await?;
            (source, hash, Some(client))
        }
    };
    let mut reg = schemas::registry(&app.db, access.id()).await?;
    let mut plan = Plan::default();
    plan.components(&source.components, &mapping, &mut reg);
    for story in &source.stories {
        if let Err(e) = plan.story(story, access) {
            plan.report.errors.push(e);
        }
    }
    let mut media_hashes = BTreeMap::new();
    let remote_blocked = client.is_some() && !plan.report.errors.is_empty();
    if let Some(mut client) = client
        && !plan.converter.assets.is_empty()
        && plan.report.errors.is_empty()
    {
        access.require(Scope::AssetsWrite)?;
        for url in plan.converter.assets.keys() {
            let (filename, data) = client
                .download(url, app.config.max_upload_bytes as usize)
                .await?;
            media_hashes.insert(filename.clone(), sha256_hex(&data));
            if source
                .files
                .insert(format!("assets/{filename}"), data)
                .is_some()
            {
                return Err(AppError::bad(
                    "Deux médias portent le même nom. Renommez-les à la source.",
                ));
            }
        }
    }
    if !remote_blocked {
        plan.media(app, access, source.files).await?;
    }
    plan.check(app, access, &reg, sync).await?;
    let fingerprint = epiccms_domain::hash::json_sha256(&json!([
        access.id(),
        hash,
        media_hashes,
        sync,
        plan.changes.iter().collect::<Vec<_>>(),
        plan.contents
            .keys()
            .map(|id| plan.ids.get(id))
            .collect::<Vec<_>>(),
        plan.report,
        plan.converter.schemas
    ]));
    let actionable =
        plan.report.errors.is_empty() && (plan.report.stories > 0 || !plan.changes.is_empty());
    if let Some(token) = confirm {
        if !actionable || token != fingerprint {
            return Err(AppError::conflict(
                "Import modifié ou bloqué. Relancez la simulation.",
            ));
        }
        plan.apply(app, actor, access, &reg).await?;
    } else if actionable {
        plan.report.confirmation = Some(fingerprint);
    }
    Ok(plan.report)
}
