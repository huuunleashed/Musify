//! Announcements from the admins, as listeners receive them (`apps/web/src/account/notices.ts`,
//! `noticeStore.ts` and `features/notices/`): the unread ones for the signed-in account, shown
//! one at a time as they arrive and kept in the bell's list, and the maintenance notice for
//! everyone, signed in or not. The bell, the list, the dialog, the page and the banner are
//! `views/notices/`.
//!
//! Unread notices are asked for once a minute while the window is in front, and whenever it
//! comes back to the front. The public feed (notices for everyone, readable without an account)
//! is asked for less often: it is only read for a maintenance notice, which should reach people
//! who are signed out too.
//!
//! Maintenance is not a level of its own: the server only accepts four, so a maintenance notice
//! carries a tag in its title (the old app's convention, kept so its notices still read
//! correctly). The tag helpers and the levels are the admin page's (`admin::model`).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::{Tx, Waker};
use serde_json::{Value, json};

use crate::account::model::parse_iso_ms;
use crate::admin::model::{Level, is_maintenance, notice_title, without_tags};
use crate::api::{Api, ApiError};
use crate::app::State;
use crate::conclude::periods::Period;

const UNREAD_EVERY: Duration = Duration::from_secs(60);
const PUBLIC_EVERY: Duration = Duration::from_secs(5 * 60);

/// What the server sends of a notice, as a listener reads it (`Notice`).
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: String,
    pub title: String,
    pub message: String,
    pub level: Level,
    /// Milliseconds, or `None` when the server did not say.
    pub created_at: Option<i64>,
    /// `None` for everyone.
    pub target_user_id: Option<String>,
}

impl Notice {
    /// The title to show: tags removed, and a fallback for a maintenance notice without one.
    pub fn shown_title(&self) -> String {
        notice_title(&self.title, &self.message)
    }

    /// The words, without any tag.
    pub fn shown_message(&self) -> String {
        without_tags(&self.message)
    }

    pub fn is_maintenance(&self) -> bool {
        is_maintenance(&self.title, &self.message)
    }

    /// Where a Conclude notice leads: the listener's own Conclude for that year
    /// (`concludeLink`).
    pub fn conclude(&self) -> Option<Period> {
        conclude_year_of(&self.title).map(Period::Year)
    }
}

pub fn parse_notice(raw: &Value) -> Option<Notice> {
    let text = |key: &str| {
        raw.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let id = text("id");
    if id.is_empty() {
        return None;
    }
    let level = Level::ALL
        .into_iter()
        .find(|l| raw.get("level").and_then(Value::as_str) == Some(l.wire()))
        .unwrap_or(Level::Info);
    let target = text("targetUserId");
    Some(Notice {
        id,
        title: text("title"),
        message: text("message"),
        level,
        created_at: raw
            .get("createdAt")
            .and_then(Value::as_str)
            .and_then(parse_iso_ms),
        target_user_id: (!target.is_empty()).then_some(target),
    })
}

/// The `announcements` list of a server answer; what does not parse is skipped.
pub fn parse_notices(raw: &Value) -> Vec<Notice> {
    raw.get("announcements")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_notice)
        .collect()
}

/// The year a Conclude notice is about. The server titles them "Musify Conclude · Tổng kết năm
/// 2026 của …" ("Musify Wrap-Up · …" before the rename), or "… · Hành trình âm nhạc của …" for
/// all time, which has no page of its own and so no year (`concludeYearOf`).
pub fn conclude_year_of(title: &str) -> Option<i32> {
    if !(title.starts_with("Musify Conclude") || title.starts_with("Musify Wrap-Up")) {
        return None;
    }
    // `/năm (\d{4})/`: the first "năm " that is followed by four numerals.
    title.match_indices("năm ").find_map(|(at, word)| {
        let numerals: String = title[at + word.len()..]
            .chars()
            .take_while(char::is_ascii_digit)
            .take(4)
            .collect();
        (numerals.len() == 4)
            .then(|| numerals.parse().ok())
            .flatten()
    })
}

/// "7 tháng 11" (`{ day: 'numeric', month: 'long' }` in `vi-VN`).
pub fn day_month(ms: i64) -> String {
    let at = rune::LocalTime::at(ms);
    format!("{} tháng {}", at.day, at.month)
}

/// "28 tháng 11, 16:52": the combined format reads "lúc 16:52 28 tháng 11".
pub fn when(ms: i64) -> String {
    format!(
        "{}, {}",
        day_month(ms),
        crate::account::model::format_clock(ms)
    )
}

// ---------------------------------------------------------------- the server

