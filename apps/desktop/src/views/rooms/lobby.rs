//! Where a listener who is not in a room chooses one, or opens their own (`Lobby.tsx`).

use rune::{Cursor, El, TextStyle, Tx, col, el, row, text};

use super::ui::{self, Glyph, base, base_semibold, display, glyph, sm, xs};
use super::{PAGE_PAD, WIDE, eyebrow_title};
use crate::app::{Load, Route, State};
use crate::rooms::protocol::{MAX_ROOM_NAME_LENGTH, RoomSummary, code_from_invite};
use crate::theme::motion;
use crate::ui::{error_notice, icon, playing_bars, row_skeletons};
use crate::views::glass_panel_with;
use crate::{glass, rooms};

/// `lg:grid-cols-[minmax(0,26rem)_minmax(0,1fr)]`, `gap-x-16`.
const LEFT_W: f32 = 416.0;
const COLUMN_GAP: f32 = 64.0;

pub(super) fn lobby(s: &State, width: f32) -> El {
    let t = &s.theme;
    let avail = (width - 2.0 * PAGE_PAD).max(320.0);
    let two = width >= WIDE;
    let (left_w, right_w) = if two {
        (LEFT_W, avail - LEFT_W - COLUMN_GAP)
    } else {
        (avail, avail)
    };

    let mut left = col().key("rooms-start").w(left_w);
    if s.account.user.is_some() {
        let opening = s.rooms.lobby.opening;
        left = left.child(
            row()
                .w_full()
                .flex_wrap()
                .gaps(12.0, 12.0)
                .child(
                    row()
                        .key("rooms-new")
                        .role("button")
                        .label("Phòng mới")
                        .expanded(opening)
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .h(48.0)
                        .px(20.0)
                        .gap(8.0)
                        .center_y()
                        .radius(24.0)
                        .fill(if opening { t.press } else { t.hover })
                        .hover_fill(t.press)
                        .press_scale(0.96)
                        .press_motion(motion::snappy(), motion::snappy())
                        .on_press(|s: &mut State| {
                            s.rooms.lobby.opening = !s.rooms.lobby.opening;
                        })
                        .child(glyph(
                            // The plus becomes a cross while the form is open.
                            if opening { Glyph::Close } else { Glyph::Plus },
                            16.0,
                            t.text,
                            false,
                        ))
                        .child(text("Phòng mới").font(base_semibold()).color(t.text)),
                )
                .child(join_by_code(s)),
        );
    } else if !s.account.restoring {
        left = left.child(
            row()
                .w_full()
                .flex_wrap()
                .gaps(0.0, 5.0)
                .child(
                    text("Phòng nghe chung cần biết bạn là ai.")
                        .font(base())
                        .color(t.text2),
                )
                .child(sign_in_link(s))
                .child(
                    text("để mở phòng hoặc vào phòng của người khác.")
                        .font(base())
                        .color(t.text2),
                ),
        );
    }
    if let Some(error) = &s.rooms.error {
        left = left.child(
            text(error.clone())
                .key("rooms-error")
                .role("alert")
                .font(base())
                .color(t.warn)
                .wrap()
                .mt(16.0),
        );
    }
    if s.account.user.is_some() && s.rooms.lobby.opening {
        left = left.child(open_room_form(s));
    }

    let body = if two {
        row()
            .w_full()
            .gap(COLUMN_GAP)
            .items_start()
            .child(left)
            .child(open_rooms(s, right_w))
    } else {
        col()
            .w_full()
            .gap(48.0)
            .child(left)
            .child(open_rooms(s, right_w))
    };
    col()
        .key("rooms-lobby")
        .w_full()
        .child(eyebrow_title(
            s,
            "Cùng một bài, cùng một nhịp, mỗi người một nơi",
            "Nghe chung",
            width,
        ))
        .child(body.mt(32.0))
}

/// "Đăng nhập", underlined, in a sentence: the way to the account page.
pub(super) fn sign_in_link(s: &State) -> El {
    let t = &s.theme;
    text("Đăng nhập")
        .key("rooms-sign-in")
        .role("link")
        .label("Đăng nhập")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .font(base_semibold())
        .color(t.text)
        .text_decoration(rune::TextDecoration::underline(0.."Đăng nhập".len()))
        .on_press(|s: &mut State, tx: &mut Tx| s.go(Route::Account, tx))
}

fn join_by_code(s: &State) -> El {
    let t = &s.theme;
    let blank = s.rooms.lobby.join.text.trim().is_empty();
    let input = ui::field(
        t,
        &s.rooms.lobby.join,
        "rooms-join-field",
        "Mã phòng hoặc link mời",
        "Mã phòng, ví dụ AUR-123",
    )
    .grow(1.0)
    .shrink()
    .min_w(0.0)
    .on_edit(|s: &mut State| &mut s.rooms.lobby.join)
    .on_submit(|s: &mut State, _: &mut Tx| submit_join(s));
    row()
        .key("rooms-join")
        .grow(1.0)
        .min_w(256.0)
        .gap(8.0)
        .child(input)
        .child(ui::ink_button(
            t,
            "rooms-join-go",
            "Vào",
            !blank,
            Some(icon(crate::ui::Icon::ArrowRight, 16.0, t.on_accent)),
            |s: &mut State, _: &mut Tx| submit_join(s),
        ))
}

/// A pasted invite link works as well as the bare code.
fn submit_join(s: &mut State) {
    let code = code_from_invite(&s.rooms.lobby.join.text);
    if s.rooms.lobby.join.text.trim().is_empty() {
        return;
    }
    rooms::join(s, &code);
}

