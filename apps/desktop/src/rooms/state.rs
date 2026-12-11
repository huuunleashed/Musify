//! What a member knows about the room they are in, and how each server event changes it
//! (`apps/web/src/rooms/state.ts`).

use super::protocol::{
    Author, ChatMessage, HistoryEntry, MAX_MESSAGES, Member, QueuedTrack, RoomInfo, RoomPlayback,
    RoomSnapshot, ServerEvent, Suggestion,
};

#[derive(Clone, Debug, PartialEq)]
pub struct RoomState {
    pub room: RoomInfo,
    pub playback: RoomPlayback,
    pub queue: Vec<QueuedTrack>,
    pub history: Vec<HistoryEntry>,
    pub suggestions: Vec<Suggestion>,
    pub members: Vec<Member>,
    pub messages: Vec<ChatMessage>,
}

pub fn from_snapshot(snapshot: RoomSnapshot) -> RoomState {
    RoomState {
        room: snapshot.info,
        playback: snapshot.playback,
        queue: snapshot.queue,
        history: snapshot.history,
        suggestions: snapshot.suggestions,
        members: snapshot.members,
        messages: snapshot.messages,
    }
}

/// Most votes first; between equals, the one that has waited longest.
pub fn rank_suggestions(suggestions: &mut [Suggestion]) {
    suggestions.sort_by(|a, b| {
        b.votes
            .len()
            .cmp(&a.votes.len())
            .then(a.created_at.total_cmp(&b.created_at))
    });
}

/// A connection that drops and comes back within this long is not worth two chat lines.
const BLIP_MS: f64 = 60_000.0;

/// "<name> đã rời phòng." -> the name.
fn left(text: &str) -> Option<&str> {
    text.strip_suffix(" đã rời phòng.")
        .filter(|n| !n.is_empty())
}

/// The conversation without reconnect noise. The server writes "A left" and "A joined" every
/// time A's connection drops and returns (a reload, a tunnel, a phone waking up), which can bury
/// what people actually said.
pub fn without_blips(messages: &[ChatMessage]) -> Vec<&ChatMessage> {
    let mut kept: Vec<&ChatMessage> = Vec::with_capacity(messages.len());
    for message in messages {
        let previous = kept.last().copied();
        let name = previous
            .filter(|p| p.kind == Author::System)
            .and_then(|p| left(&p.text));
        if let (Some(name), Some(previous)) = (name, previous)
            && message.kind == Author::System
            && message.text == format!("{name} đã tham gia phòng.")
            && message.created_at - previous.created_at < BLIP_MS
        {
            kept.pop();
            continue;
        }
        kept.push(message);
    }
    kept
}