impl Api {
    pub fn unread_notices(&self) -> Result<Vec<Notice>, ApiError> {
        let raw: Value = self.get("/announcements/unread", &[])?;
        Ok(parse_notices(&raw))
    }

    pub fn public_notices(&self) -> Result<Vec<Notice>, ApiError> {
        let raw: Value = self.get("/announcements/public", &[])?;
        Ok(parse_notices(&raw))
    }

    pub fn read_notice(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/announcements/{}/read", crate::api::encode(id));
        self.post::<_, Value>(&path, &json!({}), None).map(|_| ())
    }
}

// ---------------------------------------------------------------- what is kept

/// What a worker hands back; `None` where the poll failed: what was shown stays, a failed poll
/// says nothing about the notices.
enum Outcome {
    /// The unread list for the account that asked.
    Unread(Option<String>, Option<Vec<Notice>>),
    Public(Option<Vec<Notice>>),
}

#[derive(Default)]
pub struct Notices {
    /// Waiting for the signed-in account, newest first.
    pub unread: Vec<Notice>,
    /// Put off with "Để sau": not shown again this session, still in the list.
    snoozed: Vec<String>,
    /// The newest maintenance notice for everyone, if one is active.
    pub maintenance: Option<Notice>,
    /// Maintenance notices hidden for this session.
    hidden: Vec<String>,
    /// Marked read here and not yet confirmed: a poll in flight must not bring them back.
    read_here: HashSet<String>,
    /// The bell's list is open.
    pub popover: bool,
    /// Whose `unread` these are.
    user: Option<String>,
    unread_asked: Option<Instant>,
    public_asked: Option<Instant>,
    unread_in_flight: bool,
    public_in_flight: bool,
    was_active: bool,
    inbox: Arc<Mutex<Vec<Outcome>>>,
    waker: Option<Waker>,
}

impl Notices {
    pub fn setup(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Runs `work` on a worker; the outcome it makes, if any, comes back through [`poll`].
    fn run(&self, api: &Api, work: impl FnOnce(Api) -> Option<Outcome> + Send + 'static) {
        let (api, inbox, waker) = (api.clone(), self.inbox.clone(), self.waker.clone());
        let _ = rune::task::spawn("musify-notices", move || {
            let outcome = work(api);
            if let Some(outcome) = outcome
                && let Ok(mut list) = inbox.lock()
            {
                list.push(outcome);
            }
            if let Some(w) = &waker {
                w();
            }
        });
    }

    /// The unread ones not put off: what the dialog shows, one at a time.
    pub fn waiting(&self) -> Vec<&Notice> {
        self.unread
            .iter()
            .filter(|n| !self.snoozed.contains(&n.id))
            .collect()
    }

    /// The notice the dialog is about, if any.
    pub fn dialog(&self) -> Option<&Notice> {
        self.waiting().into_iter().next()
    }

    /// The maintenance notice, unless it was hidden for this session.
    pub fn banner(&self) -> Option<&Notice> {
        self.maintenance
            .as_ref()
            .filter(|n| !self.hidden.contains(&n.id))
    }

    /// Someone else signed in, or no one: nothing of the last account is kept.
    fn reset(&mut self) {
        self.read_here.clear();
        self.unread.clear();
        self.snoozed.clear();
        self.popover = false;
        self.unread_asked = None;
    }

    /// A notice put off, until the app is opened again.
    pub fn snooze(&mut self, id: &str) {
        if !self.snoozed.iter().any(|s| s == id) {
            self.snoozed.push(id.to_owned());
        }
    }

    pub fn hide(&mut self, id: &str) {
        if !self.hidden.iter().any(|s| s == id) {
            self.hidden.push(id.to_owned());
        }
    }

    /// The unread answer of `asker`, for `current` to keep or drop: someone else signing in
    /// meanwhile makes it not theirs.
    fn take_unread(&mut self, asker: &Option<String>, list: Vec<Notice>) {
        if *asker != self.user {
            return;
        }
        self.unread = list
            .into_iter()
            .filter(|n| !self.read_here.contains(&n.id))
            .collect();
    }

    fn take_public(&mut self, list: Vec<Notice>) {
        self.maintenance = list.into_iter().find(Notice::is_maintenance);
    }

    fn forget(&mut self, id: &str) {
        self.read_here.insert(id.to_owned());
        self.unread.retain(|n| n.id != id);
    }
}

/// Whether a dialog or the bell's list is over the page: the page's keys leave it alone.
pub fn covers_page(s: &State) -> bool {
    s.notices.popover || s.notices.dialog().is_some()
}

/// "Đã đọc": marks one read, here at once and on the server.
pub fn mark_read(s: &mut State, id: &str) {
    s.notices.forget(id);
    let id = id.to_owned();
    // Hidden for this session; the server asks again next time if it did not hear.
    s.notices.run(&s.api, move |api| {
        let _ = api.read_notice(&id);
        None
    });
}

/// "Đánh dấu tất cả là đã đọc".
pub fn mark_all_read(s: &mut State) {
    let ids: Vec<String> = s.notices.unread.iter().map(|n| n.id.clone()).collect();
    for id in &ids {
        s.notices.read_here.insert(id.clone());
    }
    s.notices.unread.clear();
    s.notices.run(&s.api, move |api| {
        for id in &ids {
            let _ = api.read_notice(id);
        }
        None
    });
}

/// Toggles the bell's list.
pub fn toggle_popover(s: &mut State) {
    s.notices.popover = !s.notices.popover;
}

/// Whether it is time to ask again, as of `now`; if not and nothing is on its way, asks the
/// window to wake when it is. Marks the asking.
fn due(
    asked: &mut Option<Instant>,
    busy: bool,
    every: Duration,
    now: Instant,
    tx: &mut Tx,
) -> bool {
    if busy {
        return false;
    }
    match *asked {
        Some(at) if now.duration_since(at) < every => {
            tx.wake_after(every - now.duration_since(at));
            false
        }
        _ => {
            *asked = Some(now);
            true
        }
    }
}

/// Runs at the start of a frame: asks on its schedule, takes what workers made.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;
    let now = Instant::now();
    let user = s
        .account
        .user
        .as_ref()
        .map(|u| u.id.clone())
        .filter(|id| !id.is_empty());
    if user != s.notices.user {
        s.notices.reset();
        s.notices.user = user.clone();
        changed = true;
    }
    // Back in front: both lists are asked again at once.
    if s.window_active && !s.notices.was_active {
        s.notices.unread_asked = None;
        s.notices.public_asked = None;
    }
    s.notices.was_active = s.window_active;

