//! Find a track without leaving the room, and send it to the queue (or to the host)
//! (`AddTracks.tsx`).

use rune::{Align, Cursor, El, Tx, col, el, row, text, text_input};

use super::ui::{self, Glyph, base, glyph, sm};
use crate::api::Track;
use crate::app::{Load, State};
use crate::rooms::protocol::MAX_NOTE_LENGTH;
use crate::rooms::{self, protocol::to_room_track};
use crate::theme::motion;
use crate::ui::{Icon, icon, pulse};

/// A handful is enough to pick from; the search page has the rest.
const RESULT_COUNT: usize = 6;

pub(super) fn add_tracks(s: &State) -> El {
    let t = &s.theme;
    let direct = s.rooms.adds_directly() == Some(true);
    let ui = &s.rooms.ui;
    let verb = if direct {
        "Thêm vào hàng chờ chung"
    } else {
        "Đề xuất cho phòng"
    };
    let input = text_input(&ui.search, base())
        .single_line()
        .align_y(Align::Center)
        .key("room-search-field")
        .label(if direct {
            "Tìm bài để thêm vào hàng chờ chung"
        } else {
            "Tìm bài để đề xuất cho phòng"
        })
        .placeholder(
            if direct {
                "Tìm bài để thêm vào hàng chờ"
            } else {
                "Tìm bài để đề xuất"
            },
            t.text3,
        )
        .color(t.text)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .on_edit(|s: &mut State| &mut s.rooms.ui.search)
        .on_input_change(|s: &mut State, _: &mut Tx| rooms::search_typed(s));
    let mut out = col().key("room-add").w_full().child(
        row()
            .key("room-search")
            .role("search")
            .w_full()
            .h(48.0)
            .pl(20.0)
            .pr(16.0)
            .gap(12.0)
            .center_y()
            .radius(24.0)
            .fill(t.hover)
            .child(icon(Icon::Search, 16.0, t.text2))
            .child(input),
    );

    if ui.query.chars().count() < 2 {
        return out;
    }
    match &ui.results {
        Load::Idle => {}
        Load::Loading => {
            let mut rows = col().w_full().mt(8.0).gap(4.0).a11y_hidden();
            for _ in 0..3 {
                rows = rows.child(el().w_full().h(56.0).radius(12.0).fill(t.hover));
            }
            out = out.child(pulse(rows));
        }
        Load::Failed(_) => {
            out = out.child(
                text("Không tìm được lúc này. Thử lại sau giây lát.")
                    .key("room-search-error")
                    .role("alert")
                    .font(sm())
                    .color(t.warn)
                    .wrap()
                    .mt(12.0),
            );
        }
        Load::Ready(found) if found.is_empty() => {
            out = out.child(
                text(format!("Không thấy bài nào cho “{}”.", ui.query))
                    .key("room-search-none")
                    .font(sm())
                    .color(t.text2)
                    .wrap()
                    .mt(12.0),
            );
        }
        Load::Ready(found) => {
            let live = s.rooms.live.as_ref();
            let sent = |id: &str| {
                live.is_some_and(|l| {
                    l.queue.iter().any(|q| q.track.id == id)
                        || l.suggestions.iter().any(|g| g.track.id == id)
                })
            };
            // A suggestion goes to the host, who may like to know why.
            if !direct {
                out = out.child(
                    text_input(&ui.note, sm())
                        .single_line()
                        .align_y(Align::Center)
                        .key("room-search-note")
                        .label("Lời nhắn kèm đề xuất")
                        .placeholder("Lời nhắn kèm đề xuất (không bắt buộc)", t.text3)
                        .max_len(MAX_NOTE_LENGTH)
                        .color(t.text)
                        .w_full()
                        .h(40.0)
                        .px(20.0)
                        .radius(20.0)
                        .fill(t.hover)
                        .focus_fill(t.press)
                        .mt(8.0)
                        .on_edit(|s: &mut State| &mut s.rooms.ui.note),
                );
            }
            let mut list = el()
                .key("room-search-results")
                .role("list")
                .label("Kết quả tìm kiếm")
                .w_full()
                .mt(8.0)
                .auto_fill_columns(400.0)
                .gaps(0.0, 32.0);
            for track in found.iter().take(RESULT_COUNT) {
                list = list.child(result_row(s, track, verb, sent(&track.id)));
            }
            out = out.child(list);
        }
    }
    out
}

fn result_row(s: &State, track: &Track, verb: &str, done: bool) -> El {
    let t = &s.theme;
    let room_track = to_room_track(track);
    let id = track.id.clone();
    let picked = track.clone();
    let label = if done {
        format!("{} đã được gửi", track.title)
    } else {
        format!("{verb}: {}", track.title)
    };
    let mut button = el()
        .key(format!("room-search-add-{id}"))
        .role("button")
        .label(label.clone())
        .help(label)
        .disabled(done)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .fill(if done {
            rune::Color::TRANSPARENT
        } else {
            t.hover
        })
        .child(glyph(
            if done { Glyph::Check } else { Glyph::Plus },
            16.0,
            if done { t.text3 } else { t.text },
            false,
        ));
    if !done {
        button = button
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_fill(t.press)
            .press_scale(0.92)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(move |s: &mut State| {
                let note = s.rooms.ui.note.text.clone();
                rooms::add_track(s, &picked, &note);
                s.rooms.ui.note.replace_text("");
            });
    }
    row()
        .key(format!("room-search-row-{id}"))
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .center_y()
        .radius(12.0)
        .child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .px(8.0)
                .py(6.0)
                .child(ui::track_cell(s, &room_track, track.artist.clone(), None)),
        )
        .child(button)
}
