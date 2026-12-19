//! PostgreSQL persistence for EpicCMS.
//!
//! Every function takes an executor (pool, connection or transaction) so that the
//! application layer controls transaction boundaries. Every tenant-scoped query filters
//! on `space_id`. All queries are parameterised.
#![forbid(unsafe_code)]

pub mod assets;
pub mod audit;
pub mod components;
pub mod contents;
pub mod cursor;
pub mod delivery;
pub mod folders;
pub mod identity;
pub mod outbox;
pub mod spaces;
pub mod templates;
pub mod workflow;

use sqlx::postgres::PgPoolOptions;
pub use sqlx::{PgPool, Postgres, Transaction};
use std::time::Duration;

pub type Tx<'a> = Transaction<'a, Postgres>;

/// Embedded, versioned SQL migrations (`/migrations`).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

pub async fn connect(url: &str, max_connections: u32) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect(url)
        .await
}

pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    MIGRATOR.run(pool).await
}

/// Readiness probe.
pub async fn ping(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT 1").execute(pool).await.map(|_| ())
}

/// True when the error is a unique-constraint violation (SQLSTATE 23505).
pub fn is_unique_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

/// True when the error is a foreign-key violation (SQLSTATE 23503).
pub fn is_fk_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23503"))
}

/// Builds a SQL string from constant fragments (column lists) with `format!`.
/// Audited: only compile-time constants are interpolated, never user input
/// (user values are always bound parameters).
#[macro_export]
macro_rules! sql {
    ($($t:tt)*) => { ::sqlx::AssertSqlSafe(format!($($t)*)) };
}