/// Applies one event. Events that do not change the room's state leave it untouched, and say so.
pub fn reduce(state: &mut RoomState, event: ServerEvent) -> bool {
    match event {
        ServerEvent::State(snapshot) => *state = from_snapshot(*snapshot),
        ServerEvent::Sync(sync) => state.playback = sync.playback,
        ServerEvent::Queue(queue) => state.queue = queue,
        ServerEvent::History(history) => state.history = history,
        ServerEvent::Recommendations(mut suggestions) => {
            rank_suggestions(&mut suggestions);
            state.suggestions = suggestions;
        }
        ServerEvent::Members {
            host_user_id,
            members,
        } => {
            let host_name = members
                .iter()
                .find(|member| member.id() == host_user_id)
                .map(|member| member.name().to_owned());
            state.members = members;
            state.room.host_user_id = host_user_id;
            if let Some(name) = host_name {
                state.room.host_name = name;
            }
        }
        ServerEvent::Settings(settings) => state.room.settings = settings,
        ServerEvent::Chat(line) => {
            // A reconnect replays the snapshot, so a line may arrive twice.
            if state.messages.iter().any(|m| m.id == line.id) {
                return false;
            }
            state.messages.push(line);
            let extra = state.messages.len().saturating_sub(MAX_MESSAGES);
            state.messages.drain(..extra);
        }
        ServerEvent::Closed { .. } | ServerEvent::Error { .. } | ServerEvent::Pong { .. } => {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::protocol::{Person, RoomSettings, RoomSync, RoomTrack};
    use super::*;

    fn track(id: &str) -> RoomTrack {
        RoomTrack {
            id: id.into(),
            title: "T".into(),
            artist: "A".into(),
            thumbnail: String::new(),
            duration: 200.0,
        }
    }

    fn person(id: &str) -> Person {
        Person {
            id: id.into(),
            name: id.to_uppercase(),
            avatar_url: None,
        }
    }

    fn member(id: &str, is_host: bool) -> Member {
        Member {
            person: person(id),
            joined_at: 1.0,
            is_host,
        }
    }

    fn line(id: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            kind: Author::System,
            user: None,
            text: id.into(),
            mentions: Vec::new(),
            created_at: 1.0,
        }
    }

    fn system(id: &str, text: &str, created_at: f64) -> ChatMessage {
        ChatMessage {
            text: text.into(),
            created_at,
            ..line(id)
        }
    }

    fn suggestion(id: &str, votes: &[&str], created_at: f64) -> Suggestion {
        Suggestion {
            id: id.into(),
            track: track(id),
            note: String::new(),
            by: Some(person("g")),
            votes: votes.iter().map(|v| (*v).to_owned()).collect(),
            created_at,
        }
    }

    fn snapshot() -> RoomSnapshot {
        RoomSnapshot {
            info: RoomInfo {
                settings: RoomSettings {
                    name: "Phòng thử".into(),
                    is_public: true,
                    allow_guest_control: false,
                    require_approval_for_requests: true,
                },
                code: "AUR-123".into(),
                host_user_id: "host".into(),
                host_name: "HOST".into(),
                created_at: 1.0,
            },
            playback: RoomPlayback {
                track: Some(track("a")),
                is_playing: true,
                position_sec: 0.0,
                updated_at: 1.0,
            },
            queue: Vec::new(),
            history: Vec::new(),
            suggestions: Vec::new(),
            members: vec![member("host", true), member("g", false)],
            messages: vec![line("m1")],
            server_now: 5.0,
        }
    }

    #[test]
    fn a_snapshot_separates_what_the_room_is_from_what_is_in_it() {
        let state = from_snapshot(snapshot());
        assert_eq!(state.room.code, "AUR-123");
        assert_eq!(state.room.settings.name, "Phòng thử");
        assert_eq!(state.members.len(), 2);
    }

    #[test]
    fn the_host_moves_when_the_members_list_says_so() {
        let mut state = from_snapshot(snapshot());
        reduce(
            &mut state,
            ServerEvent::Members {
                host_user_id: "g".into(),
                members: vec![member("g", true)],
            },
        );
        assert_eq!(state.room.host_user_id, "g");
        assert_eq!(state.room.host_name, "G");
        assert_eq!(state.members.len(), 1);
    }

    #[test]
    fn settings_apply_without_touching_who_the_host_is() {
        let mut state = from_snapshot(snapshot());
        reduce(
            &mut state,
            ServerEvent::Settings(RoomSettings {
                name: "Mới".into(),
                is_public: false,
                allow_guest_control: true,
                require_approval_for_requests: false,
            }),
        );
        assert_eq!(state.room.settings.name, "Mới");
        assert!(!state.room.settings.is_public);
        assert_eq!(
            (state.room.host_user_id.as_str(), state.room.code.as_str()),
            ("host", "AUR-123")
        );
    }

    #[test]
    fn the_rooms_playback_comes_from_a_sync() {
        let mut state = from_snapshot(snapshot());
        let playback = RoomPlayback {
            track: None,
            is_playing: false,
            position_sec: 0.0,
            updated_at: 9.0,
        };
        reduce(
            &mut state,
            ServerEvent::Sync(RoomSync {
                playback: playback.clone(),
                server_now: 9.0,
                sender_id: "host".into(),
                force_seek: false,
                is_heartbeat: true,
            }),
        );
        assert_eq!(state.playback, playback);
    }

    #[test]
    fn a_chat_line_is_appended_once() {
        let mut state = from_snapshot(snapshot());
        assert!(reduce(&mut state, ServerEvent::Chat(line("m2"))));
        let ids: Vec<&str> = state.messages.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["m1", "m2"]);
        assert!(!reduce(&mut state, ServerEvent::Chat(line("m2"))));
        assert_eq!(state.messages.len(), 2);
    }

    #[test]
    fn only_the_latest_lines_are_kept() {
        let mut state = from_snapshot(snapshot());
        for index in 0..MAX_MESSAGES + 10 {
            reduce(&mut state, ServerEvent::Chat(line(&format!("x{index}"))));
        }
        assert_eq!(state.messages.len(), MAX_MESSAGES);
        assert_eq!(
            state.messages.last().map(|m| m.id.clone()),
            Some(format!("x{}", MAX_MESSAGES + 9))
        );
    }

    #[test]
    fn events_that_are_not_about_the_rooms_state_leave_it_alone() {
        let mut state = from_snapshot(snapshot());
        let before = state.clone();
        assert!(!reduce(&mut state, ServerEvent::Pong { server_now: 1.0 }));
        assert!(!reduce(
            &mut state,
            ServerEvent::Error {
                message: "x".into(),
                fatal: false
            }
        ));
        assert_eq!(state, before);
    }

    fn ids<'a>(messages: &[&'a ChatMessage]) -> Vec<&'a str> {
        messages.iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn a_member_leaving_and_coming_straight_back_is_dropped() {
        let all = [
            system("1", "An đã tham gia phòng.", 0.0),
            system("2", "An đã rời phòng.", 10_000.0),
            system("3", "An đã tham gia phòng.", 12_000.0),
            system("4", "An đã rời phòng.", 20_000.0),
            system("5", "An đã tham gia phòng.", 21_000.0),
        ];
        assert_eq!(ids(&without_blips(&all)), ["1"]);
    }

    #[test]
    fn a_real_departure_is_kept() {
        let all = [
            system("1", "An đã rời phòng.", 0.0),
            system("2", "Bình đã tham gia phòng.", 1000.0),
            system("3", "An đã tham gia phòng.", 2000.0),
        ];
        assert_eq!(ids(&without_blips(&all)), ["1", "2", "3"]);
    }

    #[test]
    fn a_return_after_a_long_absence_is_kept() {
        let all = [
            system("1", "An đã rời phòng.", 0.0),
            system("2", "An đã tham gia phòng.", 600_000.0),
        ];
        assert_eq!(ids(&without_blips(&all)), ["1", "2"]);
    }

    #[test]
    fn what_people_wrote_is_never_touched() {
        let said = ChatMessage {
            kind: Author::User,
            user: Some(super::super::protocol::ChatAuthor {
                person: person("a"),
                is_host: false,
            }),
            ..system("2", "An đã tham gia phòng.", 1000.0)
        };
        let all = [system("1", "An đã rời phòng.", 0.0), said];
        assert_eq!(ids(&without_blips(&all)), ["1", "2"]);
    }

    #[test]
    fn the_most_wanted_suggestion_comes_first_and_the_longest_waiting_among_equals() {
        let mut ranked = vec![
            suggestion("late", &["a"], 30.0),
            suggestion("popular", &["a", "b"], 20.0),
            suggestion("early", &["a"], 10.0),
        ];
        rank_suggestions(&mut ranked);
        let order: Vec<&str> = ranked.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(order, ["popular", "early", "late"]);
    }
}