    if s.window_active {
        let api = s.api.clone();
        let n = &mut s.notices;
        if user.is_some()
            && due(
                &mut n.unread_asked,
                n.unread_in_flight,
                UNREAD_EVERY,
                now,
                tx,
            )
        {
            n.unread_in_flight = true;
            let asker = user.clone();
            n.run(&api, move |api| {
                Some(Outcome::Unread(asker, api.unread_notices().ok()))
            });
        }
        if due(
            &mut n.public_asked,
            n.public_in_flight,
            PUBLIC_EVERY,
            now,
            tx,
        ) {
            n.public_in_flight = true;
            n.run(&api, |api| Some(Outcome::Public(api.public_notices().ok())));
        }
    }

    let arrived: Vec<Outcome> = s
        .notices
        .inbox
        .lock()
        .map(|mut l| std::mem::take(&mut *l))
        .unwrap_or_default();
    for outcome in arrived {
        changed = true;
        match outcome {
            Outcome::Unread(asker, list) => {
                s.notices.unread_in_flight = false;
                if let Some(list) = list {
                    s.notices.take_unread(&asker, list);
                }
            }
            Outcome::Public(list) => {
                s.notices.public_in_flight = false;
                if let Some(list) = list {
                    s.notices.take_public(list);
                }
            }
        }
    }
    changed
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)] // a test sets a field or two of a default store
mod tests {
    use super::*;
    use serde_json::json;

    fn notice(id: &str, title: &str) -> Notice {
        parse_notice(&json!({ "id": id, "title": title })).unwrap()
    }

    #[test]
    fn a_server_row_is_read_and_an_unknown_level_is_information() {
        let n = parse_notice(&json!({
            "id": "n1", "title": "Xin chào", "message": "Nội dung", "level": "maintenance",
            "createdAt": "2026-11-28T08:00:00.000Z", "targetUserId": null
        }))
        .unwrap();
        assert_eq!(
            n,
            Notice {
                id: "n1".into(),
                title: "Xin chào".into(),
                message: "Nội dung".into(),
                level: Level::Info,
                created_at: Some(1_795_852_800_000),
                target_user_id: None,
            }
        );
    }

