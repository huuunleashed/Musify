//! Keeps the library in step with the account (`apps/web/src/sync/engine.ts`), through the
//! same document the web app syncs (`/api/me/sync/library`), so both share one library.
//!
//! The document has a revision on the server. This device remembers the revision it last saw
//! and the content it agreed on then (the *base*). A round fetches the account's copy, merges
//! it three ways with what is here (`merge.rs`) and sends the result back, naming the revision
//! it started from; if another device wrote in between, the server says so (`409`) and the
//! round starts again with the newer copy.
//!
//! A device whose library came from another account (one shared computer) does not pour that
//! library into the new account: the new account's copy replaces it. A device that never
//! synced adds its library to the first account it signs in to.
//!
//! A round runs on a worker with a copy of the library taken when it starts. Changes made
//! while it runs are merged over its result when it comes back (that copy as the base), and go
//! up in the next round. Rounds happen on sign-in, two seconds after a change, every five
//! minutes, and when the window comes back after half a minute away, as on the web.

mod merge;

pub use merge::merge_library;

use std::time::{Duration, Instant};

use rune::{Latest, Tx, Waker};
use serde_json::{Value, json};

use crate::api::{Api, ApiError};
use crate::app::State;
use crate::library::disk::Disk;
use crate::library::model::Synced;
use merge::parse_synced;

const KIND: &str = "library";
/// `musify.sync.v1` on the web.
const RECORD_FILE: &str = "sync.json";
const PUSH_AFTER: Duration = Duration::from_secs(2);
const PULL_EVERY: Duration = Duration::from_secs(5 * 60);
/// Coming back to the window asks again, but not more often than this.
const PULL_ON_RETURN_AFTER: Duration = Duration::from_secs(30);
const ATTEMPTS: usize = 3;

/// What this device last agreed on with the account.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
    revision: i64,
    /// `None` when it could not be kept: the next round then keeps both sides.
    base: Option<Synced>,
}

/// `{ userId, docs: { library: { revision, base } } }`, as the web's record.
#[derive(Clone, Debug, PartialEq)]
struct Record {
    user_id: String,
    library: Option<Kept>,
}

impl Record {
    fn parse(raw: &Value) -> Option<Record> {
        let user_id = raw.get("userId")?.as_str()?.to_owned();
        let docs = raw.get("docs")?.as_object()?;
        let library = docs.get(KIND).and_then(|k| {
            Some(Kept {
                revision: k.get("revision")?.as_i64()?,
                base: k.get("base").filter(|b| !b.is_null()).map(parse_synced),
            })
        });
        Some(Record { user_id, library })
    }

    fn to_json(&self) -> Value {
        let mut docs = serde_json::Map::new();
        if let Some(k) = &self.library {
            docs.insert(
                KIND.to_owned(),
                json!({ "revision": k.revision, "base": k.base }),
            );
        }
        json!({ "userId": self.user_id, "docs": docs })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Merge,
    /// Another account's library is on this device: the account's copy replaces it.
    Replace,
}

/// One round's input, taken on the UI thread.
struct Job {
    user: String,
    kept: Option<Kept>,
    local: Synced,
    mode: Mode,
}

/// The merged library and the revision the account now holds it at.
type Agreed = (Synced, i64);

struct Done {
    user: String,
    local: Synced,
    result: Result<Agreed, ApiError>,
}

#[derive(Default)]
pub struct Sync {
    /// Who is being kept in step; `None` while signed out.
    user: Option<String>,
    replacing: bool,
    record: Option<Record>,
    running: bool,
    push_at: Option<Instant>,
    /// When the last round started; `None` asks for one now.
    last_pull: Option<Instant>,
    /// The library revision last seen, to notice changes.
    seen: u64,
    /// When a round last agreed with the account (ms), and why the last one failed since.
    last_synced_at: Option<f64>,
    problem: Option<ApiError>,
    worker: Latest<Done>,
    disk: Disk,
}

/// Where the library stands with the account, as the account page says it (`useSyncStatus`).
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Signed out: nothing is kept in step.
    Off,
    Syncing,
    /// In step, since this moment (ms) if a round has finished in this run.
    Synced(Option<f64>),
    /// The server could not be reached.
    Offline,
    /// The server refused, with its message.
    Error(String),
}

impl Sync {
    pub fn setup(&mut self, waker: Waker) {
        self.worker.set_waker(waker);
    }

    pub fn status(&self) -> Status {
        match (&self.user, &self.problem) {
            (None, _) => Status::Off,
            _ if self.running => Status::Syncing,
            (_, Some(e)) if e.status == 0 => Status::Offline,
            (_, Some(e)) => Status::Error(e.message.clone()),
            (_, None) => Status::Synced(self.last_synced_at),
        }
    }

    pub fn load(&mut self) {
        self.disk = Disk::open();
        self.record = self.disk.read(RECORD_FILE).as_ref().and_then(Record::parse);
    }

    fn kept_for(&self, user: &str) -> Option<Kept> {
        self.record
            .as_ref()
            .filter(|r| r.user_id == user)
            .and_then(|r| r.library.clone())
    }

