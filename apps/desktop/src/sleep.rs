//! The sleep timer (`apps/web/src/player/sleep.ts`, the store's `setSleep` / `extendSleep`):
//! pause after a while, or at the end of the current track. The arithmetic is apart from the
//! timer and the screen, as on the web.

use std::time::{Duration, Instant};

/// What the wheel offers, in minutes: every minute up to ten, then every five up to four hours.
pub fn sleep_minutes() -> &'static [u32] {
    static MINUTES: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
    MINUTES.get_or_init(|| (1..=10).chain((0..46).map(|i| 15 + i * 5)).collect())
}

pub const SLEEP_PRESETS: [u32; 5] = [15, 30, 45, 60, 90];
/// Where the wheel starts.
pub const DEFAULT_MINUTES: u32 = 30;

/// The wheel's index closest to `minutes`.
pub fn nearest_index(minutes: u32) -> usize {
    let all = sleep_minutes();
    let mut best = 0;
    for (i, v) in all.iter().enumerate() {
        if v.abs_diff(minutes) < all[best].abs_diff(minutes) {
            best = i;
        }
    }
    best
}

/// "45 phút", "1 giờ", "1 giờ 30 phút".
pub fn minutes_label(minutes: u32) -> String {
    let (hours, rest) = (minutes / 60, minutes % 60);
    match (hours, rest) {
        (0, r) => format!("{r} phút"),
        (h, 0) => format!("{h} giờ"),
        (h, r) => format!("{h} giờ {r} phút"),
    }
}

/// Time left as a clock: "4:05", "1:02:09".
pub fn remaining_clock(seconds: f64) -> String {
    let total = if seconds.is_finite() {
        seconds.max(0.0).ceil() as u64
    } else {
        0
    };
    let (h, m, s) = (total / 3600, total % 3600 / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// The wall clock `ahead` from now, as the web writes it in Vietnamese (`14:05`).
pub fn clock_after(ahead: Duration) -> String {
    let at = local_seconds_of_day() + ahead.as_secs();
    format!("{:02}:{:02}", at / 3600 % 24, at / 60 % 60)
}

/// Seconds since local midnight.
#[cfg(windows)]
fn local_seconds_of_day() -> u64 {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut t = SystemTime::default();
    // SAFETY: GetLocalTime only writes the SYSTEMTIME it is given, which lives on this stack.
    unsafe { GetLocalTime(&mut t) };
    u64::from(t.hour) * 3600 + u64::from(t.minute) * 60 + u64::from(t.second)
}

/// Seconds since midnight, UTC: only Windows builds ship, this keeps tests building elsewhere.
#[cfg(not(windows))]
fn local_seconds_of_day() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() % 86_400)
}

/// A running timer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sleep {
    /// Pause once this instant passes; `total` is how long it was set for (with extensions).
    At { until: Instant, total: Duration },
    /// Pause when the current track ends.
    EndOfTrack,
}

impl Sleep {
    pub fn minutes(minutes: u32, now: Instant) -> Self {
        let total = Duration::from_secs(u64::from(minutes) * 60);
        Sleep::At {
            until: now + total,
            total,
        }
    }

    /// Adds minutes to a running countdown; the end-of-track timer has nothing to extend.
    pub fn extended(self, minutes: u32) -> Self {
        match self {
            Sleep::At { until, total } => {
                let more = Duration::from_secs(u64::from(minutes) * 60);
                Sleep::At {
                    until: until + more,
                    total: total + more,
                }
            }
            other => other,
        }
    }

    pub fn left(self, now: Instant) -> Option<Duration> {
        match self {
            Sleep::At { until, .. } => Some(until.saturating_duration_since(now)),
            Sleep::EndOfTrack => None,
        }
    }

    /// How much of the countdown is left, 0..1.
    pub fn fraction_left(self, now: Instant) -> f32 {
        match self {
            Sleep::At { until, total } if !total.is_zero() => {
                (until.saturating_duration_since(now).as_secs_f32() / total.as_secs_f32())
                    .clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    pub fn due(self, now: Instant) -> bool {
        matches!(self, Sleep::At { until, .. } if now >= until)
    }
}

/// When playback will stop, in words (`sleepSummary`).
pub fn summary(sleep: Option<Sleep>, now: Instant) -> String {
    match sleep {
        None => "Hẹn giờ tắt đang tắt".into(),
        Some(Sleep::EndOfTrack) => "Sẽ dừng khi hết bài này".into(),
        Some(s) => format!(
            "Sẽ dừng lúc {}",
            clock_after(s.left(now).unwrap_or_default())
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_single_minutes_then_fives() {
        let all = sleep_minutes();
        assert_eq!(&all[..3], &[1, 2, 3]);
        assert!(all.contains(&45));
        assert_eq!(all.last(), Some(&240));
    }

    #[test]
    fn finds_the_closest_wheel_position() {
        let all = sleep_minutes();
        assert_eq!(all[nearest_index(30)], 30);
        assert_eq!(all[nearest_index(33)], 35);
        assert_eq!(all[nearest_index(999)], 240);
    }

    #[test]
    fn says_durations_and_time_left_in_words_and_clocks() {
        assert_eq!(minutes_label(45), "45 phút");
        assert_eq!(minutes_label(60), "1 giờ");
        assert_eq!(minutes_label(90), "1 giờ 30 phút");
        assert_eq!(remaining_clock(245.0), "4:05");
        assert_eq!(remaining_clock(3729.0), "1:02:09");
        assert_eq!(remaining_clock(-0.005), "0:00");
    }

    #[test]
    fn a_countdown_runs_out_and_can_be_extended() {
        let now = Instant::now();
        let s = Sleep::minutes(15, now);
        assert!(!s.due(now));
        assert!(s.due(now + Duration::from_secs(15 * 60)));
        assert!((s.fraction_left(now + Duration::from_secs(450)) - 0.5).abs() < 1e-3);
        let longer = s.extended(5);
        assert_eq!(
            longer.left(now),
            Some(Duration::from_secs(20 * 60)),
            "five more minutes"
        );
        assert!(!longer.due(now + Duration::from_secs(15 * 60)));
        assert_eq!(Sleep::EndOfTrack.extended(5), Sleep::EndOfTrack);
        assert!(!Sleep::EndOfTrack.due(now));
    }

    #[test]
    fn the_summary_says_when_it_stops() {
        let now = Instant::now();
        assert_eq!(summary(None, now), "Hẹn giờ tắt đang tắt");
        assert_eq!(
            summary(Some(Sleep::EndOfTrack), now),
            "Sẽ dừng khi hết bài này"
        );
        let at = summary(Some(Sleep::minutes(30, now)), now);
        assert!(at.starts_with("Sẽ dừng lúc ") && at.len() == "Sẽ dừng lúc 00:00".len());
    }
}
