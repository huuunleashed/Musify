//! One line of feedback after an action, at the top of the window (`design/toast.tsx`): a newer
//! one replaces the older, and each shows for 2.6 s. The layer is `views::toast`.

use std::time::{Duration, Instant};

use rune::Tx;

/// How long a toast shows (`VISIBLE_MS`).
const VISIBLE: Duration = Duration::from_millis(2600);

#[derive(Default)]
pub struct Toasts {
    current: Option<Toast>,
    shown: u64,
}

pub struct Toast {
    pub text: String,
    /// Which toast this is: a new one is a new element, so it plays its entrance.
    pub seq: u64,
    until: Instant,
}

impl Toasts {
    /// Shows `text` from the next frame, in place of whatever showed.
    pub fn show(&mut self, text: impl Into<String>) {
        self.show_at(text, Instant::now());
    }

    fn show_at(&mut self, text: impl Into<String>, now: Instant) {
        self.shown += 1;
        self.current = Some(Toast {
            text: text.into(),
            seq: self.shown,
            until: now + VISIBLE,
        });
    }

    pub fn current(&self) -> Option<&Toast> {
        self.current.as_ref()
    }

    /// Lets the toast go once its time is up, and asks to be woken then. True when it went.
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        match self.step(Instant::now()) {
            Step::Gone => true,
            Step::WakeIn(left) => {
                tx.wake_after(left);
                false
            }
            Step::Idle => false,
        }
    }

    fn step(&mut self, now: Instant) -> Step {
        let Some(toast) = &self.current else {
            return Step::Idle;
        };
        if now >= toast.until {
            self.current = None;
            Step::Gone
        } else {
            Step::WakeIn(toast.until - now)
        }
    }
}

#[derive(Debug, PartialEq)]
enum Step {
    Idle,
    WakeIn(Duration),
    Gone,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toast_shows_for_its_time_then_goes() {
        let mut t = Toasts::default();
        let start = Instant::now();
        assert_eq!(t.step(start), Step::Idle);
        t.show_at("Đã thêm vào Yêu thích", start);
        assert_eq!(
            t.step(start + Duration::from_millis(600)),
            Step::WakeIn(Duration::from_millis(2000))
        );
        assert_eq!(t.step(start + VISIBLE), Step::Gone);
        assert!(t.current().is_none());
        assert_eq!(t.step(start + VISIBLE), Step::Idle);
    }

    #[test]
    fn a_newer_toast_replaces_the_older_and_starts_its_own_time() {
        let mut t = Toasts::default();
        let start = Instant::now();
        t.show_at("Đã thêm vào Yêu thích", start);
        let later = start + Duration::from_secs(2);
        t.show_at("Đã bỏ khỏi Yêu thích", later);
        let shown = t.current().map(|c| (c.text.as_str(), c.seq));
        assert_eq!(shown, Some(("Đã bỏ khỏi Yêu thích", 2)));
        assert_eq!(
            t.step(start + VISIBLE),
            Step::WakeIn(Duration::from_secs(2))
        );
    }
}