    /// Written only after a round succeeds, so one cut short starts again next time.
    fn remember(&mut self, user: &str, revision: i64, base: Synced) {
        let record = Record {
            user_id: user.to_owned(),
            library: Some(Kept {
                revision,
                base: Some(base),
            }),
        };
        self.disk.write(RECORD_FILE, record.to_json().to_string());
        self.record = Some(record);
    }

    /// Someone signed in, or out.
    fn switch(&mut self, user: Option<String>, revision: u64) {
        self.push_at = None;
        self.problem = None;
        self.last_synced_at = None;
        self.seen = revision;
        if let Some(id) = &user {
            // Someone else's library is on this device: until it has synced once, the
            // account's copy replaces what is here instead of merging with it.
            self.replacing = self.record.as_ref().is_some_and(|r| &r.user_id != id);
            self.last_pull = None;
        }
        self.user = user;
    }

    fn job(&self, user: &str, local: &Synced) -> Job {
        Job {
            user: user.to_owned(),
            kept: self.kept_for(user),
            local: local.clone(),
            mode: if self.replacing {
                Mode::Replace
            } else {
                Mode::Merge
            },
        }
    }
}

/// Runs at the start of a frame: follows the account, notices changes, starts rounds when they
/// are due, takes their results.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let now = Instant::now();
    let user = s
        .account
        .user
        .as_ref()
        .map(|u| u.id.clone())
        .filter(|id| !id.is_empty());
    if user != s.sync.user {
        s.sync.switch(user, s.library.revision());
    }
    let mut changed = false;
    if let Some(done) = s.sync.worker.take() {
        s.sync.running = false;
        changed = finish(s, done, now);
    }
    let Some(user) = s.sync.user.clone() else {
        return changed;
    };
    if s.library.revision() != s.sync.seen {
        s.sync.seen = s.library.revision();
        s.sync.push_at = Some(now + PUSH_AFTER);
    }
    let pull_at = s.sync.last_pull.map_or(now, |t| t + PULL_EVERY);
    let due = now >= pull_at || s.sync.push_at.is_some_and(|t| now >= t);
    if due && !s.sync.running {
        s.sync.push_at = None;
        s.sync.last_pull = Some(now);
        s.sync.running = true;
        changed = true;
        let job = s.sync.job(&user, s.library.synced());
        let api = s.api.clone();
        s.sync.worker.request((api, job), |(api, job)| {
            let local = job.local.clone();
            let user = job.user.clone();
            Done {
                result: round(&api, job),
                user,
                local,
            }
        });
    }
    if !s.sync.running {
        let next = s.sync.push_at.map_or(pull_at, |p| p.min(pull_at));
        tx.wake_after(next.saturating_duration_since(now));
    }
    changed
}

/// A round came back: show the merged library, keep what was agreed.
fn finish(s: &mut State, done: Done, now: Instant) -> bool {
    if s.sync.user.as_deref() != Some(done.user.as_str()) {
        return false;
    }
    match done.result {
        Ok((merged, revision)) => {
            let current = s.library.synced().clone();
            // Changes made here while the round ran: merged over its result, sent next round.
            let shown = if current == done.local {
                merged.clone()
            } else {
                merge_library(Some(&done.local), &current, &merged)
            };
            let changed = shown != current;
            if changed {
                s.library.adopt(shown.clone());
            }
            s.sync.seen = s.library.revision();
            if shown != merged {
                s.sync.push_at = Some(now + PUSH_AFTER);
            }
            s.sync.replacing = false;
            s.sync.last_synced_at = Some(crate::library::now_ms());
            s.sync.problem = None;
            if cfg!(debug_assertions) {
                eprintln!(
                    "musify: library synced at revision {revision} ({} favourites, {} playlists, {} in history)",
                    shown.favorites.len(),
                    shown.playlists.len(),
                    shown.history.len()
                );
            }
            s.sync.remember(&done.user, revision, merged);
            // The account page's sync line moves on even when the library did not change.
            true
        }
        Err(e) => {
            eprintln!(
                "musify: library sync {}: {}",
                if e.status == 0 { "offline" } else { "failed" },
                e.message
            );
            s.sync.problem = Some(e);
            true
        }
    }
}

/// The window came back: ask the account again if it has been a while.
pub fn returned(s: &mut State) {
    if s.sync.user.is_some()
        && s.sync
            .last_pull
            .is_some_and(|t| t.elapsed() > PULL_ON_RETURN_AFTER)
    {
        s.sync.last_pull = None;
    }
}

/// What signing out runs before it ends the session: changes made in the last seconds still
/// reach the account (`onBeforeSignOut(session.flush)` on the web). A no-op when nothing waits.
pub fn before_sign_out(s: &State) -> Box<dyn FnOnce() + Send> {
    let waiting = s.sync.push_at.is_some() || s.library.revision() != s.sync.seen;
    match s.sync.user.as_deref() {
        Some(user) if waiting => {
            let (api, job) = (s.api.clone(), s.sync.job(user, s.library.synced()));
            Box::new(move || {
                if let Err(e) = round(&api, job) {
                    eprintln!("musify: library not sent before signing out: {}", e.message);
                }
            })
        }
        _ => Box::new(|| {}),
    }
}

