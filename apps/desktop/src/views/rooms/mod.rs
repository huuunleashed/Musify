//! Nghe chung (`apps/web/src/features/rooms/` and `rooms/`): the lobby, an invite, and the room
//! itself with its queue, suggestions, chat, people and settings; the room's shared queue in
//! the Now Playing sheet; and the entries the library and the track menu have for sending music
//! to a room. What they show and do is `rooms.rs`.

mod add_tracks;
mod chat;
mod lobby;
mod queue;
mod room;
mod ui;

use rune::{Cursor, El, TextDecoration, Tx, col, el, row, text};

use super::PAGE_PAD;
use crate::app::{Load, Route, State};
use crate::art::Size;
use crate::glass::{Optics, Variant};
use crate::rooms::protocol::normalize_room_code;
use crate::rooms::{self, WIDE};
use crate::theme::{font, motion};
use crate::ui::{cover, empty_state, pulse, row_skeletons};
use crate::views::glass_panel_with;
use ui::{base, base_semibold, sm};

pub use queue::{room_queue, send_list, track_menu_item};

pub(super) mod mark {
    /// The one tinted button a page of these shows: "Vào phòng", "Mở phòng", "Nghe cùng phòng".
    pub const PRIMARY: u32 = 420;
}

/// The radio mark of "Nghe chung" (`Radio`): the nav's entry, the dock's line while sharing.
pub fn radio_icon(size: f32, color: rune::Color) -> El {
    ui::glyph(ui::Glyph::Radio, size, color, false)
}

/// A dot on the nav's "Nghe chung" while in a room; it says so, and how many chat lines wait,
/// to a screen reader (`RoomBadge`).
pub fn badge(s: &State) -> Option<El> {
    if !s.rooms.in_room() {
        return None;
    }
    let label = if s.rooms.unread > 0 {
        format!("Đang trong phòng, {} tin nhắn mới", s.rooms.unread)
    } else {
        "Đang trong phòng".to_owned()
    };
    Some(
        el().key("rooms-badge")
            .role("status")
            .label(label)
            .pin(None, Some(8.0), Some(10.0), None)
            .size(8.0, 8.0)
            .radius(4.0)
            .fill(s.theme.accent),
    )
}

/// `/rooms` and `/rooms/:code`: the room you are in, an invite, or the lobby (`RoomsPage`).
pub fn page(s: &State, width: f32, height: f32) -> El {
    s.rooms.see(width);
    let wanted = match &s.route {
        Route::Room(code) => normalize_room_code(code),
        _ => String::new(),
    };
    let in_this_room = s
        .rooms
        .live
        .as_ref()
        .is_some_and(|live| wanted.is_empty() || live.room.code == wanted);
    if in_this_room {
        room::room(s, width, height)
    } else if s.rooms.entering() {
        entering(s)
    } else if !wanted.is_empty() {
        invite(s, &wanted, width)
    } else {
        lobby::lobby(s, width)
    }
}

/// An eyebrow over a page title (`PageTitle`).
fn eyebrow_title(s: &State, eyebrow: &str, title: &str, width: f32) -> El {
    let t = &s.theme;
    col()
        .gap(4.0)
        .child(
            text(eyebrow.to_owned())
                .font(font::body())
                .color(t.text2)
                .wrap(),
        )
        .child(
            text(title.to_owned())
                .font(font::page_title(width))
                .color(t.text)
                .role("heading")
                .level(1)
                .wrap(),
        )
}

/// "Đang vào phòng…": the room is being entered.
fn entering(s: &State) -> El {
    let t = &s.theme;
    col()
        .key("rooms-entering")
        .w_full()
        .child(
            text("Đang vào phòng…")
                .role("status")
                .font(ui::sm_medium())
                .color(t.text2),
        )
        .child(
            pulse(
                el().w_full()
                    .h(56.0)
                    .radius(16.0)
                    .fill(t.hover)
                    .a11y_hidden(),
            )
            .mt(12.0),
        )
        .child(row_skeletons(4, t))
}