fn open_room_form(s: &State) -> El {
    let t = &s.theme;
    let l = &s.rooms.lobby;
    let connecting = s.rooms.connection == rooms::Connection::Connecting;
    let fallback = format!(
        "Phòng của {}",
        s.account
            .user
            .as_ref()
            .map(crate::account::model::display_name)
            .unwrap_or_default()
    );
    let name = ui::field(t, &l.name, "rooms-open-name", "Tên phòng", &fallback)
        .w_full()
        .max_len(MAX_ROOM_NAME_LENGTH)
        .on_edit(|s: &mut State| &mut s.rooms.lobby.name)
        .on_submit(|s: &mut State, _: &mut Tx| rooms::open(s));
    let submit = glass_panel_with(
        super::mark::PRIMARY,
        24.0,
        glass::Variant::Tinted,
        glass::Optics::with(12.0, 16.0),
    )
    .key("rooms-open")
    .role("button")
    .label(if connecting {
        "Đang mở phòng…"
    } else {
        "Mở phòng"
    })
    .disabled(connecting)
    .focusable(!connecting)
    .press_on_return()
    .cursor(Cursor::Pointer)
    .self_start()
    .h(48.0)
    .press_scale(0.95)
    .press_motion(motion::snappy(), motion::snappy())
    .opacity(if connecting { 0.6 } else { 1.0 })
    .on_press(|s: &mut State| {
        if s.rooms.connection != rooms::Connection::Connecting {
            rooms::open(s);
        }
    })
    .child(
        row().h_full().px(24.0).center_y().child(
            text(if connecting {
                "Đang mở phòng…"
            } else {
                "Mở phòng"
            })
            .font(base_semibold())
            .color(t.on_accent),
        ),
    );
    col()
        .key("rooms-open-form")
        .w_full()
        .mt(24.0)
        .gap(16.0)
        .child(name)
        .child(ui::switch(
            t,
            "rooms-open-public",
            "Công khai",
            "Ai cũng thấy phòng trong danh sách. Tắt đi thì chỉ vào được bằng mã.",
            l.is_public,
            |s: &mut State| s.rooms.lobby.is_public = !s.rooms.lobby.is_public,
        ))
        .child(ui::switch(
            t,
            "rooms-open-guests",
            "Khách được điều khiển",
            "Mọi người đều phát, dừng, tua và chuyển bài được.",
            l.allow_guest_control,
            |s: &mut State| s.rooms.lobby.allow_guest_control = !s.rooms.lobby.allow_guest_control,
        ))
        .child(ui::switch(
            t,
            "rooms-open-approval",
            "Duyệt bài của khách",
            "Bài khách gửi nằm ở mục Đề xuất cho tới khi bạn đồng ý.",
            l.require_approval,
            |s: &mut State| s.rooms.lobby.require_approval = !s.rooms.lobby.require_approval,
        ))
        .child(submit)
}

fn open_rooms(s: &State, width: f32) -> El {
    let t = &s.theme;
    let head = text("Phòng đang mở")
        .font(display(24.0, 32.0))
        .color(t.text)
        .role("heading")
        .level(2);
    let body = match &s.rooms.lobby.rooms {
        Load::Idle | Load::Loading => row_skeletons(3, t).mt(32.0),
        Load::Failed(message) => error_notice(
            "rooms-lobby-error",
            "Không tải được danh sách phòng",
            message,
            t,
            rooms::retry_lobby,
        ),
        Load::Ready(list) if list.is_empty() => {
            text("Chưa có phòng công khai nào. Mở một phòng và gửi mã cho bạn bè để cùng nghe.")
                .key("rooms-none")
                .font(base())
                .color(t.text2)
                .wrap()
                .mt(12.0)
        }
        Load::Ready(list) => {
            let mut grid = el()
                .key("rooms-open-list")
                .w_full()
                .mt(16.0)
                .auto_fill_columns(384.0)
                .gaps(0.0, 32.0);
            for (i, room) in list.iter().enumerate() {
                grid = grid.child(crate::ui::rise_in(room_row(s, room), i));
            }
            grid
        }
    };
    col()
        .key("rooms-open-rooms")
        .w(width)
        .child(head)
        .child(body)
}

/// One open room: its track, its host, who is listening (`RoomRow`).
fn room_row(s: &State, room: &RoomSummary) -> El {
    let t = &s.theme;
    let code = room.info.code.clone();
    let signed_in = s.account.user.is_some();
    let thumb = room
        .track
        .as_ref()
        .map(|t| t.thumbnail.as_str())
        .filter(|u| !u.is_empty());
    let now = match &room.track {
        Some(track) => format!("{} · {}", track.title, track.artist),
        None => "Chưa phát bài nào".to_owned(),
    };
    let mut line = row()
        .key(format!("rooms-row-{code}"))
        .role("button")
        .label(format!("{}, {}", room.info.settings.name, now))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_w(0.0)
        .padding(8.0)
        .pr(16.0)
        .gap(16.0)
        .center_y()
        .radius(16.0)
        .hover_fill(t.hover)
        .press_fill(t.press)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            if signed_in {
                rooms::join(s, &code);
            } else {
                // Signed out: the invite page says what the room is and asks for a sign-in.
                s.go(Route::Room(code.clone()), tx);
            }
        })
        .child(crate::ui::cover(
            s,
            thumb,
            64.0,
            12.0,
            crate::art::Size::Thumb,
        ))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    text(room.info.settings.name.clone())
                        .font(TextStyle::new(16.0, 600.0).lh(24.0))
                        .color(t.text)
                        .truncate(),
                )
                .child(text(now).font(sm()).color(t.text2).truncate())
                .child(
                    text(format!(
                        "{} · {} người đang nghe",
                        room.info.host_name, room.member_count
                    ))
                    .font(xs())
                    .color(t.text3)
                    .truncate(),
                ),
        );
    if room.is_playing {
        line = line.child(playing_bars(true, t));
    }
    line
}
