//! Optional Redis cache for the Delivery API. PostgreSQL stays the source of truth: any
//! Redis error is logged and treated as a cache miss.
use redis::AsyncCommands;
use redis::aio::ConnectionManager;
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct Cache {
    conn: Option<ConnectionManager>,
}

impl std::fmt::Debug for Cache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cache")
            .field("enabled", &self.conn.is_some())
            .finish()
    }
}

impl Cache {
    pub fn disabled() -> Self {
        Self { conn: None }
    }

    /// Connects to Redis; returns a disabled cache (with a warning) if unreachable.
    pub async fn connect(url: &str) -> Self {
        let client = match redis::Client::open(url) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(error = %e, "invalid redis url, cache disabled");
                return Self::disabled();
            }
        };
        match tokio::time::timeout(Duration::from_secs(3), ConnectionManager::new(client)).await {
            Ok(Ok(conn)) => Self { conn: Some(conn) },
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "redis unreachable, cache disabled");
                Self::disabled()
            }
            Err(_) => {
                tracing::warn!("redis connection timed out, cache disabled");
                Self::disabled()
            }
        }
    }

    pub fn enabled(&self) -> bool {
        self.conn.is_some()
    }

    fn gen_key(space: Uuid) -> String {
        format!("epiccms:gen:{space}")
    }

    pub async fn get(&self, key: &str) -> Option<Vec<u8>> {
        let mut c = self.conn.clone()?;
        match tokio::time::timeout(Duration::from_millis(250), c.get::<_, Option<Vec<u8>>>(key))
            .await
        {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                tracing::debug!(error = %e, "redis get failed");
                None
            }
            Err(_) => None,
        }
    }

    pub async fn set(&self, key: &str, value: &[u8], ttl_secs: u64) {
        if let Some(mut c) = self.conn.clone() {
            let fut = c.set_ex::<_, _, ()>(key, value, ttl_secs);
            if let Ok(Err(e)) = tokio::time::timeout(Duration::from_millis(250), fut).await {
                tracing::debug!(error = %e, "redis set failed");
            }
        }
    }

    /// Generation of a space as mirrored in Redis (None = unknown, read the database).
    pub async fn generation(&self, space: Uuid) -> Option<i64> {
        let raw = self.get(&Self::gen_key(space)).await?;
        std::str::from_utf8(&raw).ok()?.parse().ok()
    }

    pub async fn set_generation(&self, space: Uuid, generation: i64) {
        self.set(
            &Self::gen_key(space),
            generation.to_string().as_bytes(),
            24 * 3600,
        )
        .await;
    }

    pub async fn ping(&self) -> Result<(), String> {
        match self.conn.clone() {
            None => Ok(()),
            Some(mut c) => redis::cmd("PING")
                .query_async::<String>(&mut c)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string()),
        }
    }
}