    #[test]
    fn rows_without_an_id_are_skipped() {
        let list = parse_notices(&json!({
            "announcements": [{ "title": "x" }, { "id": "a", "level": "urgent" }]
        }));
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].id.as_str(), list[0].level), ("a", Level::Urgent));
        assert!(list[0].created_at.is_none() && list[0].target_user_id.is_none());
        assert!(parse_notices(&Value::Null).is_empty());
    }

    #[test]
    fn a_conclude_notice_names_its_year_old_titles_included() {
        assert_eq!(
            conclude_year_of("Musify Conclude · Tổng kết năm 2026 của Hữu"),
            Some(2026)
        );
        assert_eq!(
            conclude_year_of("Musify Wrap-Up · Tổng kết năm 2025 của Hữu"),
            Some(2025)
        );
        assert_eq!(
            conclude_year_of("Musify Wrap-Up · Hành trình âm nhạc của Hữu"),
            None
        );
        assert_eq!(conclude_year_of("Cập nhật năm 2026"), None);
        assert_eq!(conclude_year_of("Musify Conclude · năm 26"), None);
        let n = notice("a", "Musify Conclude · Tổng kết năm 2026 của An");
        assert_eq!(n.conclude(), Some(Period::Year(2026)));
    }

    #[test]
    fn maintenance_shows_without_its_tags_and_with_a_title_even_without_one() {
        let n = parse_notice(&json!({
            "id": "m", "title": "[[maintenance]]", "message": "[[maintenance:lock]] Bảo trì tối nay"
        }))
        .unwrap();
        assert!(n.is_maintenance());
        assert_eq!(n.shown_title(), "Hệ thống đang bảo trì");
        assert_eq!(n.shown_message(), "Bảo trì tối nay");
    }

    #[test]
    fn a_notice_put_off_stays_in_the_list_but_not_in_the_dialog() {
        let mut n = Notices::default();
        n.unread = vec![notice("a", "A"), notice("b", "B")];
        assert_eq!(n.dialog().map(|x| x.id.as_str()), Some("a"));
        n.snooze("a");
        n.snooze("a");
        assert_eq!(n.dialog().map(|x| x.id.as_str()), Some("b"));
        assert_eq!(n.unread.len(), 2);
        assert_eq!(n.snoozed.len(), 1);
        n.snooze("b");
        assert!(n.dialog().is_none());
    }

    #[test]
    fn a_notice_read_here_does_not_come_back_with_a_poll_still_in_flight() {
        let mut n = Notices::default();
        n.user = Some("u1".into());
        n.unread = vec![notice("a", "A"), notice("b", "B")];
        n.forget("a");
        assert_eq!(n.unread.len(), 1);
        n.take_unread(&Some("u1".into()), vec![notice("a", "A"), notice("b", "B")]);
        let ids: Vec<&str> = n.unread.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["b"]);
    }

    #[test]
    fn an_answer_for_another_account_is_not_kept() {
        let mut n = Notices::default();
        n.user = Some("u2".into());
        n.take_unread(&Some("u1".into()), vec![notice("a", "A")]);
        assert!(n.unread.is_empty());
        n.take_unread(&Some("u2".into()), vec![notice("a", "A")]);
        assert_eq!(n.unread.len(), 1);
    }

    #[test]
    fn signing_out_or_in_as_someone_else_forgets_the_last_accounts() {
        let mut n = Notices::default();
        n.unread = vec![notice("a", "A")];
        n.forget("x");
        n.snooze("a");
        n.popover = true;
        n.reset();
        assert!(n.unread.is_empty() && n.snoozed.is_empty() && !n.popover);
        assert!(n.read_here.is_empty());
    }

    #[test]
    fn the_banner_is_the_first_maintenance_notice_until_it_is_hidden() {
        let mut n = Notices::default();
        n.take_public(vec![
            notice("i", "Tin"),
            notice("m", "[[maintenance]] Nâng cấp"),
            notice("m2", "[[maintenance]] Khác"),
        ]);
        assert_eq!(n.banner().map(|x| x.id.as_str()), Some("m"));
        n.hide("m");
        assert!(n.banner().is_none());
        // A new maintenance notice is a different one.
        n.take_public(vec![notice("m3", "[[maintenance]] Mới")]);
        assert_eq!(n.banner().map(|x| x.id.as_str()), Some("m3"));
        n.take_public(vec![notice("i", "Tin")]);
        assert!(n.banner().is_none());
    }

    #[test]
    fn a_moment_is_said_as_a_day_and_a_clock() {
        // 2026-11-28T08:00:00Z, read on the machine's clock: the day depends on it, the shape not.
        let said = when(1_795_852_800_000);
        assert!(
            said.contains(" tháng 11, ") || said.contains(" tháng 12, "),
            "{said}"
        );
        assert_eq!(said.matches(':').count(), 1);
    }
}
