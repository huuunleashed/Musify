//! Lyrics for the playing track (`apps/web/src/player/Lyrics.tsx`, `lib/lrc.ts`): fetched from
//! the server once per track, timed lines parsed out of LRC, and which line is being sung.

use rune::{Latest, Waker};

use crate::api::{Api, ApiError, Lyrics, Track};
use crate::downloads::Local;

/// Lines light up slightly early so the eye arrives with the voice.
pub const LEAD_SECONDS: f64 = 0.25;

/// One timed line: seconds from the start of the track, and its words (empty for a pause).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub time: f64,
    pub text: String,
}

/// What the lyrics panel shows for the current track.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Shown {
    #[default]
    Loading,
    Failed,
    /// The server has nothing for this track.
    Missing,
    Instrumental,
    Synced(Vec<Line>),
    Plain(String),
}

type Answer = (String, Result<Option<Lyrics>, ApiError>);

/// The lyrics of one track at a time, keyed by its id so an answer for a track the listener
/// has moved past is dropped.
#[derive(Default)]
pub struct LyricsState {
    pub for_id: Option<String>,
    pub shown: Shown,
    loader: Latest<Answer>,
    /// Tracks kept on this computer bring their lyrics along (`savedLyrics`).
    local: Local,
}

impl LyricsState {
    pub fn setup(&mut self, waker: Waker) {
        self.loader.set_waker(waker);
    }

    pub fn set_local(&mut self, local: Local) {
        self.local = local;
    }

    /// Asks for `track`'s lyrics unless they are already here or on their way.
    pub fn want(&mut self, api: &Api, track: &Track) {
        if self.for_id.as_deref() == Some(track.id.as_str()) && self.shown != Shown::Failed {
            return;
        }
        self.for_id = Some(track.id.clone());
        // A downloaded track brings its lyrics along: no request, and they work offline.
        if let Some(kept) = self.local.lyrics(&track.id) {
            self.loader.cancel();
            self.shown = shown_from(kept);
            return;
        }
        self.shown = Shown::Loading;
        let (api, track) = (api.clone(), track.clone());
        self.loader.request((api, track), |(api, track)| {
            let answer = api.lyrics(&track);
            (track.id, answer)
        });
    }

    /// Asks again after a failure ("Thử lại").
    pub fn retry(&mut self, api: &Api, track: &Track) {
        self.for_id = None;
        self.want(api, track);
    }

    /// Takes a finished answer. True when what is shown changed.
    pub fn poll(&mut self) -> bool {
        let Some((id, answer)) = self.loader.take() else {
            return false;
        };
        if self.for_id.as_deref() != Some(id.as_str()) {
            return false;
        }
        self.shown = match answer {
            Err(_) => Shown::Failed,
            Ok(found) => shown_from(found),
        };
        true
    }

    /// The timed lines, when there are any.
    pub fn lines(&self) -> &[Line] {
        match &self.shown {
            Shown::Synced(lines) => lines,
            _ => &[],
        }
    }
}

/// What the panel shows for an answer, in the web's order: instrumental, timed, plain, none.
pub fn shown_from(found: Option<Lyrics>) -> Shown {
    let Some(l) = found else {
        return Shown::Missing;
    };
    if l.instrumental {
        return Shown::Instrumental;
    }
    let lines = l.synced.as_deref().map(parse_lrc).unwrap_or_default();
    if !lines.is_empty() {
        return Shown::Synced(lines);
    }
    match l.plain {
        Some(p) if !p.trim().is_empty() => Shown::Plain(p),
        _ => Shown::Missing,
    }
}

/// Timed lyrics in LRC form: `[mm:ss.xx] text`, one or more stamps per line. Metadata tags such
/// as `[ar:…]` and lines without stamps are skipped; the result is sorted by time.
pub fn parse_lrc(source: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in source.lines() {
        let raw = raw.trim_end_matches('\r');
        let mut stamps = Vec::new();
        let mut text = String::new();
        let mut rest = raw;
        while !rest.is_empty() {
            if rest.starts_with('[')
                && let Some((time, len)) = stamp(rest)
            {
                stamps.push(time);
                rest = &rest[len..];
                continue;
            }
            // Text runs up to the next stamp, so stamps in the middle of a line are removed too.
            let next = rest
                .char_indices()
                .skip(1)
                .find(|(_, c)| *c == '[')
                .map_or(rest.len(), |(i, _)| i);
            text.push_str(&rest[..next]);
            rest = &rest[next..];
        }
        let text = text.trim();
        for time in stamps {
            lines.push(Line {
                time,
                text: text.to_owned(),
            });
        }
    }
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    lines
}

/// `[m:ss]`, `[mm:ss.xx]` or `[mmm:ss:xxx]` at the start of `s`: the time and the stamp's length.
fn stamp(s: &str) -> Option<(f64, usize)> {
    let close = s.find(']')?;
    let inner = &s[1..close];
    let (minutes, rest) = inner.split_once(':')?;
    let (seconds, fraction) = match rest.find(['.', ':']) {
        Some(i) => (&rest[..i], Some(&rest[i + 1..])),
        None => (rest, None),
    };
    let digits = |d: &str, lo: usize, hi: usize| {
        (lo..=hi).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit())
    };
    if !digits(minutes, 1, 3) || !digits(seconds, 1, 2) {
        return None;
    }
    if let Some(f) = fraction
        && !digits(f, 1, 3)
    {
        return None;
    }
    let m: f64 = minutes.parse().ok()?;
    let sec: f64 = seconds.parse().ok()?;
    // "5" means half a second, "50" too, "500" too: read it as a decimal fraction.
    let frac: f64 = fraction.map_or(Some(0.0), |f| format!("0.{f}").parse().ok())?;
    Some((m * 60.0 + sec + frac, close + 1))
}

