//! Accounts as stored, and the rules for what may be stored. Pure.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Admin,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Admin => "admin",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "user" => Some(Self::User),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pending,
    Approved,
    Rejected,
    Suspended,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Suspended => "suspended",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "pending" => Some(Self::Pending),
            "approved" => Some(Self::Approved),
            "rejected" => Some(Self::Rejected),
            "suspended" => Some(Self::Suspended),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: String,
    /// The account named by `ADMIN_USERNAME`: signs in with a name, cannot be
    /// deleted, demoted or suspended from the admin pages.
    pub is_owner: bool,
    pub email: Option<String>,
    pub username: Option<String>,
    pub full_name: String,
    pub role: Role,
    pub status: Status,
    pub note: String,
    pub reject_reason: String,
    pub password_hash: Option<String>,
    pub created_at: i64,
    pub last_sign_in_at: Option<i64>,
}

impl User {
    /// The name to show: the full name, the sign-in name, or the start of the address.
    pub fn display_name(&self) -> String {
        let full = self.full_name.trim();
        if !full.is_empty() {
            return full.to_owned();
        }
        if let Some(name) = self.username.as_deref().filter(|name| !name.is_empty()) {
            return name.to_owned();
        }
        self.email
            .as_deref()
            .and_then(|email| email.split('@').next())
            .filter(|part| !part.is_empty())
            .unwrap_or("Người dùng Musify")
            .to_owned()
    }

    pub fn is_admin(&self) -> bool {
        self.role == Role::Admin
    }
}

/// Lower-cases and checks an address as Express did: something@something.something,
/// no spaces, 5–200 characters.
pub fn clean_email(raw: &str) -> Option<String> {
    let email = raw.trim().to_lowercase();
    let length = email.chars().count();
    if !(5..=200).contains(&length) || email.chars().any(char::is_whitespace) {
        return None;
    }
    let (local, domain) = email.split_once('@')?;
    if local.is_empty() || domain.contains('@') {
        return None;
    }
    let dotted = domain
        .char_indices()
        .any(|(index, c)| c == '.' && index > 0 && index + 1 < domain.len());
    dotted.then_some(email)
}

/// Trims, drops control characters and keeps at most `max` characters.
pub fn clean_text(raw: &str, max: usize) -> String {
    raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(max)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

pub const NAME_LIMIT: usize = 120;
pub const NOTE_LIMIT: usize = 300;

/// Ids the server hands out: UUIDs for accounts. Anything else in a path is refused early.
pub fn is_safe_id(id: &str) -> bool {
    (4..=80).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_lower_cased_and_checked_like_express() {
        assert_eq!(
            clean_email("  An@Example.VN "),
            Some("an@example.vn".into())
        );
        assert_eq!(clean_email("a@b.c"), Some("a@b.c".into()));
        for bad in [
            "", "a@b", "a b@c.d", "@b.cd", "a@.cd", "a@bc.", "a@b@c.d", "abc",
        ] {
            assert_eq!(clean_email(bad), None, "{bad}");
        }
    }

    #[test]
    fn text_is_trimmed_cut_and_freed_of_control_characters() {
        assert_eq!(clean_text("  Hữu\u{0}  Huỳnh \n", 120), "Hữu   Huỳnh");
        assert_eq!(clean_text("Nguyễn Văn A", 6), "Nguyễn");
        assert_eq!(clean_text("ab cd", 3), "ab");
    }

    #[test]
    fn display_names_fall_back_in_order() {
        let mut user = User {
            id: "u".into(),
            is_owner: false,
            email: Some("lan.anh@example.vn".into()),
            username: None,
            full_name: "  ".into(),
            role: Role::User,
            status: Status::Approved,
            note: String::new(),
            reject_reason: String::new(),
            password_hash: None,
            created_at: 0,
            last_sign_in_at: None,
        };
        assert_eq!(user.display_name(), "lan.anh");
        user.username = Some("admin".into());
        assert_eq!(user.display_name(), "admin");
        user.full_name = "Lan Anh".into();
        assert_eq!(user.display_name(), "Lan Anh");
    }

    #[test]
    fn safe_ids_are_uuid_like() {
        assert!(is_safe_id("0b9f7c1e-5a2d-4c3b-9e8f-1a2b3c4d5e6f"));
        assert!(!is_safe_id("admin:admin"));
        assert!(!is_safe_id("../etc"));
        assert!(!is_safe_id("abc"));
    }
}
