//! Background worker.
//!
//! 1. Claims outbox events with `FOR UPDATE SKIP LOCKED` (several workers can run),
//!    mirrors the space delivery generation into Redis and fans events out to webhooks.
//! 2. Delivers webhooks at least once: HMAC-SHA256 signature with timestamp and event id,
//!    SSRF checks on every attempt with the resolved address pinned (no DNS rebinding),
//!    redirects not followed, bounded timeouts, exponential backoff and dead-letter.
#![forbid(unsafe_code)]

use epiccms_application::{App, security, webhooks};
use epiccms_persistence::outbox as repo;
use serde_json::json;
use std::net::SocketAddr;
use std::time::Duration;
use time::OffsetDateTime;
use tokio::sync::watch;

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    pub poll_interval: Duration,
    pub batch_size: i64,
    pub max_attempts: i32,
    pub request_timeout: Duration,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_millis(500),
            batch_size: 50,
            max_attempts: 8,
            request_timeout: Duration::from_secs(10),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TickStats {
    pub events: usize,
    pub deliveries_ok: usize,
    pub deliveries_failed: usize,
}

/// Exponential backoff: 10s, 20s, 40s ... capped at 1h.
pub fn backoff_secs(attempts: i32) -> i64 {
    (10i64 << attempts.clamp(0, 12)).min(3600)
}

/// Runs until `shutdown` turns true.
pub async fn run(app: App, cfg: WorkerConfig, shutdown: watch::Receiver<bool>) {
    tokio::join!(
        images(&app, cfg.poll_interval, shutdown.clone()),
        retention(&app, shutdown.clone()),
        events_loop(&app, &cfg, shutdown)
    );
}

async fn images(app: &App, interval: Duration, mut shutdown: watch::Receiver<bool>) {
    while !*shutdown.borrow() {
        match epiccms_application::assets::variants::process_one(app).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(e) => tracing::warn!(code = e.code(), "image processing deferred"),
        }
        tokio::select! {
            _=tokio::time::sleep(interval)=>{},
            changed=shutdown.changed()=>if changed.is_err(){return},
        }
    }
}

/// Deletes old answers to forms, once an hour.
async fn retention(app: &App, mut shutdown: watch::Receiver<bool>) {
    while !*shutdown.borrow() {
        match epiccms_persistence::forms::purge(&app.db, app.config.form_retention_days).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(n, "old form answers deleted"),
            Err(e) => tracing::warn!(error = %e, "form retention deferred"),
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(3600)) => {},
            changed = shutdown.changed() => if changed.is_err() { return },
        }
    }
}

async fn events_loop(app: &App, cfg: &WorkerConfig, mut shutdown: watch::Receiver<bool>) {
    tracing::info!("worker started");
    loop {
        match tick(app, cfg).await {
            Ok(s) if s.events + s.deliveries_ok + s.deliveries_failed > 0 => {
                tracing::debug!(?s, "worker tick")
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "worker tick failed"),
        }
        tokio::select! {
            _ = tokio::time::sleep(cfg.poll_interval) => {}
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    tracing::info!("worker stopping");
                    return;
                }
            }
        }
    }
}

pub async fn tick(app: &App, cfg: &WorkerConfig) -> Result<TickStats, sqlx::Error> {
    if let Err(e) = epiccms_application::contents::schedules::run_due(app, cfg.batch_size).await {
        tracing::warn!(code = e.code(), "scheduled publication deferred");
    }
    if let Err(e) = epiccms_application::campaigns::run_due(app, cfg.batch_size).await {
        tracing::warn!(code = e.code(), "campaign deferred");
    }
    let events = process_outbox(app, cfg).await?;
    let (deliveries_ok, deliveries_failed) = process_deliveries(app, cfg).await?;
    let stats = TickStats {
        events,
        deliveries_ok,
        deliveries_failed,
    };
    if let Ok(q) = repo::stats(&app.db, None).await {
        metrics::gauge!("epiccms_outbox_pending").set(q.outbox_pending as f64);
        metrics::gauge!("epiccms_webhook_deliveries_pending").set(q.deliveries_pending as f64);
        metrics::gauge!("epiccms_webhook_deliveries_dead").set(q.deliveries_dead as f64);
    }
    Ok(stats)
}

