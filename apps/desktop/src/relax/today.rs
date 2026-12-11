//! "Hôm nay": what was heard today, from this computer's play log (`TodayWidget` in
//! `apps/web/src/features/relax/MusicWidgets.tsx`). Pure.

use crate::catalog::lead_artist;
use crate::library::play_log::LoggedPlay;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Today {
    pub plays: usize,
    /// Minutes of music, as the tracks' lengths add up.
    pub minutes: i64,
    /// Who was heard most, by plays; the first of equals.
    pub artist: Option<String>,
    /// Plays by the hour of the day.
    pub hours: [u32; 24],
}

/// What `plays` add up to. `hour_of` says which hour of the day (0–23, local) a play's moment
/// (milliseconds since the epoch) fell in.
pub fn summarise(plays: &[LoggedPlay], hour_of: impl Fn(i64) -> u32) -> Today {
    let mut seconds = 0.0;
    let mut artists: Vec<(String, u32)> = Vec::new();
    let mut hours = [0u32; 24];
    for play in plays {
        seconds += play.track.duration.max(0.0);
        let name = lead_artist(&play.track.artist);
        match artists.iter_mut().find(|(n, _)| *n == name) {
            Some((_, count)) => *count += 1,
            None => artists.push((name, 1)),
        }
        hours[(hour_of(play.at) % 24) as usize] += 1;
    }
    let mut top: Option<&(String, u32)> = None;
    for entry in &artists {
        if top.is_none_or(|best| entry.1 > best.1) {
            top = Some(entry);
        }
    }
    Today {
        plays: plays.len(),
        minutes: (seconds / 60.0).round() as i64,
        artist: top.map(|(name, _)| name.clone()),
        hours,
    }
}

/// The hour of the day of a moment, `offset` seconds east of UTC.
pub fn hour_at(at_ms: i64, offset: i64) -> u32 {
    ((at_ms.div_euclid(1000) + offset).rem_euclid(86_400) / 3600) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Track;

    fn play(artist: &str, seconds: f64, at: i64) -> LoggedPlay {
        LoggedPlay {
            track: Track {
                id: format!("{artist}-{at}"),
                title: "A song".into(),
                artist: artist.into(),
                duration: seconds,
                ..Track::default()
            },
            at,
        }
    }

    #[test]
    fn adds_up_the_minutes_and_finds_who_was_heard_most() {
        let day = 1_700_000_000_000;
        let plays = [
            play("Sơn Tùng M-TP", 200.0, day),
            play("Hà Anh Tuấn", 250.0, day + 1),
            play("Sơn Tùng M-TP ft. Someone", 230.0, day + 2),
        ];
        let today = summarise(&plays, |_| 9);
        assert_eq!(today.plays, 3);
        // 680 s is 11.3 minutes.
        assert_eq!(today.minutes, 11);
        assert_eq!(today.artist.as_deref(), Some("Sơn Tùng M-TP"));
        assert_eq!(today.hours[9], 3);
        assert_eq!(today.hours.iter().sum::<u32>(), 3);
    }

    #[test]
    fn the_first_of_equals_wins_and_an_empty_day_is_empty() {
        let plays = [play("B", 60.0, 1), play("A", 60.0, 2)];
        assert_eq!(summarise(&plays, |_| 0).artist.as_deref(), Some("B"));
        assert_eq!(summarise(&[], |_| 0), Today::default());
    }

    #[test]
    fn reads_the_hour_in_a_zone() {
        // 2023-11-14 22:13:20 UTC.
        let at = 1_700_000_000_000;
        assert_eq!(hour_at(at, 0), 22);
        assert_eq!(hour_at(at, 7 * 3600), 5);
        assert_eq!(hour_at(at, -23 * 3600), 23);
    }
}
