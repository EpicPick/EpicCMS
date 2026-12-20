//! Opaque pagination cursors: base64url("<rfc3339 timestamp>|<uuid>").
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cursor {
    pub ts: OffsetDateTime,
    pub id: Uuid,
}

impl Cursor {
    pub fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(format!(
            "{}|{}",
            self.ts
                .format(&time::format_description::well_known::Rfc3339)
                .expect("database timestamp in RFC 3339 range"),
            self.id
        ))
    }

    pub fn decode(s: &str) -> Option<Self> {
        let raw = URL_SAFE_NO_PAD.decode(s.as_bytes()).ok()?;
        let text = String::from_utf8(raw).ok()?;
        let (ts, id) = text.split_once('|')?;
        Some(Cursor {
            ts: OffsetDateTime::parse(ts, &time::format_description::well_known::Rfc3339)
                .ok()?
                .to_offset(time::UtcOffset::UTC),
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
            ts: OffsetDateTime::now_utc(),
            id: Uuid::now_v7(),
        };
        let d = Cursor::decode(&c.encode()).unwrap();
        assert_eq!(d, c);
        assert!(Cursor::decode("garbage!").is_none());
        assert_eq!(page_size(Some(10_000), 20, 100), 100);
        assert_eq!(page_size(Some(0), 20, 100), 1);
    }
}
