//! Keeping a listener on the room's beat (`apps/web/src/rooms/sync.ts`). Pure arithmetic: the
//! store feeds it clocks and positions and carries out what it decides.
//!
//! The room's position is a reading (`position_sec` at server time `updated_at`). Everyone
//! extrapolates from it with their own estimate of the server clock, so two listeners agree to
//! within their clock error plus their audio latency.

use std::time::Duration;

use super::protocol::RoomPlayback;

/// How far a listener may drift from the room before being pulled back.
pub const DRIFT_TOLERANCE_SECONDS: f64 = 1.5;
/// Never seek right onto the end of a track: it would end before it is heard.
const END_MARGIN_SECONDS: f64 = 0.25;
/// A listener who has just started the room's track is brought closer than that: the track took
/// a moment to load and the room did not wait (the web asks again for the position once the
/// audio has loaded; the player here opens at a position it is given, so this is the second ask).
pub const LOAD_TOLERANCE_SECONDS: f64 = 0.4;

/// Where the room is in its track right now. `clock_offset` is server time minus local time, in
/// ms.
pub fn live_position(playback: &RoomPlayback, now: f64, clock_offset: f64) -> f64 {
    let elapsed = if playback.is_playing {
        ((now + clock_offset - playback.updated_at) / 1000.0).max(0.0)
    } else {
        0.0
    };
    let position = playback.position_sec + elapsed;
    let duration = playback.track.as_ref().map_or(0.0, |t| t.duration);
    if duration > 0.0 {
        position.min(duration)
    } else {
        position
    }
}

/// Clock offset from one ping: the server's reading belongs to the middle of the round trip.
pub fn measure_offset(sent_at: f64, received_at: f64, server_now: f64) -> f64 {
    server_now - (sent_at + received_at) / 2.0
}

/// The first measurement is taken as it is; later ones nudge it, so one slow ping does not jerk
/// playback.
pub fn blend_offset(previous: Option<f64>, measured: f64) -> f64 {
    match previous {
        None => measured,
        Some(previous) => (previous * 0.7 + measured * 0.3).round(),
    }
}

/// The position to jump to for a room that is at `live`: never onto the very end of the track.
pub fn seek_target(playback: &RoomPlayback, live: f64) -> f64 {
    let duration = playback.track.as_ref().map_or(0.0, |t| t.duration);
    if duration > 0.0 {
        live.min(duration - END_MARGIN_SECONDS).max(0.0)
    } else {
        live
    }
}

/// What the listener's player is doing.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalPlayback<'a> {
    pub track_id: Option<&'a str>,
    pub position: f64,
    /// Whether the listener's player is playing or trying to.
    pub playing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyncStep {
    /// Load the room's track: the listener is on another one, or on none.
    pub load: bool,
    /// Jump here, or `None` to leave the position alone.
    pub seek_to: Option<f64>,
    pub playing: bool,
}

/// What a listener's player must do to match the room, or `None` when it already does. `force`
/// seeks even inside the tolerance: the host moved on purpose.
pub fn plan_sync(
    local: &LocalPlayback,
    playback: &RoomPlayback,
    live: f64,
    force: bool,
) -> Option<SyncStep> {
    let Some(track) = &playback.track else {
        // A room with nothing on is silent.
        return local.playing.then_some(SyncStep {
            load: false,
            seek_to: None,
            playing: false,
        });
    };
    let target = seek_target(playback, live);
    if local.track_id != Some(track.id.as_str()) {
        return Some(SyncStep {
            load: true,
            seek_to: Some(target),
            playing: playback.is_playing,
        });
    }
    let seek = force || (local.position - target).abs() > DRIFT_TOLERANCE_SECONDS;
    if !seek && local.playing == playback.is_playing {
        return None;
    }
    Some(SyncStep {
        load: false,
        seek_to: seek.then_some(target),
        playing: playback.is_playing,
    })
}

pub const MAX_RECONNECT_ATTEMPTS: u32 = 6;

/// Wait before reconnect attempt `attempt` (1-based): 1.5 s, growing to a 10 s ceiling.
pub fn reconnect_delay(attempt: u32) -> Duration {
    let grown = 1500.0 * 1.6_f64.powi(attempt.max(1) as i32 - 1);
    Duration::from_millis((grown.round() as u64).min(10_000))
}

#[cfg(test)]
mod tests {
    use super::super::protocol::RoomTrack;
    use super::*;

    fn track(duration: f64) -> RoomTrack {
        RoomTrack {
            id: "a".into(),
            title: "T".into(),
            artist: "A".into(),
            thumbnail: String::new(),
            duration,
        }
    }

    fn playing(position_sec: f64, updated_at: f64) -> RoomPlayback {
        RoomPlayback {
            track: Some(track(200.0)),
            is_playing: true,
            position_sec,
            updated_at,
        }
    }

