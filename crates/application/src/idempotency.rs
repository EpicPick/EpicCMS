//! Idempotency keys for important writes (publication, MCP mutations).
use crate::App;
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

/// Returns a previously stored response for the same key and payload.
/// Reusing a key with a different payload is a conflict.
pub async fn lookup<T: DeserializeOwned>(
    app: &App,
    space_id: Uuid,
    actor: &Actor,
    key: Option<&str>,
    request: &impl Serialize,
) -> AppResult<Option<T>> {
    let Some(key) = key else { return Ok(None) };
    if key.is_empty() || key.len() > 200 {
        return Err(AppError::bad("idempotency key must be 1-200 characters"));
    }
    let hash = request_hash(request);
    match epiccms_persistence::workflow::find_idempotency(&app.db, space_id, &actor.key(), key)
        .await?
    {
        None => Ok(None),
        Some(row) if row.request_hash == hash => Ok(serde_json::from_value(row.response).ok()),
        Some(_) => Err(AppError::conflict(
            "idempotency key already used with a different request",
        )),
    }
}

pub async fn store(
    app: &App,
    space_id: Uuid,
    actor: &Actor,
    key: Option<&str>,
    request: &impl Serialize,
    response: &impl Serialize,
) -> AppResult<()> {
    if let Some(key) = key {
        let value =
            serde_json::to_value(response).map_err(|e| AppError::Internal(e.to_string()))?;
        epiccms_persistence::workflow::store_idempotency(
            &app.db,
            space_id,
            &actor.key(),
            key,
            &request_hash(request),
            &value,
        )
        .await?;
    }
    Ok(())
}

fn request_hash(request: &impl Serialize) -> String {
    let v = serde_json::to_value(request).unwrap_or_default();
    epiccms_domain::hash::json_sha256(&v)
}
