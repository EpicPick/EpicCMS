//! Secrets: random tokens, hashing, password hashing, HMAC derivations.
use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use rand::RngExt;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

/// 256 bits of randomness, base64url (43 chars).
pub fn random_secret() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// New token with a kind prefix (`ecms_dlv_...`).
pub fn new_token(prefix: &str) -> String {
    format!("{prefix}{}", random_secret())
}

pub fn sha256(data: &[u8]) -> Vec<u8> {
    Sha256::digest(data).to_vec()
}

/// Hash used to store high-entropy tokens.
pub fn token_hash(token: &str) -> Vec<u8> {
    sha256(token.as_bytes())
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

/// Password policy: at least 12 characters, at most 256.
pub fn check_password_policy(pw: &str) -> Result<(), String> {
    let n = pw.chars().count();
    if n < 12 {
        return Err("password must contain at least 12 characters".into());
    }
    if n > 256 {
        return Err("password is too long".into());
    }
    Ok(())
}

/// Argon2id with default parameters (m=19 MiB, t=2, p=1), PHC string.
pub fn hash_password(pw: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(pw.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

pub fn verify_password(pw: &str, phc: &str) -> bool {
    match PasswordHash::new(phc) {
        Ok(parsed) => Argon2::default()
            .verify_password(pw.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Dummy verification to equalise timing when the user does not exist.
pub fn burn_password_check(pw: &str) {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let h = DUMMY.get_or_init(|| hash_password("dummy-password-for-timing").unwrap_or_default());
    let _ = verify_password(pw, h);
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac =
        <HmacSha256 as KeyInit>::new_from_slice(key).expect("hmac accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

/// Webhook signing secret, derived from the server key (never stored).
pub fn webhook_secret(server_key: &[u8], webhook_id: uuid::Uuid, version: i32) -> String {
    let raw = hmac_sha256(
        server_key,
        format!("webhook:{webhook_id}:{version}").as_bytes(),
    );
    format!("whsec_{}", URL_SAFE_NO_PAD.encode(raw))
}

/// Signature header value: `t=<unix>,v1=<hex hmac(secret, "<t>.<body>")>`.
pub fn webhook_signature(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut data = format!("{timestamp}.").into_bytes();
    data.extend_from_slice(body);
    format!(
        "t={timestamp},v1={}",
        epiccms_domain::hash::hex(&hmac_sha256(secret.as_bytes(), &data))
    )
}

/// Signed, expiring asset URL query (`exp` unix seconds).
pub fn asset_signature(server_key: &[u8], asset_id: uuid::Uuid, exp: i64) -> String {
    URL_SAFE_NO_PAD.encode(hmac_sha256(
        server_key,
        format!("asset:{asset_id}:{exp}").as_bytes(),
    ))
}

pub fn verify_asset_signature(
    server_key: &[u8],
    asset_id: uuid::Uuid,
    exp: i64,
    sig: &str,
) -> bool {
    exp > time::OffsetDateTime::now_utc().unix_timestamp()
        && constant_time_eq(
            asset_signature(server_key, asset_id, exp).as_bytes(),
            sig.as_bytes(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords() {
        let h = hash_password("correct horse battery").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("correct horse battery", &h));
        assert!(!verify_password("wrong", &h));
        assert!(check_password_policy("short").is_err());
    }

    #[test]
    fn tokens_and_signatures() {
        let t = new_token("ecms_mcp_");
        assert!(t.starts_with("ecms_mcp_") && t.len() == 9 + 43);
        assert_ne!(new_token("x"), new_token("x"));
        let id = uuid::Uuid::now_v7();
        let s1 = webhook_secret(b"k", id, 1);
        assert_ne!(s1, webhook_secret(b"k", id, 2));
        let sig = webhook_signature(&s1, 1700000000, b"{}");
        assert!(sig.starts_with("t=1700000000,v1="));
        let exp = time::OffsetDateTime::now_utc().unix_timestamp() + 60;
        let a = asset_signature(b"k", id, exp);
        assert!(verify_asset_signature(b"k", id, exp, &a));
        assert!(!verify_asset_signature(
            b"k",
            id,
            exp - 120,
            &asset_signature(b"k", id, exp - 120)
        ));
        assert!(!verify_asset_signature(b"other", id, exp, &a));
    }
}
