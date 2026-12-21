//! Runtime configuration from environment variables (see `.env.example`).
use epiccms_application::AppConfig;
use epiccms_storage::StorageConfig;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: String,
    pub public_url: String,
    pub database_url: String,
    pub db_max_connections: u32,
    pub auto_migrate: bool,
    pub secret_key: Vec<u8>,
    pub storage: StorageConfig,
    pub redis_url: Option<String>,
    pub admin_dir: PathBuf,
    pub bridge_dir: PathBuf,
    pub cookie_secure: bool,
    pub require_https_webhooks: bool,
    pub embedded_worker: bool,
    pub mcp_allowed_hosts: Vec<String>,
    pub metrics_token: Option<String>,
    pub log_json: bool,
    pub max_upload_bytes: i64,
    pub image_max_side: u32,
    pub rate_delivery_per_sec: u32,
    pub rate_management_per_sec: u32,
    pub rate_mcp_per_sec: u32,
    pub rate_login_per_min: u32,
    /// Assistant provider: `off` (default), `simulated`, `claude-code` or `opencode`.
    pub assistant: AssistantMode,
    /// Command of the CLI on the host (default `claude` or `opencode`).
    pub assistant_command: Option<String>,
    /// Chromium-family browser (Chrome, Edge, Chromium) for Epic's visual review.
    pub review_browser: Option<String>,
    /// Disables that browser's sandbox (explicit opt-in, see the deployment runbook).
    pub review_no_sandbox: bool,
    /// Model passed to the CLI (optional).
    pub assistant_model: Option<String>,
    /// URL of `/assistant-mcp` as reached from the host (default: loopback + bind port).
    pub assistant_mcp_url: String,
}

/// Editor assistant provider selected by `EPICCMS_ASSISTANT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistantMode {
    Off,
    Simulated,
    /// Claude Code installed and signed in on the host (`claude -p`).
    ClaudeCode,
    /// opencode installed and configured on the host (`opencode run`).
    OpenCode,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn flag(name: &str, default: bool) -> bool {
    var(name)
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(default)
}

