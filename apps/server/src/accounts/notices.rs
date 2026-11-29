//! Announcements: what an admin may write, and how each audience sees one. Pure.

use serde::Serialize;

use super::{clock, model, store::Announcement};

pub const LEVELS: [&str; 4] = ["info", "update", "warning", "urgent"];
pub const TITLE_LIMIT: usize = 160;
pub const MESSAGE_LIMIT: usize = 2000;

pub fn level_or_info(level: &str) -> &'static str {
    LEVELS
        .iter()
        .find(|known| **known == level)
        .copied()
        .unwrap_or("info")
}

/// A title or message as it will be stored, or the reason it cannot be.
pub fn clean_title(raw: &str) -> Result<String, &'static str> {
    let title = model::clean_text(raw, TITLE_LIMIT);
    if title.is_empty() {
        Err("Vui lòng nhập tiêu đề thông báo.")
    } else {
        Ok(title)
    }
}

pub fn clean_message(raw: &str) -> Result<String, &'static str> {
    // Messages keep their line breaks; only other control characters go.
    let message: String = raw
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MESSAGE_LIMIT)
        .collect();
    if message.trim().is_empty() {
        Err("Vui lòng nhập nội dung thông báo.")
    } else {
        Ok(message.trim_end().to_owned())
    }
}

/// As listeners receive it.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ListenerView {
    pub id: String,
    pub title: String,
    pub message: String,
    pub level: String,
    pub target_user_id: Option<String>,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: String,
}

impl From<&Announcement> for ListenerView {
    fn from(item: &Announcement) -> Self {
        Self {
            id: item.id.clone(),
            title: item.title.clone(),
            message: item.message.clone(),
            level: level_or_info(&item.level).to_owned(),
            target_user_id: item.target_user_id.clone(),
            is_active: item.is_active,
            created_by: item.created_by.clone(),
            created_at: clock::iso(item.created_at),
        }
    }
}

/// For anyone, signed in or not: no audience, no author.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PublicView {
    pub id: String,
    pub title: String,
    pub message: String,
    pub level: String,
    pub created_at: String,
}

impl From<&Announcement> for PublicView {
    fn from(item: &Announcement) -> Self {
        Self {
            id: item.id.clone(),
            title: item.title.clone(),
            message: item.message.clone(),
            level: level_or_info(&item.level).to_owned(),
            created_at: clock::iso(item.created_at),
        }
    }
}

/// For the admin pages: who has read it, too.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AdminView {
    #[serde(flatten)]
    pub item: ListenerView,
    pub read_count: usize,
    pub read_user_ids: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_levels_read_as_info() {
        assert_eq!(level_or_info("urgent"), "urgent");
        assert_eq!(level_or_info("maintenance"), "info");
    }

    #[test]
    fn messages_keep_their_lines_and_lose_other_control_characters() {
        assert_eq!(
            clean_message("  Dòng 1\nDòng 2\u{7}  ").unwrap(),
            "Dòng 1\nDòng 2"
        );
        assert!(clean_message(" \n ").is_err());
        assert!(clean_title("   ").is_err());
        assert_eq!(
            clean_message(&"a".repeat(3000)).unwrap().len(),
            MESSAGE_LIMIT
        );
    }
}
