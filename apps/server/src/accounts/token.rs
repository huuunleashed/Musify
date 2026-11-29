//! Access tokens and the device cookie.
//!
//! A sign-in creates a **session** row. The browser keeps two things:
//!
//! - the **device cookie** (`musify_device_session`, HttpOnly, 180 days,
//!   renewed on use): `<session id>.<secret>`. Only a hash of the secret is
//!   stored, so a copy of the database cannot be used to sign in.
//! - an **access token** in memory, sent as `Authorization: Bearer`:
//!   `base64url(claims).base64url(HMAC-SHA256(key, first part))`, valid for a
//!   day. The key lives in the database, so a restart does not sign anyone out.
//!
//! A token is only as good as its session: every check also looks the session
//! up, so signing out elsewhere, a password change or a suspension takes effect
//! at once rather than when the token runs out.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

pub const ACCESS_TTL_SECONDS: i64 = 24 * 60 * 60;
pub const DEVICE_TTL_SECONDS: i64 = 180 * 24 * 60 * 60;
pub const DEVICE_COOKIE: &str = "musify_device_session";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    /// Session id.
    pub sid: String,
    /// User id.
    pub uid: String,
    /// Expiry, seconds since the epoch.
    pub exp: i64,
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    // The operating system's generator; nothing sensible can continue without it.
    getrandom::fill(&mut bytes).expect("the system random number generator is unavailable");
    bytes
}

pub fn random_id() -> String {
    hex::encode(random_bytes::<16>())
}

fn mac(key: &[u8]) -> HmacSha256 {
    // HMAC accepts keys of any length.
    <HmacSha256 as KeyInit>::new_from_slice(key).expect("HMAC takes any key length")
}

pub fn sign(key: &[u8], claims: &Claims) -> String {
    let body = serde_json::to_vec(claims).unwrap_or_default();
    let encoded = URL_SAFE_NO_PAD.encode(body);
    let mut signer = mac(key);
    signer.update(encoded.as_bytes());
    let signature = URL_SAFE_NO_PAD.encode(signer.finalize().into_bytes());
    format!("{encoded}.{signature}")
}

/// The claims of a token this server signed and that has not expired.
pub fn verify(key: &[u8], token: &str, now_seconds: i64) -> Option<Claims> {
    if token.len() > 1024 {
        return None;
    }
    let (encoded, signature) = token.split_once('.')?;
    let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
    let mut checker = mac(key);
    checker.update(encoded.as_bytes());
    checker.verify_slice(&signature).ok()?;
    let claims: Claims = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(encoded).ok()?).ok()?;
    (claims.exp > now_seconds).then_some(claims)
}

pub fn hash_secret(secret: &[u8]) -> Vec<u8> {
    Sha256::digest(secret).to_vec()
}

/// A new device cookie value and the hash to store for it.
pub fn new_device_secret(session_id: &str) -> (String, Vec<u8>) {
    let secret = random_bytes::<32>();
    (
        format!("{session_id}.{}", URL_SAFE_NO_PAD.encode(secret)),
        hash_secret(&secret),
    )
}

/// Splits a device cookie into its session id and the hash of its secret.
pub fn parse_device_cookie(value: &str) -> Option<(String, Vec<u8>)> {
    let (session_id, secret) = value.split_once('.')?;
    let well_formed = session_id.len() == 32 && session_id.bytes().all(|b| b.is_ascii_hexdigit());
    if !well_formed {
        return None;
    }
    let secret = URL_SAFE_NO_PAD.decode(secret).ok()?;
    (secret.len() == 32).then(|| (session_id.to_owned(), hash_secret(&secret)))
}

/// The value of one cookie in a `Cookie` header.
pub fn read_cookie<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key.trim() == name).then(|| value.trim())
    })
}

/// `Set-Cookie` for the device cookie. Partitioned and `SameSite=None` because
/// the web app may be served from another site than the server (GitHub Pages).
pub fn device_cookie(value: &str) -> String {
    format!(
        "{DEVICE_COOKIE}={value}; Path=/api; Max-Age={DEVICE_TTL_SECONDS}; HttpOnly; Secure; SameSite=None; Partitioned"
    )
}

pub fn clear_device_cookie() -> String {
    format!("{DEVICE_COOKIE}=; Path=/api; Max-Age=0; HttpOnly; Secure; SameSite=None; Partitioned")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims(exp: i64) -> Claims {
        Claims {
            sid: "s".repeat(32),
            uid: "user-1".into(),
            exp,
        }
    }

    #[test]
    fn a_signed_token_verifies_until_it_expires() {
        let token = sign(b"key", &claims(1_000));
        assert_eq!(verify(b"key", &token, 999), Some(claims(1_000)));
        assert_eq!(verify(b"key", &token, 1_000), None);
    }

    #[test]
    fn tokens_signed_with_another_key_or_altered_are_refused() {
        let token = sign(b"key", &claims(1_000));
        assert_eq!(verify(b"other", &token, 0), None);
        let (body, signature) = token.split_once('.').unwrap();
        let forged_body = URL_SAFE_NO_PAD.encode(br#"{"sid":"x","uid":"admin","exp":9999}"#);
        assert_eq!(
            verify(b"key", &format!("{forged_body}.{signature}"), 0),
            None
        );
        assert_eq!(verify(b"key", body, 0), None);
        assert_eq!(verify(b"key", "", 0), None);
    }

    #[test]
    fn device_cookies_round_trip_to_the_stored_hash() {
        let id = random_id();
        let (value, stored) = new_device_secret(&id);
        assert_eq!(parse_device_cookie(&value), Some((id, stored)));
    }

    #[test]
    fn malformed_device_cookies_are_refused() {
        for value in [
            "",
            "abc",
            "abc.def",
            &format!("{}.short", "a".repeat(32)),
            // Express's encrypted cookie: three parts.
            "aaaa.bbbb.cccc",
        ] {
            assert_eq!(parse_device_cookie(value), None, "{value}");
        }
    }

    #[test]
    fn cookies_are_read_by_exact_name() {
        let header = "theme=dark; musify_device_session=abc.def ; other=1";
        assert_eq!(read_cookie(header, DEVICE_COOKIE), Some("abc.def"));
        assert_eq!(read_cookie("xmusify_device_session=1", DEVICE_COOKIE), None);
    }
}