async fn process_outbox(app: &App, cfg: &WorkerConfig) -> Result<usize, sqlx::Error> {
    let mut tx = app.db.begin().await?;
    let events = repo::claim(&mut *tx, cfg.batch_size).await?;
    let n = events.len();
    for ev in events {
        let Some(space_id) = ev.space_id else {
            repo::mark_done(&mut *tx, ev.id).await?;
            continue;
        };
        // Cache coherence: mirror the authoritative generation (bumped in the same
        // transaction as the change) into Redis. Retried until it succeeds.
        if app.cache.enabled()
            && let Ok(g) = epiccms_persistence::spaces::generation(&mut *tx, space_id).await
        {
            app.cache.set_generation(space_id, g).await;
        }
        let hooks = repo::active_webhooks_for(&mut *tx, space_id, &ev.event_type).await?;
        let envelope = json!({
            "id": ev.id,
            "type": ev.event_type,
            "spaceId": space_id,
            "createdAt": ev.created_at.format(&time::format_description::well_known::Rfc3339)
                .map_err(|e| sqlx::Error::Encode(Box::new(e)))?,
            "data": ev.payload,
        });
        for h in hooks {
            repo::insert_delivery(&mut *tx, space_id, h.id, ev.id, &ev.event_type, &envelope)
                .await?;
        }
        repo::mark_done(&mut *tx, ev.id).await?;
    }
    tx.commit().await?;
    Ok(n)
}

async fn process_deliveries(app: &App, cfg: &WorkerConfig) -> Result<(usize, usize), sqlx::Error> {
    let mut tx = app.db.begin().await?;
    let batch = repo::claim_deliveries(&mut *tx, 20).await?;
    // lease the rows so that another worker does not pick them while we send
    for d in &batch {
        sqlx::query("UPDATE webhook_deliveries SET next_attempt_at = now() + interval '2 minutes' WHERE id = $1")
            .bind(d.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    let (mut ok, mut failed) = (0, 0);
    for d in batch {
        let hook = repo::find_webhook(&app.db, d.space_id, d.webhook_id).await?;
        let outcome = match hook {
            None => Err((None, "webhook deleted".to_string(), true)),
            Some(h) if !h.active => Err((None, "webhook disabled".to_string(), true)),
            Some(h) => send(app, cfg, &h, &d).await,
        };
        match outcome {
            Ok(code) => {
                repo::finish_delivery(&app.db, d.id, true, Some(code), None, 0, cfg.max_attempts)
                    .await?;
                metrics::counter!("epiccms_webhook_deliveries_total", "result" => "ok")
                    .increment(1);
                ok += 1;
            }
            Err((code, err, permanent)) => {
                let max = if permanent {
                    d.attempts + 1
                } else {
                    cfg.max_attempts
                };
                repo::finish_delivery(
                    &app.db,
                    d.id,
                    false,
                    code,
                    Some(&err),
                    backoff_secs(d.attempts),
                    max,
                )
                .await?;
                metrics::counter!("epiccms_webhook_deliveries_total", "result" => "error")
                    .increment(1);
                tracing::info!(delivery = %d.id, error = %err, "webhook delivery failed");
                failed += 1;
            }
        }
    }
    Ok((ok, failed))
}

type SendError = (Option<i32>, String, bool);

async fn send(
    app: &App,
    cfg: &WorkerConfig,
    hook: &repo::WebhookRow,
    d: &repo::DeliveryRow,
) -> Result<i32, SendError> {
    let url = url::Url::parse(&hook.url).map_err(|_| (None, "invalid url".to_string(), true))?;
    let host = url
        .host_str()
        .ok_or((None, "missing host".to_string(), true))?
        .to_string();
    let port = url.port_or_known_default().unwrap_or(443);
    // Resolve and check every address; pin the first allowed one.
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
        .await
        .map_err(|e| (None, format!("dns resolution failed: {e}"), false))?
        .collect();
    if addrs.is_empty() {
        return Err((None, "host did not resolve".into(), false));
    }
    if !hook.allow_private_network && addrs.iter().any(|a| webhooks::is_forbidden_ip(a.ip())) {
        return Err((
            None,
            "destination resolves to a private or reserved address".into(),
            true,
        ));
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(cfg.request_timeout)
        .connect_timeout(Duration::from_secs(5))
        .resolve(&host, addrs[0])
        .user_agent(concat!("EpicCMS-Webhooks/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| (None, e.to_string(), false))?;
    let body = serde_json::to_vec(&d.payload).unwrap_or_default();
    let ts = OffsetDateTime::now_utc().unix_timestamp();
    let secret = security::webhook_secret(&app.config.secret_key, hook.id, hook.secret_version);
    let res = client
        .post(url)
        .header("content-type", "application/json")
        .header("epic-event-id", d.event_id.to_string())
        .header("epic-event-type", &d.event_type)
        .header("epic-delivery-id", d.id.to_string())
        .header(
            "epic-signature",
            security::webhook_signature(&secret, ts, &body),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| (None, format!("request failed: {e}"), false))?;
    let code = res.status().as_u16() as i32;
    if res.status().is_success() {
        Ok(code)
    } else if res.status().is_redirection() {
        Err((Some(code), "redirects are not followed".into(), false))
    } else {
        Err((Some(code), format!("unexpected status {code}"), false))
    }
}

#[cfg(test)]
mod tests {
    use super::backoff_secs;

    #[test]
    fn backoff() {
        assert_eq!(backoff_secs(0), 10);
        assert_eq!(backoff_secs(1), 20);
        assert_eq!(backoff_secs(5), 320);
        assert_eq!(backoff_secs(20), 3600);
    }
}
