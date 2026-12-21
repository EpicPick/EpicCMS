//! Preview protocol `epiccms.preview` version 1 (postMessage between the editor and the
//! site iframe). Mirrored in `packages/preview-bridge/src/protocol.ts`.
//!
//! Every message carries the protocol name, version and session id. Receivers check the
//! origin and source window before reading the payload.
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL: &str = "epiccms.preview";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Envelope {
    pub protocol: String,
    pub version: u32,
    pub session_id: String,
    #[serde(rename = "type")]
    pub kind: MessageType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(default)]
    pub payload: Value,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MessageType {
    /// site -> editor: handshake with site capabilities.
    BridgeReady,
    /// editor -> site: session, token, locale, document and UI configuration.
    EditorInit,
    /// editor -> site: select a block (tree click).
    SelectBlock,
    /// site -> editor: a block was clicked in the page.
    BlockSelected,
    /// editor -> site: hover highlight.
    HighlightBlock,
    /// editor -> site: scroll a block into view.
    ScrollToBlock,
    /// editor -> site: validated snapshot of the draft document.
    ContentUpdated,
    /// site -> editor: rendering acknowledged.
    RenderComplete,
    /// site -> editor: rendering failed.
    RenderError,
    /// site -> editor: request to navigate to another route of the site.
    Navigate,
    /// editor -> site: simulated viewport changed.
    ViewportChanged,
    /// site -> editor: a block is being dragged in the page.
    DragStarted,
    /// editor -> site: lists accepting the dragged block (also starts a library drag).
    DragTargets,
    /// editor -> site: pointer of a library drag, in page coordinates.
    DragMove,
    /// editor -> site: end of a library drag, dropped or cancelled.
    DragEnd,
    /// site -> editor: where the block was dropped.
    BlockDropped,
    /// site -> editor: toolbar button or shortcut (duplicate, save, delete, undo…).
    BlockCommand,
    /// site -> editor: a plain text was written in the page.
    TextEdited,
}

impl Envelope {
    pub fn new(session_id: impl Into<String>, kind: MessageType, payload: Value) -> Self {
        Self {
            protocol: PROTOCOL.into(),
            version: VERSION,
            session_id: session_id.into(),
            kind,
            request_id: None,
            payload,
        }
    }

    /// Structural check of an incoming message for a given session.
    pub fn is_valid_for(&self, session_id: &str) -> bool {
        self.protocol == PROTOCOL && self.version == VERSION && self.session_id == session_id
    }
}

/// Capabilities announced by the bridge in `bridge_ready`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BridgeCapabilities {
    #[serde(default)]
    pub space: Option<String>,
    #[serde(default)]
    pub site_blocks: Option<crate::SiteBlocks>,
    /// The site re-renders from `content_updated` snapshots without reloading.
    #[serde(default)]
    pub incremental: bool,
    #[serde(default)]
    pub bridge_version: String,
    #[serde(default)]
    pub framework: Option<String>,
    /// Optional abilities, e.g. `editing` (drag and drop, texts in place).
    #[serde(default)]
    pub features: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_shape() {
        let e = Envelope::new(
            "s1",
            MessageType::SelectBlock,
            serde_json::json!({"blockId": "b"}),
        );
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["protocol"], "epiccms.preview");
        assert_eq!(v["type"], "select_block");
        assert_eq!(v["sessionId"], "s1");
        assert!(e.is_valid_for("s1"));
        assert!(!e.is_valid_for("s2"));
        let bad: Result<Envelope, _> = serde_json::from_value(serde_json::json!({
            "protocol":"epiccms.preview","version":1,"sessionId":"s","type":"eval_js","payload":{}
        }));
        assert!(bad.is_err());
    }
}