fn num<T: std::str::FromStr>(name: &str, default: T) -> T {
    var(name).and_then(|v| v.parse().ok()).unwrap_or(default)
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url =
            var("DATABASE_URL").ok_or_else(|| anyhow::anyhow!("DATABASE_URL is required"))?;
        let secret = var("EPICCMS_SECRET_KEY").ok_or_else(|| {
            anyhow::anyhow!("EPICCMS_SECRET_KEY is required (at least 32 random characters)")
        })?;
        if secret.len() < 32 {
            anyhow::bail!("EPICCMS_SECRET_KEY must contain at least 32 characters");
        }
        let public_url =
            var("EPICCMS_PUBLIC_URL").unwrap_or_else(|| "http://localhost:8080".into());
        let storage = match var("EPICCMS_STORAGE").as_deref().unwrap_or("filesystem") {
            "s3" => StorageConfig::S3 {
                endpoint: var("EPICCMS_S3_ENDPOINT").ok_or_else(|| {
                    anyhow::anyhow!("EPICCMS_S3_ENDPOINT is required for s3 storage")
                })?,
                bucket: var("EPICCMS_S3_BUCKET").unwrap_or_else(|| "epiccms".into()),
                region: var("EPICCMS_S3_REGION").unwrap_or_else(|| "us-east-1".into()),
                access_key: var("EPICCMS_S3_ACCESS_KEY")
                    .ok_or_else(|| anyhow::anyhow!("EPICCMS_S3_ACCESS_KEY is required"))?,
                secret_key: var("EPICCMS_S3_SECRET_KEY")
                    .ok_or_else(|| anyhow::anyhow!("EPICCMS_S3_SECRET_KEY is required"))?,
                allow_http: flag("EPICCMS_S3_ALLOW_HTTP", false),
            },
            "memory" => StorageConfig::Memory,
            _ => StorageConfig::Filesystem {
                root: var("EPICCMS_STORAGE_DIR").unwrap_or_else(|| "var/storage".into()),
            },
        };
        let host = public_url
            .split("://")
            .nth(1)
            .unwrap_or("localhost")
            .split(['/', ':'])
            .next()
            .unwrap_or("localhost")
            .to_string();
        let mcp_allowed_hosts = match var("EPICCMS_MCP_ALLOWED_HOSTS").as_deref() {
            Some("*") => vec![],
            Some(list) => list.split(',').map(|s| s.trim().to_string()).collect(),
            None => {
                let mut v = vec!["localhost".to_string(), "127.0.0.1".into(), "::1".into()];
                if !v.contains(&host) {
                    v.push(host);
                }
                v
            }
        };
        let assistant = match var("EPICCMS_ASSISTANT").as_deref() {
            None | Some("off") => AssistantMode::Off,
            Some("simulated") => AssistantMode::Simulated,
            Some("claude-code") => AssistantMode::ClaudeCode,
            Some("opencode") => AssistantMode::OpenCode,
            Some(other) => anyhow::bail!(
                "EPICCMS_ASSISTANT must be `off`, `simulated`, `claude-code` or `opencode` (got `{other}`)"
            ),
        };
        let bind = var("EPICCMS_BIND").unwrap_or_else(|| "127.0.0.1:8080".into());
        let port = bind.rsplit(':').next().unwrap_or("8080").to_string();
        Ok(Self {
            assistant,
            assistant_command: var("EPICCMS_ASSISTANT_COMMAND"),
            review_browser: var("EPICCMS_REVIEW_BROWSER"),
            review_no_sandbox: flag("EPICCMS_REVIEW_NO_SANDBOX", false),
            assistant_model: var("EPICCMS_ASSISTANT_MODEL"),
            assistant_mcp_url: var("EPICCMS_ASSISTANT_MCP_URL")
                .unwrap_or_else(|| format!("http://127.0.0.1:{port}/assistant-mcp")),
            bind,
            cookie_secure: flag("EPICCMS_COOKIE_SECURE", public_url.starts_with("https://")),
            require_https_webhooks: flag(
                "EPICCMS_REQUIRE_HTTPS_WEBHOOKS",
                public_url.starts_with("https://"),
            ),
            public_url,
            database_url,
            db_max_connections: num("EPICCMS_DB_MAX_CONNECTIONS", 20),
            auto_migrate: flag("EPICCMS_AUTO_MIGRATE", true),
            secret_key: secret.into_bytes(),
            storage,
            redis_url: var("EPICCMS_REDIS_URL"),
            admin_dir: var("EPICCMS_ADMIN_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(crate::default_admin_dir),
            bridge_dir: var("EPICCMS_BRIDGE_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("packages/preview-bridge/dist")),
            embedded_worker: flag("EPICCMS_EMBEDDED_WORKER", true),
            mcp_allowed_hosts,
            metrics_token: var("EPICCMS_METRICS_TOKEN"),
            log_json: var("EPICCMS_LOG_FORMAT").as_deref() == Some("json"),
            max_upload_bytes: num("EPICCMS_MAX_UPLOAD_BYTES", 20 * 1024 * 1024),
            image_max_side: num("EPICCMS_IMAGE_MAX_SIDE", 1600u32).clamp(1, 2048),
            rate_delivery_per_sec: num("EPICCMS_RATE_DELIVERY", 200),
            rate_management_per_sec: num("EPICCMS_RATE_MANAGEMENT", 50),
            rate_mcp_per_sec: num("EPICCMS_RATE_MCP", 10),
            rate_login_per_min: num("EPICCMS_RATE_LOGIN", 10),
        })
    }

    pub fn app_config(&self) -> AppConfig {
        AppConfig {
            public_url: self.public_url.clone(),
            secret_key: self.secret_key.clone(),
            session_ttl_hours: num("EPICCMS_SESSION_TTL_HOURS", 12),
            max_upload_bytes: self.max_upload_bytes,
            image_max_side: self.image_max_side,
            preview_ttl_minutes: num("EPICCMS_PREVIEW_TTL_MINUTES", 15),
            form_retention_days: num("EPICCMS_FORM_RETENTION_DAYS", 365),
            approval_ttl_hours: num("EPICCMS_APPROVAL_TTL_HOURS", 72),
            upload_ttl_minutes: 30,
            delivery_cache_ttl_secs: num("EPICCMS_DELIVERY_CACHE_TTL", 300),
            assistant_daily_limit: num("EPICCMS_ASSISTANT_DAILY_LIMIT", 200),
        }
    }
}

impl Config {
    /// Configuration for integration tests (in-memory storage, no Redis, permissive limits).
    pub fn for_tests(database_url: &str) -> Self {
        Self {
            bind: "127.0.0.1:0".into(),
            public_url: "http://localhost:8080".into(),
            database_url: database_url.into(),
            db_max_connections: 5,
            auto_migrate: false,
            secret_key: AppConfig::for_tests().secret_key,
            storage: StorageConfig::Memory,
            redis_url: None,
            admin_dir: PathBuf::from("../admin/dist"),
            bridge_dir: PathBuf::from("../../packages/preview-bridge/dist"),
            cookie_secure: false,
            require_https_webhooks: false,
            embedded_worker: false,
            mcp_allowed_hosts: vec![],
            metrics_token: None,
            log_json: false,
            max_upload_bytes: 5 * 1024 * 1024,
            image_max_side: 1600,
            rate_delivery_per_sec: 10_000,
            rate_management_per_sec: 10_000,
            rate_mcp_per_sec: 10_000,
            rate_login_per_min: 10_000,
            assistant: AssistantMode::Off,
            assistant_command: None,
            review_browser: None,
            review_no_sandbox: false,
            assistant_model: None,
            assistant_mcp_url: "http://127.0.0.1:0/assistant-mcp".into(),
        }
    }
}
