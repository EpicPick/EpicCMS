//! Visual review: Epic sees screenshots of what it proposes or of existing drafts.
//!
//! A headless Chromium-family browser installed on the host (`EPICCMS_REVIEW_BROWSER`)
//! opens `/assistant-review` on the CMS origin. The page reads a single-use ticket
//! from its URL fragment (never sent to the server in a URL, nor in logs or Referer),
//! exchanges it for a job, then either renders a staged proposal with the shared
//! renderer or frames the space's real website and drives it like the editor does
//! (preview session, short-lived token sent by postMessage only). The screenshot
//! goes back to the model as an image. Nothing is written.
use super::*;
use crate::preview;
use tokio::process::Command;

const TICKET_PREFIX: &str = "ecms_rev_";
const TICKET_TTL_SECS: i64 = 90;
const BROWSER_TIMEOUT_SECS: u64 = 45;
/// Virtual time given to the page to load, render and settle before the shot.
const SETTLE_MS: u32 = 9000;
/// Headless Chromium never lays a window out narrower than this: narrower pages are
/// rendered in a frame of their own width, and the shot is cropped to it.
const MIN_WINDOW_WIDTH: u32 = 500;

/// Width and height of the browser window.
fn viewport(name: Option<&str>) -> AppResult<(u32, u32)> {
    match name.unwrap_or("desktop") {
        "desktop" => Ok((1280, 1800)),
        "mobile" => Ok((390, 1600)),
        _ => Err(AppError::bad("viewport must be desktop or mobile")),
    }
}

/// Pending jobs by ticket hash, with their expiry.
type Jobs = HashMap<Vec<u8>, (OffsetDateTime, Value)>;

#[derive(Default)]
pub struct Tickets {
    inner: Mutex<Jobs>,
}

impl Tickets {
    fn issue(&self, job: Value) -> String {
        let ticket = new_token(TICKET_PREFIX);
        let now = OffsetDateTime::now_utc();
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, (exp, _)| *exp > now);
        map.insert(
            token_hash(&ticket),
            (now + Duration::seconds(TICKET_TTL_SECS), job),
        );
        ticket
    }

    /// Single use: the job is removed whether or not it has expired.
    pub fn redeem(&self, ticket: &str) -> AppResult<Value> {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match map.remove(&token_hash(ticket)) {
            Some((exp, job))
                if exp > OffsetDateTime::now_utc() && ticket.starts_with(TICKET_PREFIX) =>
            {
                Ok(job)
            }
            _ => Err(AppError::not_found("review ticket")),
        }
    }
}

/// Whether visual review is configured on this server.
pub fn available(app: &App) -> bool {
    app.review_browser.is_some()
}

async fn shoot(app: &App, mut job: Value, size: (u32, u32)) -> AppResult<Vec<u8>> {
    job["width"] = json!(size.0);
    let browser = app
        .review_browser
        .clone()
        .ok_or_else(|| AppError::bad("visual review is not configured (EPICCMS_REVIEW_BROWSER)"))?;
    let ticket = app.agent.tickets.issue(job);
    let dir = std::env::temp_dir().join(format!("epiccms-review-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).map_err(|e| AppError::Internal(e.to_string()))?;
    let shot = dir.join("shot.png");
    let url = format!(
        "{}/assistant-review#{ticket}",
        app.config.public_url.trim_end_matches('/')
    );
    let mut cmd = Command::new(browser.as_ref());
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--disable-sync",
        "--mute-audio",
        "--hide-scrollbars",
        "--force-prefers-reduced-motion",
        "--force-device-scale-factor=1",
    ])
    .args(app.review_no_sandbox.then_some("--no-sandbox"))
    .arg(format!("--user-data-dir={}", dir.join("profile").display()))
    .arg(format!(
        "--window-size={},{}",
        size.0.max(MIN_WINDOW_WIDTH),
        size.1
    ))
    .arg(format!("--virtual-time-budget={SETTLE_MS}"))
    .arg(format!("--screenshot={}", shot.display()))
    .arg(&url)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .kill_on_drop(true);
    let run = tokio::time::timeout(
        std::time::Duration::from_secs(BROWSER_TIMEOUT_SECS),
        cmd.status(),
    )
    .await;
    let png = std::fs::read(&shot);
    let _ = std::fs::remove_dir_all(&dir);
    match run {
        Err(_) => Err(AppError::Unavailable("the review browser timed out".into())),
        Ok(Err(e)) => Err(AppError::Unavailable(format!(
            "the review browser could not start: {e}"
        ))),
        Ok(Ok(_)) => crop(
            &png.map_err(|_| {
                AppError::Unavailable("the review browser produced no screenshot".into())
            })?,
            size,
        ),
    }
}

/// Keeps the top-left `size` of the screenshot (the frame of the requested width).
fn crop(png: &[u8], size: (u32, u32)) -> AppResult<Vec<u8>> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| AppError::Unavailable(format!("unreadable screenshot: {e}")))?;
    let (w, h) = (size.0.min(img.width()), size.1.min(img.height()));
    let cropped = img.crop_imm(0, 0, w, h).to_rgb8();
    // A uniform shot means nothing rendered: never let the model review a blank page.
    let first = cropped.get_pixel(0, 0);
    if cropped.pixels().all(|p| p == first) {
        return Err(AppError::Unavailable(
            "the page rendered blank: nothing to review".into(),
        ));
    }
    let mut out = std::io::Cursor::new(vec![]);
    cropped
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(out.into_inner())
}

