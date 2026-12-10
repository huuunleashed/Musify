//! Trang chủ. For now: what Vietnam is playing (the server's chart), as big covers and a list.
//! The web app's home (mixes, moods and genres, the stats strip) is still to be ported.

use rune::{Cursor, El, col, el, row, text};

use crate::app::{Load, State};
use crate::art::Size;
use crate::theme::{font, motion};
use crate::ui::{Icon, cover, icon, text_button, track_row};

const TILE_TARGET: f32 = 184.0;
const GAP: f32 = 18.0;
const TILES: usize = 12;

pub fn home(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let head = col()
        .gap(6.0)
        .child(
            text("Trang chủ")
                .font(font::display())
                .color(t.text)
                .role("heading")
                .level(1),
        )
        .child(
            text("Những bài đang được nghe nhiều nhất ở Việt Nam")
                .font(font::body())
                .color(t.text2),
        );
    let body = match &s.chart {
        Load::Idle | Load::Loading => text("Đang tải bảng xếp hạng…")
            .font(font::body())
            .color(t.text3)
            .key("chart-loading"),
        Load::Failed(msg) => col()
            .key("chart-error")
            .gap(12.0)
            .child(text(msg.clone()).font(font::body()).color(t.text2).wrap())
            .child(
                text_button("chart-retry", "Thử lại", false, t)
                    .on_press(|s: &mut State| s.load_chart()),
            ),
        Load::Ready(chart) => {
            let avail = (window_w - 2.0 * super::PAGE_PAD).max(320.0);
            let cols = ((avail + GAP) / (TILE_TARGET + GAP)).floor().max(2.0);
            let tile = ((avail - GAP * (cols - 1.0)) / cols).floor();
            let mut tiles = el().key("chart-tiles").w_full().flex_wrap().gap(GAP);
            for i in 0..chart.results.len().min(TILES) {
                tiles = tiles.child(chart_tile(s, i, tile));
            }
            let mut list = col().key("chart-list").w_full().gap(2.0);
            for i in TILES..chart.results.len() {
                list = list.child(track_row(s, "chart", &chart.results, i));
            }
            col().w_full().gap(30.0).child(tiles).child(
                col()
                    .w_full()
                    .gap(10.0)
                    .child(
                        text(chart.meta.title.clone())
                            .font(font::title())
                            .color(t.text)
                            .role("heading")
                            .level(2),
                    )
                    .child(list),
            )
        }
    };
    col().w_full().gap(26.0).child(head).child(body)
}

fn chart_tile(s: &State, index: usize, size: f32) -> El {
    let t = &s.theme;
    let Some(track) = s.chart.ready().and_then(|c| c.results.get(index)) else {
        return el();
    };
    let current = s.playback.current().is_some_and(|c| c.id == track.id);
    let badge = el()
        .absolute(10.0, 10.0)
        .h(26.0)
        .px(9.0)
        .radius(13.0)
        .center()
        .fill(t.shadow)
        .child(
            text(format!("#{}", index + 1))
                .font(font::tiny())
                .color(t.text),
        );
    let play = el()
        .key(format!("chart-tile-play-{index}"))
        .absolute(size - 58.0, size - 58.0)
        .size(46.0, 46.0)
        .radius(23.0)
        .center()
        .fill(t.text)
        .shadow(4.0, 14.0, t.shadow)
        .transition(rune::Transition::opacity())
        .a11y_hidden()
        .child(icon(
            if s.playback.is_playing() {
                Icon::Pause
            } else {
                Icon::Play
            },
            22.0,
            t.on_accent,
        ));
    let mut art = el()
        .size(size, size)
        .child(
            cover(s, track.thumbnail.as_deref(), size, 16.0, Size::Tile)
                .shadow(6.0, 22.0, t.shadow),
        )
        .child(badge);
    if current {
        art = art.child(play);
    }
    col()
        .key(format!("chart-tile-{index}"))
        .role("button")
        .label(format!("{} – {}", track.title, track.artist))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w(size)
        .gap(10.0)
        .hover_scale(1.025)
        .press_scale(0.98)
        .hover_motion(motion::snappy(), motion::snappy())
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| {
            if s.playback.current().is_some_and(|c| {
                s.chart
                    .ready()
                    .and_then(|ch| ch.results.get(index))
                    .is_some_and(|t| t.id == c.id)
            }) {
                s.toggle();
            } else {
                s.play_from("chart", index);
            }
        })
        .child(art)
        .child(
            col()
                .w(size)
                .gap(3.0)
                .child(
                    text(track.title.clone())
                        .font(font::strong())
                        .color(if current { t.accent } else { t.text })
                        .truncate(),
                )
                .child(
                    row().child(
                        text(track.artist.clone())
                            .font(font::small())
                            .color(t.text2)
                            .truncate(),
                    ),
                ),
        )
}
