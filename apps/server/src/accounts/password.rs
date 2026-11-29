//! Password hashing. New hashes are Argon2id PHC strings. Accounts carried
//! over from Express keep their `scrypt$<salt>$<hash>` until their owner next
//! signs in, when the hash is replaced (`needs_upgrade`).
//!
//! Both are slow on purpose; call these from the blocking pool.

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use subtle::ConstantTimeEq;

pub const MIN_LENGTH: usize = 8;
pub const MAX_LENGTH: usize = 128;

/// What a new password must satisfy, as the message to show, or `None` if it does.
pub fn problem(password: &str) -> Option<String> {
    let length = password.chars().count();
    if length < MIN_LENGTH {
        return Some(format!("Mật khẩu cần ít nhất {MIN_LENGTH} ký tự."));
    }
    if length > MAX_LENGTH {
        return Some(format!("Mật khẩu dài tối đa {MAX_LENGTH} ký tự."));
    }
    None
}

pub fn hash(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| error.to_string())
}

pub fn verify(password: &str, stored: &str) -> bool {
    if let Some(rest) = stored.strip_prefix("scrypt$") {
        return verify_express_scrypt(password, rest);
    }
    PasswordHash::new(stored).is_ok_and(|parsed| {
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
}

/// Whether a stored hash should be replaced with a current one after a
/// successful sign-in.
pub fn needs_upgrade(stored: &str) -> bool {
    !stored.starts_with("$argon2id$")
}

/// Express's format: `crypto.scryptSync(password, saltHex, 64)` with Node's
/// defaults (N = 2^14, r = 8, p = 1). The salt is the hex text itself, not
/// the bytes it spells.
fn verify_express_scrypt(password: &str, rest: &str) -> bool {
    let Some((salt, expected_hex)) = rest.split_once('$') else {
        return false;
    };
    let Ok(expected) = hex::decode(expected_hex) else {
        return false;
    };
    if expected.len() != 64 {
        return false;
    }
    let Ok(params) = scrypt::Params::new(14, 8, 1) else {
        return false;
    };
    let mut derived = [0u8; 64];
    if scrypt::scrypt(password.as_bytes(), salt.as_bytes(), &params, &mut derived).is_err() {
        return false;
    }
    derived.ct_eq(expected.as_slice()).into()
}

/// A hash to check against when there is no account, so a wrong address takes
/// as long to refuse as a wrong password.
pub fn decoy() -> &'static str {
    static DECOY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DECOY.get_or_init(|| hash("not a real password").unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by Node: `crypto.scryptSync('correct horse', salt, 64)`.
    const EXPRESS_HASH: &str = "scrypt$00112233445566778899aabbccddeeff$3e19ebeabf15ad17c24de695284e79441c0d80c6d98b95a3c052c58a0d57b09f83b0742a5805af28a0b5bbcf673af62819b91eb830a104fb0bb42def767f52aa";

    #[test]
    fn express_hashes_still_verify() {
        assert!(verify("correct horse", EXPRESS_HASH));
        assert!(!verify("correct horse!", EXPRESS_HASH));
        assert!(needs_upgrade(EXPRESS_HASH));
    }

    #[test]
    fn new_hashes_are_argon2id_and_verify() {
        let stored = hash("a long passphrase").unwrap();
        assert!(stored.starts_with("$argon2id$"));
        assert!(verify("a long passphrase", &stored));
        assert!(!verify("a long passphrase ", &stored));
        assert!(!needs_upgrade(&stored));
    }

    #[test]
    fn malformed_hashes_never_verify() {
        for stored in [
            "",
            "scrypt$",
            "scrypt$salt",
            "scrypt$salt$nothex",
            "scrypt$salt$abcd",
            "plain",
        ] {
            assert!(!verify("anything", stored), "{stored}");
        }
    }

    #[test]
    fn length_rules_count_characters_not_bytes() {
        assert!(problem("short").is_some());
        // Eight Vietnamese letters are more than eight bytes but eight characters.
        assert!(problem("mậtkhẩuđ").is_none());
        assert!(problem(&"x".repeat(129)).is_some());
    }
}
