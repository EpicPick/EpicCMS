//! Row -> DTO mapping.
use epiccms_persistence::{
    audit::AuditRow, contents, cursor::Cursor, identity, outbox, spaces, workflow,
};
use epiccms_shared_contracts as c;
use std::collections::BTreeMap;

/// Builds a page from `limit + 1` rows.
pub fn page<R, T>(
    mut rows: Vec<R>,
    limit: i64,
    cursor_of: impl Fn(&R) -> Cursor,
    map: impl Fn(R) -> T,
) -> c::Page<T> {
    let next_cursor = if rows.len() as i64 > limit {
        rows.truncate(limit as usize);
        rows.last().map(|r| cursor_of(r).encode())
    } else {
        None
    };
    c::Page {
        data: rows.into_iter().map(map).collect(),
        next_cursor,
    }
}

pub fn user(u: &identity::UserRow) -> c::UserDto {
    c::UserDto {
        id: u.id,
        email: u.email.clone(),
        display_name: u.display_name.clone(),
        is_instance_admin: u.is_instance_admin,
    }
}

pub fn space(s: &spaces::SpaceRow, role: Option<String>, scopes: Vec<String>) -> c::SpaceDto {
    let fallbacks: BTreeMap<String, String> =
        serde_json::from_value(s.locale_fallbacks.clone()).unwrap_or_default();
    c::SpaceDto {
        site_blocks: s.site_blocks.as_ref().map(|b| b.0.clone()),
        id: s.id,
        organization_id: s.organization_id,
        slug: s.slug.clone(),
        name: s.name.clone(),
        locales: s.locales.clone(),
        default_locale: s.default_locale.clone(),
        locale_fallbacks: fallbacks,
        preview_url: s.preview_url.clone(),
        preview_origins: s.preview_origins.clone(),
        agent_publish_policy: s.agent_publish_policy.clone(),
        guidelines: s.guidelines.clone(),
        role,
        scopes,
        created_at: s.created_at,
        is_template: s.is_template,
    }
}

pub fn token(t: identity::CredentialRow) -> c::TokenDto {
    c::TokenDto {
        id: t.id,
        kind: t.kind,
        name: t.name,
        prefix: t.token_prefix,
        scopes: t.scopes,
        created_at: t.created_at,
        expires_at: t.expires_at,
        revoked_at: t.revoked_at,
        last_used_at: t.last_used_at,
    }
}

pub fn state_of(published_version: Option<i32>, version: i32, archived: bool) -> String {
    if archived {
        "archived".into()
    } else {
        match published_version {
            None => "draft".into(),
            Some(p) if p == version => "published".into(),
            Some(_) => "changed".into(),
        }
    }
}

pub fn summary(r: contents::ContentSummaryRow) -> c::ContentSummaryDto {
    c::ContentSummaryDto {
        block_versions: r.block_versions.0,
        state: state_of(r.published_version, r.version, r.archived),
        id: r.id,
        name: r.name,
        content_type: r.content_type,
        locale: r.locale,
        path: r.path,
        folder_id: r.folder_id,
        version: r.version,
        workflow_state: r.workflow_state,
        published_version: r.published_version,
        published_at: r.published_at,
        updated_at: r.updated_at,
        last_author: r.author_label,
        last_author_kind: r.author_kind,
    }
}

pub fn locale_status(l: &contents::LocaleRow) -> c::LocaleStatus {
    c::LocaleStatus {
        locale: l.locale.clone(),
        path: l.path.clone(),
        version: l.version,
        published_version: l.published_version,
        state: state_of(l.published_version, l.version, l.archived),
    }
}

pub fn audit(r: AuditRow) -> c::AuditEventDto {
    c::AuditEventDto {
        id: r.id,
        actor_kind: r.actor_kind,
        actor_id: r.actor_id,
        actor: r.actor_label,
        action: r.action,
        target_type: r.target_type,
        target_id: r.target_id,
        request_id: r.request_id,
        changes: r.changes,
        created_at: r.created_at,
    }
}

pub fn webhook(w: &outbox::WebhookRow) -> c::WebhookDto {
    c::WebhookDto {
        id: w.id,
        name: w.name.clone(),
        url: w.url.clone(),
        events: w.events.clone(),
        active: w.active,
        secret_version: w.secret_version,
        allow_private_network: w.allow_private_network,
        created_at: w.created_at,
    }
}

pub fn delivery(d: outbox::DeliveryRow) -> c::WebhookDeliveryDto {
    c::WebhookDeliveryDto {
        id: d.id,
        webhook_id: d.webhook_id,
        event_id: d.event_id,
        event_type: d.event_type,
        status: d.status,
        attempts: d.attempts,
        last_status_code: d.last_status_code,
        last_error: d.last_error,
        next_attempt_at: d.next_attempt_at,
        created_at: d.created_at,
        delivered_at: d.delivered_at,
    }
}

pub fn publication_request(r: workflow::PublicationRequestRow) -> c::PublicationRequestDto {
    c::PublicationRequestDto {
        id: r.id,
        content_id: r.item_id,
        content_name: r.item_name,
        locale: r.locale,
        revision: r.revision_number,
        revision_id: r.revision_id,
        content_hash: r.content_hash,
        requested_by_kind: r.requested_by_kind,
        requested_by: r.requested_label,
        note: r.note,
        status: r.status,
        decided_at: r.decided_at,
        expires_at: r.expires_at,
        created_at: r.created_at,
    }
}
