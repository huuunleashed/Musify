//! The room's shared queue, which the room page and the Now Playing sheet both show
//! (`rooms/RoomQueue.tsx`), and the ways to send music to a room from elsewhere: a whole list
//! (`rooms/SendListToRoom.tsx`) and a track's menu entry (`tracks/TrackMenu.tsx`).

use rune::{Cursor, El, col, el, row, text};

use super::ui::{self, Glyph, base, base_semibold, glyph, sm, sm_medium, xs_tabular};
use crate::api::{Track, format_time};
use crate::app::State;
use crate::rooms;
use crate::theme::{font, motion};
use crate::ui::{Icon, icon};

/// The room's shared queue (`RoomQueue`): what is waiting, who added it, and the way to take it
/// out again.
pub fn room_queue(s: &State, scope: &str) -> El {
    let t = &s.theme;
    let Some(live) = &s.rooms.live else {
        return el().key(format!("{scope}-none"));
    };
    let leads = s.rooms.sharing() == crate::player::Sharing::Leading;
    if live.queue.is_empty() {
        return text(if leads {
            "Hàng chờ chung đang trống. Hết bài này, Musify phát tiếp từ hàng chờ của bạn hoặc \
             những bài tương tự."
        } else {
            "Hàng chờ chung đang trống. Tìm một bài để gửi cho phòng."
        })
        .key(format!("{scope}-empty"))
        .font(base())
        .color(t.text2)
        .wrap();
    }
    let user = s.rooms.user_id.as_deref();
    let is_host = s.rooms.is_host();
    let mut head = row()
        .w_full()
        .min_h(36.0)
        .mb(8.0)
        .justify_between()
        .center_y()
        .gap(12.0)
        .child(
            text(format!("{} bài đang chờ", live.queue.len()))
                .font(sm())
                .color(t.text2),
        );
    if leads {
        head = head.child(
            row()
                .key(format!("{scope}-next"))
                .role("button")
                .label("Phát bài tiếp")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(14.0)
                .gap(8.0)
                .center_y()
                .radius(18.0)
                .fill(t.hover)
                .hover_fill(t.press)
                .press_scale(0.96)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(|s: &mut State| s.next())
                .child(icon(Icon::Next, 16.0, t.text))
                .child(text("Phát bài tiếp").font(sm_medium()).color(t.text)),
        );
    }
    let mut grid = el()
        .key(format!("{scope}-rows"))
        .w_full()
        .auto_fill_columns(400.0)
        .gaps(0.0, 32.0);
    for track in &live.queue {
        let id = track.track.id.clone();
        let mut line = row()
            .key(format!("{scope}-{id}"))
            .w_full()
            .min_w(0.0)
            .gap(4.0)
            .center_y()
            .radius(12.0);
        let by = track
            .added_by
            .as_ref()
            .map(|p| format!(" · {} thêm", p.name))
            .unwrap_or_default();
        line = line.child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .px(8.0)
                .py(6.0)
                .gap(12.0)
                .center_y()
                .child(ui::track_cell(
                    s,
                    &track.track,
                    format!("{}{by}", track.track.artist),
                    Some(&track.note),
                ))
                .child(
                    text(if track.track.duration > 0.0 {
                        format_time(track.track.duration)
                    } else {
                        String::new()
                    })
                    .font(xs_tabular())
                    .color(t.text3),
                ),
        );
        // The server lets the host remove anything and members remove their own.
        if is_host || track.added_by.as_ref().map(|p| p.id.as_str()) == user {
            let remove = id.clone();
            line = line.child(ui::icon_button(
                t,
                &format!("{scope}-remove-{id}"),
                &format!("Xóa {} khỏi hàng chờ chung", track.track.title),
                Glyph::Close,
                move |s: &mut State, _: &mut rune::Tx| rooms::remove_from_queue(s, &remove),
            ));
        }
        grid = grid.child(line);
    }
    col().key(scope.to_owned()).w_full().child(head).child(grid)
}

/// "Thêm vào hàng chờ phòng": sends a whole list to the room's queue (`SendListToRoom`). There
/// only for members whose tracks go straight into the queue; anyone else suggests tracks one at
/// a time. `list` names what `State`'s lists know by key, read when the button is pressed.
pub fn send_list(s: &State, key: &str, list: &'static str, name: String) -> Option<El> {
    if s.rooms.adds_directly() != Some(true) {
        return None;
    }
    let t = &s.theme;
    Some(
        row()
            .key(key.to_owned())
            .role("button")
            .label("Thêm vào hàng chờ phòng")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .h(48.0)
            .px(20.0)
            .gap(8.0)
            .center_y()
            .radius(24.0)
            .fill(t.hover)
            .hover_fill(t.press)
            .press_scale(0.96)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(move |s: &mut State| {
                let tracks = s.library.list(list).unwrap_or_default();
                rooms::add_tracks(s, &tracks, &name);
            })
            .child(glyph(Glyph::Radio, 16.0, t.text, false))
            .child(
                text("Thêm vào hàng chờ phòng")
                    .font(base_semibold())
                    .color(t.text),
            ),
    )
}

/// A track's menu entry for the room: "Thêm vào hàng chờ phòng", or "Đề xuất cho phòng" when
/// the host decides. Not there outside a room.
pub fn track_menu_item(s: &State, track: &Track) -> Option<El> {
    let direct = s.rooms.adds_directly()?;
    let t = &s.theme;
    let label = if direct {
        "Thêm vào hàng chờ phòng"
    } else {
        "Đề xuất cho phòng"
    };
    let track = track.clone();
    Some(
        row()
            .key("track-menu-room")
            .role("menuitem")
            .label(label)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .w_full()
            .min_h(44.0)
            .px(12.0)
            .gap(12.0)
            .radius(16.0)
            .center_y()
            .hover_fill(t.press)
            .on_press(move |s: &mut State| {
                rooms::add_track(s, &track, "");
                s.library.menu = None;
            })
            .child(
                el().size(20.0, 20.0)
                    .center()
                    .child(glyph(Glyph::Radio, 16.0, t.text2, false)),
            )
            .child(text(label).font(font::medium()).color(t.text).truncate()),
    )
}