/// Shows the shot in the admin's live view, exactly as the model receives it.
fn emit_shot(app: &App, session: Uuid, png: &[u8], label: String, view: Option<&str>) {
    use base64::Engine;
    app.agent.emit(
        session,
        json!({
            "type": "shot",
            "label": label,
            "viewport": view.unwrap_or("desktop"),
            "image": format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)),
        }),
    );
}

/// Screenshot of one page of the staged site proposal, with the shared renderer.
pub async fn proposal(
    app: &App,
    session: Uuid,
    path: &str,
    view: Option<&str>,
) -> AppResult<(Vec<u8>, String)> {
    let (_, access) = session_access(app, session).await?;
    access.require(Scope::ContentRead)?;
    let size = viewport(view)?;
    let site = {
        let map = app.agent.lock();
        map.get(&session)
            .and_then(|s| s.site.clone().or_else(|| s.preview.clone()))
            .ok_or_else(|| {
                AppError::bad("nothing is staged yet: propose a site, a page or changes first")
            })?
    };
    let page = site
        .pages
        .iter()
        .position(|p| p.key == path)
        .ok_or_else(|| {
            AppError::bad(format!(
                "{path} is not in the proposal; staged pages: {}",
                site.pages
                    .iter()
                    .map(|p| p.key.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })?;
    let faithful = site.theme.is_some() || access.space.preview_url.is_none();
    let png = shoot(
        app,
        json!({"kind":"snapshot","site":site,"page":page}),
        size,
    )
    .await?;
    emit_shot(
        app,
        session,
        &png,
        format!("Proposition · {}", site.pages[page].name),
        view,
    );
    let note = if faithful {
        "Rendered with the proposal's theme, as the preview and the HTML export show it."
    } else {
        "The connected website has its own design: this shows content and section order only, not the final look. Review the real pages with review_page once the drafts exist."
    };
    Ok((png, note.into()))
}

/// Screenshot of an existing draft: on the space's real website when it has a
/// preview URL (driven like the editor's preview), otherwise with the shared renderer.
pub async fn draft(
    app: &App,
    session: Uuid,
    content_id: Uuid,
    locale: Option<&str>,
    view: Option<&str>,
) -> AppResult<(Vec<u8>, String)> {
    let (actor, access) = session_access(app, session).await?;
    let size = viewport(view)?;
    let content = contents::get(app, &access, content_id, locale).await?;
    if access.space.preview_url.is_some() {
        let s = preview::create_session(
            app,
            &actor,
            &access,
            CreatePreviewSessionRequest {
                content_id,
                locale: Some(content.locale.clone()),
                campaign_id: None,
            },
        )
        .await?;
        let url = s.preview_url.clone().unwrap_or_default();
        let origin = epiccms_domain::text::url_origin(&url)
            .ok_or_else(|| AppError::bad("invalid preview URL"))?;
        let job = json!({
            "kind": "site",
            "previewUrl": url,
            "origin": origin,
            "sessionId": s.session_id,
            "init": {
                "token": s.token, "space": s.space, "contentId": content_id, "locale": s.locale,
                "revision": content.version, "apiBase": app.config.public_url.trim_end_matches('/'),
                "document": content.document, "selectedBlockId": null,
            },
        });
        let png = shoot(app, job, size).await?;
        emit_shot(app, session, &png, format!("Site · {}", content.name), view);
        return Ok((
            png,
            format!(
                "Draft {} as the connected website renders it, in a window {}px tall: sections sized to the screen height look taller than on a real screen.",
                s.path, size.1
            ),
        ));
    }
    // No website: the shared renderer, with the space's theme draft when there is one.
    let theme =
        match repo::active_path(&app.db, access.id(), &content.locale, site::THEME_PATH).await? {
            Some((id, _)) => contents::get(app, &access, id, Some(&content.locale))
                .await
                .ok()
                .map(|t| json!(t.document.fields)),
            None => None,
        };
    let fields = json!(content.document.fields);
    let assets = site::preview_assets(app, &access, &[&fields], &content.locale)
        .await
        .ok()
        .flatten();
    let preview = SitePreview {
        assets,
        name: access.space.name.clone(),
        tagline: String::new(),
        email: None,
        locale: content.locale.clone(),
        pages: vec![PageSample {
            key: content.path.clone(),
            name: content.name.clone(),
            fields: json!(content.document.fields),
        }],
        theme,
    };
    let png = shoot(
        app,
        json!({"kind":"snapshot","site":preview,"page":0}),
        size,
    )
    .await?;
    emit_shot(
        app,
        session,
        &png,
        format!("Brouillon · {}", content.name),
        view,
    );
    Ok((
        png,
        "No website is connected: rendered with the shared renderer and the space's theme.".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tickets_are_single_use_and_expire() {
        let t = Tickets::default();
        let ticket = t.issue(json!({"kind":"snapshot"}));
        assert!(ticket.starts_with(TICKET_PREFIX));
        assert_eq!(t.redeem(&ticket).unwrap()["kind"], "snapshot");
        assert!(t.redeem(&ticket).is_err(), "a ticket works once");
        assert!(t.redeem("ecms_rev_unknown").is_err());
        let old = t.issue(json!({}));
        t.inner
            .lock()
            .unwrap()
            .values_mut()
            .for_each(|(exp, _)| *exp = OffsetDateTime::now_utc() - Duration::seconds(1));
        assert!(t.redeem(&old).is_err(), "expired tickets are refused");
    }

    #[test]
    fn viewports_are_fixed() {
        assert_eq!(viewport(None).unwrap(), (1280, 1800));
        assert_eq!(viewport(Some("mobile")).unwrap().0, 390);
        assert!(viewport(Some("4k")).is_err());
    }
}
