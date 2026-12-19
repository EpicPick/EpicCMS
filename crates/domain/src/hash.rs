//! Canonical hashing of JSON values (keys sorted by serde_json's default map).
use sha2::{Digest, Sha256};

/// SHA-256 hex digest of the canonical JSON serialisation of `value`.
/// `serde_json::Map` is a BTreeMap (no `preserve_order` feature), so keys are sorted.
pub fn json_sha256(value: &serde_json::Value) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    hex(&Sha256::digest(&bytes))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_order() {
        assert_eq!(
            json_sha256(&json!({"a":1,"b":2})),
            json_sha256(&json!({"b":2,"a":1}))
        );
        assert_ne!(json_sha256(&json!({"a":1})), json_sha256(&json!({"a":2})));
    }
}
