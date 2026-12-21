//! EpicCMS application layer.
//!
//! Every use case takes an [`Actor`] and goes through the same authorization, validation,
//! revision, audit and outbox rules, whether it is called from the REST adapters, the
//! admin UI or the MCP server.
#![forbid(unsafe_code)]

pub mod actor;
pub mod agent;
pub mod agent_local;
pub mod approvals;
pub mod assets;
pub mod assistant;
pub mod audit;
pub mod auth;
pub mod cache;
pub mod campaigns;
pub mod checks;
pub mod commerce;
pub mod contents;
pub mod delivery;
pub mod discussion;
pub mod editorial;
pub mod error;
pub mod exchange;
pub mod experiments;
pub mod federation;
pub mod folders;
pub mod forms;
pub mod idempotency;
pub mod kits;
pub mod mappers;
pub mod outbox;
pub mod preview;
pub mod projects;
pub mod reviews;
pub mod saved;
pub mod schemas;
pub mod security;
pub mod spaces;
pub mod templates;
pub mod webhooks;

pub use actor::{Actor, SpaceAccess};
pub use epiccms_persistence::request_scope;
#[cfg(feature = "axum")]
pub use error::ApiError;
pub use error::{AppError, AppResult};

use epiccms_persistence::PgPool;
use epiccms_storage::Storage;
use std::sync::Arc;

/// Runtime configuration relevant to use cases.
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Public base URL of the CMS (used to build absolute asset and API URLs).
    pub public_url: String,
    /// Server secret (≥ 32 bytes) used to derive webhook signing keys and sign asset URLs.
    pub secret_key: Vec<u8>,
    pub session_ttl_hours: i64,
    pub max_upload_bytes: i64,
    pub image_max_side: u32,
    pub preview_ttl_minutes: i64,
    /// Answers to forms are deleted after this many days.
    pub form_retention_days: i32,
    pub approval_ttl_hours: i64,
    pub upload_ttl_minutes: i64,
    pub delivery_cache_ttl_secs: u64,
    /// Assistant requests allowed per person over 24 hours (0: no limit).
    pub assistant_daily_limit: i64,
}

impl AppConfig {
    pub fn for_tests() -> Self {
        Self {
            public_url: "http://localhost:8080".into(),
            secret_key: b"test-secret-key-test-secret-key-0123456789".to_vec(),
            session_ttl_hours: 12,
            max_upload_bytes: 20 * 1024 * 1024,
            image_max_side: 1600,
            preview_ttl_minutes: 15,
            form_retention_days: 365,
            approval_ttl_hours: 72,
            upload_ttl_minutes: 30,
            delivery_cache_ttl_secs: 300,
            assistant_daily_limit: 0,
        }
    }
}

/// Shared application state (cheap to clone).
#[derive(Clone)]
pub struct App {
    pub federation: Arc<federation::Federation>,
    pub db: PgPool,
    pub storage: Storage,
    pub cache: cache::Cache,
    pub config: Arc<AppConfig>,
    pub spaces_cache: Arc<spaces::SpaceCache>,
    /// Editor assistant provider; `None` (default) disables the assistant.
    pub assistant: Option<Arc<dyn assistant::AssistantProvider>>,
    /// Conversational assistant (Epic); `None` (default) disables it.
    pub chat: Option<Arc<dyn agent::ChatProvider>>,
    /// Chat sessions and their staged plans.
    pub agent: Arc<agent::Sessions>,
    /// Headless browser used by Epic's visual review; `None` disables it.
    pub review_browser: Option<Arc<str>>,
    /// Runs that browser without its sandbox (containers without user namespaces).
    pub review_no_sandbox: bool,
}

impl App {
    pub fn new(db: PgPool, storage: Storage, cache: cache::Cache, config: AppConfig) -> Self {
        Self {
            federation: Arc::default(),
            db,
            storage,
            cache,
            config: Arc::new(config),
            spaces_cache: Arc::new(spaces::SpaceCache::default()),
            assistant: None,
            chat: None,
            agent: Arc::new(agent::Sessions::default()),
            review_browser: None,
            review_no_sandbox: false,
        }
    }

    /// Enables Epic, the conversational assistant, with `provider`.
    /// Enables Epic's visual review with this headless browser command.
    pub fn with_review_browser(mut self, command: impl Into<Arc<str>>) -> Self {
        self.review_browser = Some(command.into());
        self
    }

    pub fn with_chat(mut self, provider: Arc<dyn agent::ChatProvider>) -> Self {
        self.chat = Some(provider);
        self
    }

    /// Enables the editor assistant with `provider`.
    pub fn with_assistant(mut self, provider: Arc<dyn assistant::AssistantProvider>) -> Self {
        self.assistant = Some(provider);
        self
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.config.public_url.trim_end_matches('/'), path)
    }
}