/// An invite link: what the room is, and one button to walk in (`Invite`).
fn invite(s: &State, code: &str, width: f32) -> El {
    let t = &s.theme;
    let room = match &s.rooms.invite {
        Load::Idle | Load::Loading => return entering(s),
        Load::Failed(message) => {
            let closed = message.is_empty();
            return col()
                .key("rooms-invite-error")
                .w_full()
                .child(empty_state(
                    "rooms-invite-gone",
                    if closed {
                        "Phòng này đã đóng"
                    } else {
                        "Không mở được phòng"
                    },
                    &if closed {
                        format!(
                            "Không còn phòng nào mang mã {code}. Phòng đã kết thúc, hoặc mọi người đã rời đi."
                        )
                    } else {
                        "Không kết nối được tới máy chủ. Kiểm tra mạng rồi thử lại.".to_owned()
                    },
                    t,
                ))
                .child(
                    text("Xem các phòng đang mở")
                        .key("rooms-invite-lobby")
                        .role("link")
                        .label("Xem các phòng đang mở")
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .font(base_semibold())
                        .color(t.text)
                        .text_decoration(TextDecoration::underline(
                            0.."Xem các phòng đang mở".len(),
                        ))
                        .on_press(|s: &mut State, tx: &mut Tx| s.go(Route::Rooms, tx))
                        .mt(20.0),
                );
        }
        Load::Ready(room) => room,
    };
    let info = &room.info;
    let thumb = room
        .track
        .as_ref()
        .map(|t| t.thumbnail.as_str())
        .filter(|u| !u.is_empty());
    let hero = row()
        .gap(20.0)
        .center_y()
        .mt(32.0)
        .child(cover(s, thumb, 128.0, 16.0, Size::Tile))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    text(
                        room.track
                            .as_ref()
                            .map_or("Chưa phát bài nào", |t| t.title.as_str())
                            .to_owned(),
                    )
                    .font(rune::TextStyle::new(18.0, 600.0).lh(28.0))
                    .color(t.text)
                    .truncate(),
                )
                .children(room.track.as_ref().map(|track| {
                    text(track.artist.clone())
                        .font(base())
                        .color(t.text2)
                        .truncate()
                }))
                .child(
                    text(format!("{} người đang nghe", room.member_count))
                        .font(sm())
                        .color(t.text3)
                        .mt(4.0),
                ),
        );
    let join = if s.account.user.is_some() {
        let code = info.code.clone();
        glass_panel_with(
            mark::PRIMARY,
            24.0,
            Variant::Tinted,
            Optics::with(12.0, 16.0),
        )
        .key("rooms-invite-join")
        .role("button")
        .label("Vào phòng")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .self_start()
        .h(48.0)
        .press_scale(0.95)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| rooms::join(s, &code))
        .child(
            row()
                .h_full()
                .px(28.0)
                .center_y()
                .child(text("Vào phòng").font(base_semibold()).color(t.on_accent)),
        )
    } else {
        row()
            .flex_wrap()
            .gaps(0.0, 5.0)
            .child(lobby::sign_in_link(s))
            .child(
                text("rồi mở lại link này để vào phòng.")
                    .font(base())
                    .color(t.text2),
            )
    };
    let mut footer = col().key("rooms-invite-actions").mt(32.0).child(join);
    if let Some(error) = &s.rooms.error {
        footer = footer.child(
            text(error.clone())
                .key("rooms-invite-error-text")
                .role("alert")
                .font(base())
                .color(t.warn)
                .wrap()
                .mt(16.0),
        );
    }
    col()
        .key("rooms-invite")
        .w_full()
        .child(eyebrow_title(
            s,
            &format!("{} mời bạn nghe chung · phòng {code}", info.host_name),
            &info.settings.name,
            width,
        ))
        .child(hero)
        .child(footer)
}