/// Index of the line being sung at `position`, or `None` before the first line.
pub fn active_line(lines: &[Line], position: f64) -> Option<usize> {
    let after = lines.partition_point(|l| l.time <= position);
    after.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(time: f64, text: &str) -> Line {
        Line {
            time,
            text: text.into(),
        }
    }

    #[test]
    fn reads_stamps_skips_metadata_and_blank_lines_and_sorts_by_time() {
        let lines = parse_lrc(
            &[
                "[ar:Someone]",
                "",
                "[00:14.98] Second",
                "[00:05.5]First",
                "[01:02.250] Third",
            ]
            .join("\n"),
        );
        assert_eq!(
            lines,
            vec![
                line(5.5, "First"),
                line(14.98, "Second"),
                line(62.25, "Third")
            ]
        );
    }

    #[test]
    fn repeats_a_line_that_carries_several_stamps() {
        assert_eq!(
            parse_lrc("[00:10.00][00:40.00] Chorus"),
            vec![line(10.0, "Chorus"), line(40.0, "Chorus")]
        );
    }

    #[test]
    fn keeps_instrumental_gaps_as_empty_lines_and_handles_crlf() {
        assert_eq!(
            parse_lrc("[00:01.00] A\r\n[00:09.00]\r\n"),
            vec![line(1.0, "A"), line(9.0, "")]
        );
    }

    #[test]
    fn keeps_brackets_that_are_not_stamps() {
        assert_eq!(
            parse_lrc("[00:03.00] Hey [Intro] yeah"),
            vec![line(3.0, "Hey [Intro] yeah")]
        );
    }

    #[test]
    fn reads_vietnamese_around_and_between_stamps() {
        assert_eq!(
            parse_lrc("[00:02.00]Áo em [00:04.00]tôi"),
            vec![line(2.0, "Áo em tôi"), line(4.0, "Áo em tôi")]
        );
        assert_eq!(parse_lrc("Ở đây [không] có giờ"), vec![]);
    }

    #[test]
    fn finds_the_line_being_sung() {
        let lines = parse_lrc("[00:05.00] a\n[00:10.00] b\n[00:20.00] c");
        assert_eq!(active_line(&lines, 0.0), None);
        assert_eq!(active_line(&[], 12.0), None);
        assert_eq!(active_line(&lines, 5.0), Some(0));
        assert_eq!(active_line(&lines, 9.99), Some(0));
        assert_eq!(active_line(&lines, 10.0), Some(1));
        assert_eq!(active_line(&lines, 500.0), Some(2));
    }

    #[test]
    fn answers_show_in_the_web_order() {
        assert_eq!(shown_from(None), Shown::Missing);
        let l = |synced: Option<&str>, plain: Option<&str>, instrumental| Lyrics {
            synced: synced.map(str::to_owned),
            plain: plain.map(str::to_owned),
            instrumental,
        };
        assert_eq!(
            shown_from(Some(l(Some("[00:01.00] a"), None, true))),
            Shown::Instrumental
        );
        assert_eq!(
            shown_from(Some(l(Some("[00:01.00] a"), Some("a"), false))),
            Shown::Synced(vec![line(1.0, "a")])
        );
        assert_eq!(
            shown_from(Some(l(Some("no stamps"), Some("a\nb"), false))),
            Shown::Plain("a\nb".into())
        );
        assert_eq!(shown_from(Some(l(None, None, false))), Shown::Missing);
    }

    /// A downloaded track with `kept` beside it, on a computer that cannot reach a server.
    fn saved_with(id: &str, kept: crate::downloads::model::Kept) -> (LyricsState, Track) {
        use crate::downloads::model::SavedTrack;
        let track = Track {
            id: id.into(),
            title: "T".into(),
            ..Track::default()
        };
        let local = Local::default();
        local.set(
            None,
            vec![SavedTrack {
                id: id.into(),
                track: crate::library::model::Saved::from_track(&track),
                size: 1,
                mime: "audio/mp4".into(),
                saved_at: 0.0,
                lyrics: kept,
            }],
        );
        let mut state = LyricsState::default();
        state.set_local(local);
        (state, track)
    }

    #[test]
    fn a_downloaded_track_brings_its_lyrics_and_asks_nobody() {
        use crate::downloads::model::Kept;
        let offline = Api::new("http://127.0.0.1:1".into());
        let saved = Lyrics {
            synced: Some("[00:01.00] hello".into()),
            plain: None,
            instrumental: false,
        };
        let (mut state, track) = saved_with("aaaaaaaaaaa", Kept::Found(saved));
        state.want(&offline, &track);
        // Shown at once, with nothing on its way to replace it.
        assert_eq!(state.shown, Shown::Synced(vec![line(1.0, "hello")]));
        assert!(!state.poll());

        // The server having had none when it was saved is an answer too.
        let (mut state, track) = saved_with("bbbbbbbbbbb", Kept::Missing);
        state.want(&offline, &track);
        assert_eq!(state.shown, Shown::Missing);
    }

    #[test]
    fn lyrics_that_were_not_fetched_with_the_download_are_asked_for() {
        use crate::downloads::model::Kept;
        let offline = Api::new("http://127.0.0.1:1".into());
        let (mut state, track) = saved_with("ccccccccccc", Kept::Unknown);
        state.want(&offline, &track);
        assert_eq!(state.shown, Shown::Loading);
    }
}