    fn local(id: Option<&str>, position: f64, playing: bool) -> LocalPlayback<'_> {
        LocalPlayback {
            track_id: id,
            position,
            playing,
        }
    }

    #[test]
    fn the_room_moves_on_with_the_server_clock_while_playing() {
        // Read 10 s in at server time 1000; the local clock is 400 ms behind the server.
        assert_eq!(live_position(&playing(10.0, 1000.0), 3600.0, 400.0), 13.0);
    }

    #[test]
    fn the_room_stands_still_while_paused() {
        let paused = RoomPlayback {
            is_playing: false,
            ..playing(42.0, 1000.0)
        };
        assert_eq!(live_position(&paused, 99_000.0, 0.0), 42.0);
    }

    #[test]
    fn the_room_never_runs_backwards_on_a_clock_that_reads_early() {
        assert_eq!(live_position(&playing(10.0, 5000.0), 1000.0, 0.0), 10.0);
    }

    #[test]
    fn the_room_stops_at_the_end_of_the_track_and_keeps_counting_without_a_length() {
        assert_eq!(live_position(&playing(190.0, 0.0), 60_000.0, 0.0), 200.0);
        let unknown = RoomPlayback {
            track: Some(track(0.0)),
            ..playing(190.0, 0.0)
        };
        assert_eq!(live_position(&unknown, 60_000.0, 0.0), 250.0);
    }

    #[test]
    fn the_server_reading_sits_in_the_middle_of_the_round_trip() {
        // Sent at 1000, back at 1200: the server read its clock at about local 1100.
        assert_eq!(measure_offset(1000.0, 1200.0, 6100.0), 5000.0);
    }

    #[test]
    fn the_first_offset_is_taken_whole_and_the_rest_smoothed() {
        assert_eq!(blend_offset(None, 480.0), 480.0);
        assert_eq!(blend_offset(Some(500.0), 600.0), 530.0);
    }

    #[test]
    fn a_listener_with_the_room_is_left_alone() {
        let room = playing(60.0, 0.0);
        assert_eq!(
            plan_sync(&local(Some("a"), 60.8, true), &room, 60.0, false),
            None
        );
    }

    #[test]
    fn a_drifting_listener_is_pulled_back() {
        let room = playing(60.0, 0.0);
        let drifted = 60.0 + DRIFT_TOLERANCE_SECONDS + 0.1;
        assert_eq!(
            plan_sync(&local(Some("a"), drifted, true), &room, 60.0, false),
            Some(SyncStep {
                load: false,
                seek_to: Some(60.0),
                playing: true
            })
        );
    }

    #[test]
    fn a_host_who_moved_on_purpose_is_followed_inside_the_tolerance_too() {
        let room = playing(60.0, 0.0);
        assert_eq!(
            plan_sync(&local(Some("a"), 60.5, true), &room, 60.0, true),
            Some(SyncStep {
                load: false,
                seek_to: Some(60.0),
                playing: true
            })
        );
    }

    #[test]
    fn only_the_play_state_differing_pauses_without_seeking() {
        let paused = RoomPlayback {
            is_playing: false,
            ..playing(60.0, 0.0)
        };
        assert_eq!(
            plan_sync(&local(Some("a"), 60.2, true), &paused, 60.0, false),
            Some(SyncStep {
                load: false,
                seek_to: None,
                playing: false
            })
        );
    }

    #[test]
    fn the_rooms_track_is_loaded_when_the_listener_is_on_another_or_none() {
        let room = playing(60.0, 0.0);
        assert_eq!(
            plan_sync(&local(Some("z"), 5.0, true), &room, 61.0, false),
            Some(SyncStep {
                load: true,
                seek_to: Some(61.0),
                playing: true
            })
        );
        assert!(
            plan_sync(&local(None, 0.0, false), &room, 61.0, false)
                .unwrap()
                .load
        );
    }

    #[test]
    fn a_room_with_nothing_on_silences_the_listener() {
        let empty = RoomPlayback::default();
        assert_eq!(
            plan_sync(&local(Some("z"), 5.0, true), &empty, 0.0, false),
            Some(SyncStep {
                load: false,
                seek_to: None,
                playing: false
            })
        );
        assert_eq!(
            plan_sync(&local(Some("z"), 5.0, false), &empty, 0.0, true),
            None
        );
    }

    #[test]
    fn a_seek_stays_clear_of_the_very_end() {
        assert_eq!(seek_target(&playing(0.0, 0.0), 200.0), 199.75);
        assert_eq!(seek_target(&playing(0.0, 0.0), 80.0), 80.0);
    }

    #[test]
    fn reconnecting_backs_off_to_a_ceiling() {
        let ms = |n| reconnect_delay(n).as_millis();
        assert_eq!(ms(1), 1500);
        assert_eq!(ms(2), 2400);
        assert_eq!(ms(3), 3840);
        assert_eq!(ms(9), 10_000);
    }
}
