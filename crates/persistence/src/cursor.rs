//! Opaque pagination cursors: base64url("<rfc3339 timestamp>|<uuid>").
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cursor {
    pub ts: DateTime<Utc>,
    pub id: Uuid,
}

impl Cursor {
    pub fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(format!("{}|{}", self.ts.to_rfc3339(), self.id))
    }

    pub fn decode(s: &str) -> Option<Self> {
        let raw = URL_SAFE_NO_PAD.decode(s.as_bytes()).ok()?;
        let text = String::from_utf8(raw).ok()?;
        let (ts, id) = text.split_once('|')?;
        Some(Cursor {
            ts: DateTime::parse_from_rfc3339(ts).ok()?.with_timezone(&Utc),
            id: Uuid::parse_str(id).ok()?,
        })
    }
}

/// Clamps a requested page size.
pub fn page_size(requested: Option<i64>, default: i64, max: i64) -> i64 {
    requested.unwrap_or(default).clamp(1, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let c = Cursor {
            ts: Utc::now(),
            id: Uuid::now_v7(),
        };
        let d = Cursor::decode(&c.encode()).unwrap();
        assert_eq!(d.id, c.id);
        assert!(Cursor::decode("garbage!").is_none());
        assert_eq!(page_size(Some(10_000), 20, 100), 100);
        assert_eq!(page_size(Some(0), 20, 100), 1);
    }
}
