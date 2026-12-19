//! Webhooks configuration, SSRF guards and delivery diagnostics.
use crate::actor::Actor;
use crate::error::{AppError, AppResult};
use crate::outbox::events;
use crate::{App, SpaceAccess, audit, mappers, security};
use epiccms_domain::auth::Scope;
use epiccms_persistence::outbox as repo;
use epiccms_shared_contracts::*;
use serde_json::json;
use std::net::IpAddr;
use uuid::Uuid;

/// Private, loopback, link-local, multicast, CGNAT and cloud metadata ranges.
pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // benchmarking
                || o[0] >= 240
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_forbidden_ip(IpAddr::V4(v4));
            }
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00 // unique local
                || (seg0 & 0xffc0) == 0xfe80 // link local
        }
    }
}

/// Static validation of a webhook URL (DNS resolution is re-checked at delivery time).
pub fn validate_url(raw: &str, allow_private: bool, require_https: bool) -> AppResult<url::Url> {
    let u = url::Url::parse(raw.trim())
        .map_err(|_| AppError::invalid("/url", "invalid_url", "invalid URL"))?;
    match u.scheme() {
        "https" => {}
        "http" if !require_https || allow_private => {}
        _ => {
            return Err(AppError::invalid(
                "/url",
                "invalid_scheme",
                "webhook URLs must use https",
            ));
        }
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err(AppError::invalid(
            "/url",
            "invalid_url",
            "credentials in URLs are not allowed",
        ));
    }
    let host = u
        .host_str()
        .ok_or_else(|| AppError::invalid("/url", "invalid_url", "URL needs a host"))?;
    if !allow_private {
        let lowered = host.to_ascii_lowercase();
        if lowered == "localhost"
            || lowered.ends_with(".localhost")
            || lowered.ends_with(".internal")
            || lowered == "metadata.google.internal"
        {
            return Err(AppError::invalid(
                "/url",
                "forbidden_host",
                "private hosts are not allowed",
            ));
        }
        if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>()
            && is_forbidden_ip(ip)
        {
            return Err(AppError::invalid(
                "/url",
                "forbidden_host",
                "private or reserved addresses are not allowed",
            ));
        }
    }
    Ok(u)
}

fn check_events(list: &[String]) -> AppResult<Vec<String>> {
    if list.is_empty() {
        return Err(AppError::invalid(
            "/events",
            "missing_events",
            "at least one event is required",
        ));
    }
    for (i, e) in list.iter().enumerate() {
        if e != "*" && !events::ALL.contains(&e.as_str()) {
            return Err(AppError::invalid(
                &format!("/events/{i}"),
                "unknown_event",
                format!("unknown event `{e}`"),
            ));
        }
    }
    Ok(list.to_vec())
}

pub async fn list(app: &App, access: &SpaceAccess) -> AppResult<Vec<WebhookDto>> {
    access.require(Scope::SettingsWrite)?;
    Ok(repo::list_webhooks(&app.db, access.id())
        .await?
        .iter()
        .map(mappers::webhook)
        .collect())
}

pub async fn create(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    req: CreateWebhookRequest,
    require_https: bool,
) -> AppResult<WebhookWithSecret> {
    access.require(Scope::SettingsWrite)?;
    if req.allow_private_network && !access.can(Scope::MembersWrite) {
        return Err(AppError::forbidden(
            "allowing private networks requires an owner or administrator",
        ));
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::invalid(
            "/name",
            "invalid_name",
            "name must be 1-80 characters",
        ));
    }
    let u = validate_url(&req.url, req.allow_private_network, require_https)?;
    let evs = check_events(&req.events)?;
    let mut tx = app.db.begin().await?;
    let w = repo::insert_webhook(
        &mut *tx,
        access.id(),
        name,
        u.as_str(),
        &evs,
        req.allow_private_network,
    )
    .await?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "webhook.created",
        Some(("webhook", w.id)),
        json!({"url": w.url, "events": evs, "allowPrivateNetwork": req.allow_private_network}),
    )
    .await?;
    tx.commit().await?;
    Ok(WebhookWithSecret {
        secret: security::webhook_secret(&app.config.secret_key, w.id, w.secret_version),
        webhook: mappers::webhook(&w),
    })
}

