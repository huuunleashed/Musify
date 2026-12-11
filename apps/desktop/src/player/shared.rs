//! A shared listening session's hold on the player (`SessionLink`, `Sharing` and `FollowStep` in
//! the web's `player/store.ts`). The player knows nothing else about rooms: while a room holds
//! it ([`Hold`]) it asks the room before it acts on the listener's behalf, and writes down what
//! happened ([`Note`]) for the room to read at the start of the next frame; the room drives it
//! with `Playback::follow`.

use crate::api::Track;

/// What the room tells the player about this listener's place in it. Refreshed by the room each
/// time its state changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hold {
    /// This listener may move the room: they are the host, or the host lets everyone.
    pub leads: bool,
    /// This listener is the host: only the host moves the room on when a track ends, so two
    /// players never pick two different next tracks.
    pub host: bool,
    /// The room has a track and is playing it.
    pub room_plays: bool,
    /// The head of the room's shared queue: it plays after the current track, ahead of the
    /// listener's own queue, for whoever leads.
    pub next: Option<Track>,
}

/// Whether a room is attached, and whether this listener steers it (`Sharing`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sharing {
    Off,
    Leading,
    Following,
}

/// Something the listener is about to do to playback (`SessionAction`; the end of a track is the
/// player's own business, see `Hold::host`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Play,
    Toggle,
    Seek,
    Skip,
}

/// Why playback changed, when it was not the room's doing (`SessionChange`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// A track was started.
    Track,
    /// Played or paused.
    State,
    /// The position moved.
    Seek,
    /// Audio was first heard after a track was loaded.
    Started,
}

/// Playback as it is this instant (`PlaybackSnapshot`).
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub track: Option<Track>,
    /// What the listener wants, not whether the audio has caught up yet.
    pub playing: bool,
    pub position: f64,
}

/// What the player leaves for the room.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// Playback changed for a reason other than the room's instruction.
    Changed(Change, Snapshot),
    /// The room is to deal with an action instead of the player, and say why not.
    Refused(Action),
    /// Play was pressed on a player that is paused while the room plays: back to the room.
    Rejoin,
}

/// An instruction from the room (`FollowStep`).
#[derive(Clone, Debug, PartialEq)]
pub struct FollowStep {
    /// The room's track; `None` when it has none and playback should stop.
    pub track: Option<Track>,
    /// Where to be, or `None` to leave the position alone.
    pub position: Option<f64>,
    pub playing: bool,
}

#[derive(Default)]
pub struct Link {
    pub hold: Option<Hold>,
    pub notes: Vec<Note>,
    /// A track ended and the room, not this player, is to say what comes next.
    pub waiting: bool,
}

impl Link {
    pub fn sharing(&self) -> Sharing {
        match &self.hold {
            None => Sharing::Off,
            Some(h) if h.leads => Sharing::Leading,
            Some(_) => Sharing::Following,
        }
    }

    /// The room's say in an action: true when it dealt with it, and the player does nothing.
    /// `playing` is whether this player is playing or trying to.
    pub fn intercept(&mut self, action: Action, playing: bool) -> bool {
        let Some(hold) = &self.hold else {
            return false;
        };
        match action {
            Action::Toggle => {
                // Paused while the room plays: pressing play means "take me back to the room",
                // never "move the room to where I stopped".
                if !playing && hold.room_plays {
                    self.notes.push(Note::Rejoin);
                    return true;
                }
                if hold.leads || playing {
                    return false;
                }
                self.notes.push(Note::Refused(action));
                true
            }
            _ if hold.leads => false,
            _ => {
                self.notes.push(Note::Refused(action));
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(leads: bool, room_plays: bool) -> Link {
        Link {
            hold: Some(Hold {
                leads,
                host: leads,
                room_plays,
                next: None,
            }),
            ..Link::default()
        }
    }

    #[test]
    fn without_a_room_nothing_is_intercepted() {
        let mut none = Link::default();
        assert_eq!(none.sharing(), Sharing::Off);
        for action in [Action::Play, Action::Toggle, Action::Seek, Action::Skip] {
            assert!(!none.intercept(action, false));
        }
        assert!(none.notes.is_empty());
    }

    #[test]
    fn a_leader_acts_freely_and_a_follower_is_told_no() {
        let mut leader = link(true, true);
        assert_eq!(leader.sharing(), Sharing::Leading);
        assert!(!leader.intercept(Action::Seek, true));
        assert!(!leader.intercept(Action::Skip, true));
        let mut follower = link(false, true);
        assert_eq!(follower.sharing(), Sharing::Following);
        for action in [Action::Play, Action::Seek, Action::Skip] {
            assert!(follower.intercept(action, true), "{action:?}");
        }
        assert_eq!(
            follower.notes,
            vec![
                Note::Refused(Action::Play),
                Note::Refused(Action::Seek),
                Note::Refused(Action::Skip)
            ]
        );
    }

    #[test]
    fn pressing_play_on_a_paused_player_while_the_room_plays_goes_back_to_the_room() {
        let mut follower = link(false, true);
        assert!(follower.intercept(Action::Toggle, false));
        assert_eq!(follower.notes, vec![Note::Rejoin]);
        // Whoever leads is the room: when the room plays and they are paused, they rejoin too.
        let mut host = link(true, true);
        assert!(host.intercept(Action::Toggle, false));
    }

    #[test]
    fn a_follower_may_pause_for_themselves_but_not_start_a_paused_room() {
        let mut follower = link(false, true);
        assert!(!follower.intercept(Action::Toggle, true));
        let mut paused_room = link(false, false);
        assert!(paused_room.intercept(Action::Toggle, false));
        assert_eq!(paused_room.notes, vec![Note::Refused(Action::Toggle)]);
        // A host starts their own room.
        assert!(!link(true, false).intercept(Action::Toggle, false));
    }
}
