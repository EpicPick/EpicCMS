//! Live view of Epic's work: what it does, proposes and looks at, while it works.
//!
//! The admin opens a stream (Server-Sent Events) with an id it generates, then sends
//! its chat request with the same id. Events are pushed as they happen: tool steps,
//! each staged site proposal, each review screenshot, then `done`. A stream belongs to
//! the user who opened it; nothing is stored, and events sent with nobody listening
//! are simply lost.
use super::*;
use tokio::sync::broadcast;

const CAPACITY: usize = 64;
const STREAM_TTL_MINUTES: i64 = 20;

struct Stream {
    user: Uuid,
    tx: broadcast::Sender<Value>,
    expires_at: OffsetDateTime,
}

#[derive(Default)]
pub struct Live {
    inner: Mutex<HashMap<Uuid, Stream>>,
}

impl Live {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, Stream>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The stream `id` of `user`, created if needed. Another user's id is unknown.
    fn get_or_create(&self, user: Uuid, id: Uuid) -> AppResult<broadcast::Sender<Value>> {
        let now = OffsetDateTime::now_utc();
        let mut map = self.lock();
        map.retain(|_, s| s.expires_at > now || s.tx.receiver_count() > 0);
        let s = map.entry(id).or_insert_with(|| Stream {
            user,
            tx: broadcast::channel(CAPACITY).0,
            expires_at: now + Duration::minutes(STREAM_TTL_MINUTES),
        });
        if s.user != user {
            return Err(AppError::not_found("assistant stream"));
        }
        Ok(s.tx.clone())
    }

    /// Subscribes the signed-in user to their stream `id`.
    pub fn subscribe(&self, actor: &Actor, id: Uuid) -> AppResult<broadcast::Receiver<Value>> {
        let user = actor
            .user_id
            .ok_or_else(|| AppError::forbidden("Epic is reserved to signed-in users"))?;
        Ok(self.get_or_create(user, id)?.subscribe())
    }

    fn send(&self, id: Uuid, event: Value) {
        if let Some(s) = self.lock().get(&id) {
            let _ = s.tx.send(event);
        }
    }
}

impl Sessions {
    /// Binds a chat session to the user's live stream.
    pub(crate) fn attach_stream(&self, session: Uuid, actor: &Actor, id: Uuid) -> AppResult<()> {
        let user = actor
            .user_id
            .ok_or_else(|| AppError::forbidden("Epic is reserved to signed-in users"))?;
        self.live.get_or_create(user, id)?;
        if let Some(s) = self.lock().get_mut(&session) {
            s.stream = Some(id);
        }
        Ok(())
    }

    /// Pushes an event to the session's live stream, if it has one.
    pub fn emit(&self, session: Uuid, event: Value) {
        let stream = self.lock().get(&session).and_then(|s| s.stream);
        if let Some(id) = stream {
            self.live.send(id, event);
        }
    }

    /// Announces a tool call; returns its id, to close it with [`Sessions::emit_step_end`].
    /// Calls may run in parallel: a step is done only when its own end arrives.
    pub fn emit_step(&self, session: Uuid, tool: &str, args: &Map<String, Value>) -> Uuid {
        let text = match tool {
            "list_components" => "Consulte la bibliothèque de composants".to_string(),
            "get_component_schema" => "Lit le schéma d’un composant".into(),
            "search_contents" => "Cherche dans les contenus".into(),
            "search_products" => "Recherche des produits dans la boutique".into(),
            "search_categories" => "Recherche les catégories de la boutique".into(),
            "get_content" => "Lit un contenu".into(),
            "list_templates" => "Consulte les modèles de pages".into(),
            "list_assets" => "Parcourt la médiathèque".into(),
            "get_site" => "Relit sa proposition précédente".into(),
            "propose_site" => "Compose le site".into(),
            "revise_site" => "Retouche le site".into(),
            "propose_page" => "Prépare une page".into(),
            "propose_changes" => "Prépare des modifications".into(),
            "propose_translation" => "Prépare une traduction".into(),
            "propose_component" => "Prépare un composant".into(),
            "list_saved_blocks" => "Consulte les blocs enregistrés".into(),
            "list_campaigns" => "Consulte les campagnes".into(),
            "check_content" => "Contrôle la page".into(),
            "propose_saved_block" => "Prépare un bloc réutilisable".into(),
            "list_experiments" => "Lit les résultats des tests A/B".into(),
            "propose_experiment" => "Prépare un test A/B".into(),
            "propose_experiment_change" => "Prépare une décision sur un test A/B".into(),
            "propose_campaign" => "Prépare une campagne".into(),
            "review_proposal" => format!(
                "Regarde {} sur {}",
                args.get("path").and_then(Value::as_str).unwrap_or("/"),
                viewport_label(args)
            ),
            "review_page" => format!("Regarde la page sur le site, {}", viewport_label(args)),
            other => other.to_string(),
        };
        let id = Uuid::now_v7();
        self.emit(
            session,
            json!({"type":"step","id":id,"tool":tool,"text":text}),
        );
        id
    }

    /// Closes a step; `error` is a short, user-facing explanation.
    pub fn emit_step_end(&self, session: Uuid, step: Uuid, error: Option<&str>) {
        self.emit(
            session,
            json!({"type":"step_end","id":step,"error":error.is_some(),"note":error}),
        );
    }
}

fn viewport_label(args: &Map<String, Value>) -> &'static str {
    match args.get("viewport").and_then(Value::as_str) {
        Some("mobile") => "mobile",
        _ => "ordinateur",
    }
}
