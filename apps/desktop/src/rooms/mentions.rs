//! Addressing someone in the room's chat: finding the "@…" being typed and completing it
//! (`apps/web/src/rooms/mentions.ts`). Positions are byte offsets into the text, as a
//! `TextEdit` keeps its caret; the web's are UTF-16 units.

use super::protocol::Member;
use crate::browse::fold_text;

/// Longer than any display name the server accepts (60), so a real name is never cut off.
const MAX_QUERY_LENGTH: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionDraft {
    /// Byte index of the "@".
    pub start: usize,
    /// What has been typed after it, up to the caret. May contain spaces: names do.
    pub query: String,
}

/// The mention under the caret, if the listener is in the middle of typing one. An "@" only
/// starts a mention at the beginning of the text or after a space, so e-mail addresses are left
/// alone.
pub fn mention_at(text: &str, caret: usize) -> Option<MentionDraft> {
    let caret = caret.min(text.len());
    if !text.is_char_boundary(caret) {
        return None;
    }
    let before = &text[..caret];
    let start = before.rfind('@')?;
    if let Some(prev) = before[..start].chars().next_back()
        && !prev.is_whitespace()
    {
        return None;
    }
    let query = &before[start + 1..];
    if query.chars().count() > MAX_QUERY_LENGTH || query.starts_with(' ') || query.contains('\n') {
        return None;
    }
    Some(MentionDraft {
        start,
        query: query.to_owned(),
    })
}

/// Members the draft could mean, best match first: names that start with what was typed, then
/// names that contain it. Tone marks and case are ignored, so "ngu" finds "Người Nghe Thử". The
/// listener themself is never offered.
pub fn mention_candidates<'a>(
    members: &'a [Member],
    query: &str,
    self_id: Option<&str>,
    limit: usize,
) -> Vec<&'a Member> {
    let needle = fold_text(query.trim());
    let others = members.iter().filter(|m| Some(m.id()) != self_id);
    if needle.is_empty() {
        return others.take(limit).collect();
    }
    let others: Vec<&Member> = others.collect();
    // A whole name followed by a space is a finished mention, not a search: offering it again
    // would turn the next Enter into "pick" when the listener means "send".
    if query.ends_with(char::is_whitespace) && others.iter().any(|m| fold_text(m.name()) == needle)
    {
        return Vec::new();
    }
    let mut starts = Vec::new();
    let mut contains = Vec::new();
    for member in others {
        let name = fold_text(member.name());
        if name.starts_with(&needle) {
            starts.push(member);
        } else if name.contains(&needle) {
            contains.push(member);
        }
    }
    starts.into_iter().chain(contains).take(limit).collect()
}