/// One round against the account, blocking: fetch, merge, send, again on a conflict.
fn round(api: &Api, job: Job) -> Result<Agreed, ApiError> {
    let base = job.kept.as_ref().and_then(|k| k.base.as_ref());
    let since = base.and(job.kept.as_ref().map(|k| k.revision));
    for _ in 0..ATTEMPTS {
        let answer = api.synced(KIND, since)?;
        let revision = answer.revision;
        let remote = if answer.unchanged {
            base.cloned()
        } else if answer.data.is_null() {
            None
        } else {
            Some(parse_synced(&answer.data))
        };
        let merged = decide(&job, base, remote.as_ref(), revision);
        let settled = match &remote {
            Some(r) => *r == merged,
            None => merged == Synced::default(),
        };
        if settled {
            return Ok((merged, revision));
        }
        match api.write_synced(KIND, revision, &merged) {
            Ok(written) => return Ok((merged, written.unwrap_or(revision + 1))),
            // Another device wrote first: merge with theirs and try again.
            Err(e) if e.status == 409 => continue,
            Err(e) => return Err(e),
        }
    }
    Err(ApiError {
        status: 409,
        message: "Không đồng bộ được: dữ liệu đổi liên tục trên thiết bị khác.".into(),
        code: None,
    })
}

/// What this device and the account should both hold after a fetch.
fn decide(job: &Job, base: Option<&Synced>, remote: Option<&Synced>, revision: i64) -> Synced {
    match (job.mode, remote) {
        (Mode::Replace, remote) => remote.cloned().unwrap_or_default(),
        (Mode::Merge, None) => job.local.clone(),
        // Nothing changed over there since this device last agreed with it.
        (Mode::Merge, Some(_)) if job.kept.as_ref().is_some_and(|k| k.revision == revision) => {
            job.local.clone()
        }
        (Mode::Merge, Some(remote)) => merge_library(base, &job.local, remote),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::model::track;

    fn lib(ids: &[&str]) -> Synced {
        Synced {
            favorites: ids.iter().map(|i| track(i)).collect(),
            ..Synced::default()
        }
    }

    fn job(kept: Option<Kept>, local: Synced, mode: Mode) -> Job {
        Job {
            user: "u1".into(),
            kept,
            local,
            mode,
        }
    }

    fn ids(s: &Synced) -> Vec<&str> {
        s.favorites.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn a_device_that_never_synced_merges_into_the_account() {
        let j = job(None, lib(&["mine"]), Mode::Merge);
        assert_eq!(
            ids(&decide(&j, None, Some(&lib(&["theirs"])), 4)),
            ["theirs", "mine"]
        );
        // An account with nothing yet takes this device's library as it is.
        assert_eq!(ids(&decide(&j, None, None, 0)), ["mine"]);
    }

    #[test]
    fn another_accounts_library_is_replaced_not_merged() {
        let j = job(None, lib(&["someone else's"]), Mode::Replace);
        assert_eq!(ids(&decide(&j, None, Some(&lib(&["mine"])), 2)), ["mine"]);
        assert!(ids(&decide(&j, None, None, 0)).is_empty());
    }

    #[test]
    fn an_unchanged_account_copy_leaves_this_device_as_it_is() {
        let kept = Kept {
            revision: 7,
            base: Some(lib(&["a"])),
        };
        let j = job(Some(kept), lib(&["b", "a"]), Mode::Merge);
        assert_eq!(
            ids(&decide(
                &j,
                j.kept.as_ref().unwrap().base.as_ref(),
                Some(&lib(&["a"])),
                7
            )),
            ["b", "a"]
        );
    }

    #[test]
    fn a_newer_account_copy_merges_three_ways() {
        let kept = Kept {
            revision: 7,
            base: Some(lib(&["a", "x"])),
        };
        // Here: added b. There: removed x, added c.
        let j = job(Some(kept), lib(&["b", "a", "x"]), Mode::Merge);
        let base = j.kept.as_ref().unwrap().base.clone();
        assert_eq!(
            ids(&decide(&j, base.as_ref(), Some(&lib(&["c", "a"])), 9)),
            ["c", "b", "a"]
        );
    }

    #[test]
    fn the_record_reads_back_what_it_wrote() {
        let record = Record {
            user_id: "u1".into(),
            library: Some(Kept {
                revision: 3,
                base: Some(lib(&["a"])),
            }),
        };
        assert_eq!(Record::parse(&record.to_json()), Some(record));
        assert_eq!(Record::parse(&json!({"docs": {}})), None);
        let slim = Record::parse(
            &json!({"userId": "u", "docs": {"library": {"revision": 2, "base": null}}}),
        );
        assert_eq!(slim.unwrap().library.unwrap().base, None);
    }
}
