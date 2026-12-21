//! PostgreSQL persistence for EpicCMS.
//!
//! Every function takes an executor (pool, connection or transaction) so that the
//! application layer controls transaction boundaries. Every tenant-scoped query filters
//! on `space_id`. All queries are parameterised.
#![forbid(unsafe_code)]

pub mod assets;
pub mod audit;
pub mod campaigns;
pub mod components;
pub mod contents;
pub mod cursor;
pub mod delivery;
pub mod experiments;
pub mod folders;
pub mod forms;
pub mod identity;
pub mod outbox;
pub mod reviews;
pub mod saved;
pub mod search;
pub mod spaces;
pub mod templates;
pub mod workflow;

use sqlx::postgres::PgPoolOptions;
pub use sqlx::{PgPool, Postgres, Transaction};
use std::time::Duration;

pub type Tx<'a> = Transaction<'a, Postgres>;

tokio::task_local! {
    static TENANT: std::cell::Cell<Option<uuid::Uuid>>;
}

pub async fn request_scope<F: Future>(work: F) -> F::Output {
    TENANT.scope(std::cell::Cell::new(None), work).await
}

pub fn select_space(id: uuid::Uuid) {
    let _ = TENANT.try_with(|current| current.set(Some(id)));
}

async fn bind_space(conn: &mut sqlx::PgConnection) -> Result<(), sqlx::Error> {
    let value = TENANT
        .try_with(|current| current.get())
        .ok()
        .flatten()
        .map(|id| id.to_string())
        .unwrap_or_default();
    sqlx::query("SELECT set_config('epiccms.space_id',$1,false)")
        .bind(value)
        .execute(conn)
        .await?;
    Ok(())
}

/// Set the context on both new and recycled connections, before any user SQL.
pub async fn connect_rls(
    options: sqlx::postgres::PgConnectOptions,
    max: u32,
) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max)
        .after_connect(|conn, _| {
            Box::pin(async move {
                let active: bool =
                    sqlx::query_scalar("SELECT row_security_active('content_revisions'::regclass)")
                        .fetch_one(&mut *conn)
                        .await?;
                if !active {
                    return Err(sqlx::Error::Protocol(
                        "RLS requires a non-owner role without BYPASSRLS".into(),
                    ));
                }
                bind_space(conn).await
            })
        })
        .before_acquire(|conn, _| {
            Box::pin(async move {
                bind_space(conn).await?;
                Ok(true)
            })
        })
        .connect_with(options)
        .await
}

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