pub async fn update(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
    req: UpdateWebhookRequest,
    require_https: bool,
) -> AppResult<WebhookDto> {
    access.require(Scope::SettingsWrite)?;
    let w = repo::find_webhook(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("webhook"))?;
    let url = match &req.url {
        Some(u) => validate_url(u, w.allow_private_network, require_https)?.to_string(),
        None => w.url.clone(),
    };
    let evs = match &req.events {
        Some(e) => check_events(e)?,
        None => w.events.clone(),
    };
    let name = req.name.clone().unwrap_or(w.name.clone());
    let mut tx = app.db.begin().await?;
    let w = repo::update_webhook(
        &mut *tx,
        access.id(),
        id,
        &name,
        &url,
        &evs,
        req.active.unwrap_or(w.active),
    )
    .await?
    .ok_or_else(|| AppError::not_found("webhook"))?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "webhook.updated",
        Some(("webhook", id)),
        json!({"url": url, "events": evs, "active": w.active}),
    )
    .await?;
    tx.commit().await?;
    Ok(mappers::webhook(&w))
}

pub async fn rotate_secret(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    id: Uuid,
) -> AppResult<WebhookWithSecret> {
    access.require(Scope::SettingsWrite)?;
    let mut tx = app.db.begin().await?;
    let w = repo::rotate_webhook_secret(&mut *tx, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("webhook"))?;
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "webhook.secret_rotated",
        Some(("webhook", id)),
        json!({"version": w.secret_version}),
    )
    .await?;
    tx.commit().await?;
    Ok(WebhookWithSecret {
        secret: security::webhook_secret(&app.config.secret_key, w.id, w.secret_version),
        webhook: mappers::webhook(&w),
    })
}

pub async fn delete(app: &App, actor: &Actor, access: &SpaceAccess, id: Uuid) -> AppResult<()> {
    access.require(Scope::SettingsWrite)?;
    let mut tx = app.db.begin().await?;
    if !repo::delete_webhook(&mut *tx, access.id(), id).await? {
        return Err(AppError::not_found("webhook"));
    }
    audit::record(
        &mut *tx,
        actor,
        Some(access.id()),
        "webhook.deleted",
        Some(("webhook", id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn deliveries(
    app: &App,
    access: &SpaceAccess,
    id: Uuid,
) -> AppResult<Vec<WebhookDeliveryDto>> {
    access.require(Scope::SettingsWrite)?;
    repo::find_webhook(&app.db, access.id(), id)
        .await?
        .ok_or_else(|| AppError::not_found("webhook"))?;
    Ok(repo::list_deliveries(&app.db, access.id(), id, 50)
        .await?
        .into_iter()
        .map(mappers::delivery)
        .collect())
}

pub async fn retry(
    app: &App,
    actor: &Actor,
    access: &SpaceAccess,
    delivery_id: Uuid,
) -> AppResult<()> {
    access.require(Scope::SettingsWrite)?;
    if !repo::retry_delivery(&app.db, access.id(), delivery_id).await? {
        return Err(AppError::conflict("only dead deliveries can be retried"));
    }
    audit::record(
        &app.db,
        actor,
        Some(access.id()),
        "webhook.delivery_retried",
        Some(("delivery", delivery_id)),
        json!({}),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_guards() {
        for bad in [
            "http://127.0.0.1/x",
            "https://10.1.2.3",
            "https://169.254.169.254/latest",
            "https://[::1]/",
            "https://localhost/",
            "https://192.168.1.1",
            "https://100.64.0.1",
            "https://[::ffff:127.0.0.1]/",
        ] {
            assert!(
                validate_url(bad, false, true).is_err(),
                "{bad} should be rejected"
            );
        }
        assert!(
            validate_url("http://example.com/hook", false, true).is_err(),
            "http rejected when https required"
        );
        assert!(validate_url("https://example.com/hook", false, true).is_ok());
        assert!(
            validate_url("http://localhost:9999/hook", true, true).is_ok(),
            "explicit admin exception"
        );
        assert!(validate_url("https://user:pw@example.com", false, true).is_err());
        assert!(validate_url("ftp://example.com", false, false).is_err());
    }
}