/// Replaces the draft with the full name, and says where the caret belongs afterwards.
pub fn complete_mention(
    text: &str,
    draft: &MentionDraft,
    caret: usize,
    name: &str,
) -> (String, usize) {
    let inserted = format!("@{name} ");
    // The server reads "@Name" out of the text itself, so the name goes in whole.
    let caret = caret.min(text.len());
    let rest = text[caret..].strip_prefix(' ').unwrap_or(&text[caret..]);
    (
        format!("{}{}{}", &text[..draft.start], inserted, rest),
        draft.start + inserted.len(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::protocol::Person;
    use super::*;

    fn member(id: &str, name: &str) -> Member {
        Member {
            person: Person {
                id: id.into(),
                name: name.into(),
                avatar_url: None,
            },
            joined_at: 0.0,
            is_host: false,
        }
    }

    fn room() -> Vec<Member> {
        vec![
            member("me", "Hữu"),
            member("a", "Người Nghe Thử"),
            member("b", "Khách Thử"),
            member("c", "Nga"),
        ]
    }

    fn ids(found: Vec<&Member>) -> Vec<&str> {
        found.into_iter().map(Member::id).collect()
    }

    fn draft(start: usize, query: &str) -> Option<MentionDraft> {
        Some(MentionDraft {
            start,
            query: query.into(),
        })
    }

    #[test]
    fn finds_a_mention_being_typed_at_the_caret() {
        assert_eq!(mention_at("@Ng", 3), draft(0, "Ng"));
        // "chào " is six bytes: the à takes two.
        assert_eq!(mention_at("chào @Kh", 9), draft(6, "Kh"));
        assert_eq!(mention_at("@", 1), draft(0, ""));
    }

    #[test]
    fn follows_a_name_with_spaces_in_it() {
        let text = "ơi @Người Nghe";
        // "ơi " is four bytes: the ơ takes two.
        assert_eq!(mention_at(text, text.len()), draft(4, "Người Nghe"));
    }

    #[test]
    fn only_looks_at_what_is_before_the_caret() {
        assert_eq!(mention_at("@Nga ơi", 2), draft(0, "N"));
        assert_eq!(mention_at("xin chào @Nga", 4), None);
        // A caret inside a letter is no place for anything.
        assert_eq!(mention_at("@à", 2), None);
    }

    #[test]
    fn leaves_email_addresses_and_stray_signs_alone() {
        assert_eq!(mention_at("gửi a@b.c", "gửi a@b.c".len()), None);
        assert_eq!(mention_at("giá 5@ nhé", 7), None);
        assert_eq!(mention_at("@ rồi sao", "@ rồi sao".len()), None);
        assert_eq!(mention_at("không có gì", 5), None);
    }

    #[test]
    fn offers_everyone_else_before_anything_is_typed() {
        assert_eq!(
            ids(mention_candidates(&room(), "", Some("me"), 5)),
            ["a", "b", "c"]
        );
    }

    #[test]
    fn ignores_tone_marks_and_case_and_puts_names_that_start_with_it_first() {
        let r = room();
        assert_eq!(ids(mention_candidates(&r, "ng", Some("me"), 5)), ["a", "c"]);
        assert_eq!(
            ids(mention_candidates(&r, "THU", Some("me"), 5)),
            ["a", "b"]
        );
        assert_eq!(ids(mention_candidates(&r, "khach", Some("me"), 5)), ["b"]);
    }

    #[test]
    fn never_offers_the_listener_themself() {
        assert!(mention_candidates(&room(), "huu", Some("me"), 5).is_empty());
    }

    #[test]
    fn offers_nothing_once_a_name_is_written_out_and_followed_by_a_space() {
        let r = room();
        assert!(mention_candidates(&r, "Khách Thử ", Some("me"), 5).is_empty());
        assert!(mention_candidates(&r, "nga ", Some("me"), 5).is_empty());
        // Still typing a name that happens to be complete: keep offering it.
        assert_eq!(ids(mention_candidates(&r, "Nga", Some("me"), 5)), ["c"]);
        // A space inside a longer name is not the end of it.
        assert_eq!(ids(mention_candidates(&r, "Người ", Some("me"), 5)), ["a"]);
    }

    #[test]
    fn keeps_the_list_short() {
        assert_eq!(mention_candidates(&room(), "", Some("me"), 2).len(), 2);
    }

    #[test]
    fn writes_the_whole_name_and_puts_the_caret_after_it() {
        let text = "chào @Kh";
        let at = mention_at(text, text.len()).unwrap();
        let (done, caret) = complete_mention(text, &at, text.len(), "Khách Thử");
        assert_eq!(done, "chào @Khách Thử ");
        assert_eq!(caret, done.len());
    }

    #[test]
    fn keeps_what_came_after_the_caret_without_doubling_the_space() {
        let text = "@Ng ơi mở nhạc đi";
        let at = mention_at(text, 3).unwrap();
        let (done, caret) = complete_mention(text, &at, 3, "Nga");
        assert_eq!(done, "@Nga ơi mở nhạc đi");
        assert_eq!(caret, 5);
    }
}
