//! A mix Musify made, opened as a page (`apps/web/src/features/home/MixPage.tsx`), laid out as
//! the web's `CollectionView`: the mosaic beside the title and the actions, then the tracks.
//! Some mixes are the listener's own tracks; the discover and artist mixes ask the server, once
//! a day (`browse::MixPage`).

use rune::{El, TextStyle, col, el, row, text};

use super::collection::{eyebrow, play_all, save_to_library, shuffle_all};
use crate::api::Track;
use crate::app::{Load, State};
use crate::art::Size;
use crate::browse::{self, MixCard};
use crate::catalog::total_length;
use crate::glass::Optics;
use crate::theme::font;
use crate::ui::{cover, empty_state, error_notice, row_skeletons, track_row};

/// The cover column: `minmax(0,15rem)`, `lg:minmax(0,19rem)`.
fn art_width(window_w: f32) -> f32 {
    if window_w >= 1024.0 { 304.0 } else { 240.0 }
}

pub fn mix(s: &State, id: &str, window_w: f32) -> El {
    let t = &s.theme;
    let Some(page) = s.browse.mix.as_ref().filter(|m| m.id == id) else {
        return row_skeletons(8, t).key("mix-loading");
    };
    let Some(card) = &page.card else {
        return empty_state(
            "mix-missing",
            "Mix này chưa có",
            "Mix được tạo từ những gì bạn nghe. Nghe thêm một chút rồi quay lại nhé.",
            t,
        );
    };
    if let Some(tracks) = page.tracks() {
        return opened(s, card, tracks, window_w);
    }
    match &page.fetched {
        Load::Failed(message) => error_notice(
            "mix-error",
            "Không tạo được mix lúc này.",
            message,
            t,
            browse::retry_mix,
        ),
        _ => row_skeletons(8, t).key("mix-loading"),
    }
}

/// Four covers in a square for a list with no cover of its own (`Mosaic`).
fn mosaic(s: &State, tracks: &[Track], size: f32) -> El {
    let covers: Vec<&str> = tracks
        .iter()
        .filter_map(|t| t.thumbnail.as_deref())
        .take(4)
        .collect();
    if covers.len() < 4 {
        return cover(s, covers.first().copied(), size, 0.0, Size::Cover);
    }
    let mut grid = el().size(size, size).flex_wrap();
    for url in covers {
        grid = grid.child(cover(s, Some(url), size / 2.0, 0.0, Size::Quarter));
    }
    grid
}

fn opened(s: &State, card: &MixCard, tracks: &[Track], window_w: f32) -> El {
    let t = &s.theme;
    let art = art_width(window_w);
    let has_tracks = !tracks.is_empty();
    let about = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(eyebrow("Mix dành cho bạn", t))
        .child(
            // `font-display text-5xl xl:text-6xl font-bold leading-tight`.
            text(card.title.clone())
                .font({
                    let size = if window_w >= 1280.0 { 60.0 } else { 48.0 };
                    font::display_face(size, 700.0).lh(size * 1.25)
                })
                .color(t.text)
                .wrap()
                .mt(4.0)
                .role("heading")
                .level(1),
        )
        .child(
            text(card.subtitle.clone())
                .font(TextStyle::new(18.0, 400.0))
                .color(t.text2)
                .mt(8.0),
        )
        .child(
            text(format!("{} bài · {}", tracks.len(), total_length(tracks)))
                .font(font::body())
                .color(t.text3)
                .mt(4.0),
        )
        .child(
            row()
                .mt(20.0)
                .gap(8.0)
                .flex_wrap()
                .child(play_all(
                    s,
                    "mix-play",
                    // `CollectionView`: optics={{ bezel: 14, refraction: 20 }}.
                    Optics::with(14.0, 20.0),
                    48.0,
                    20.0,
                    has_tracks,
                    |s: &mut State| browse::play_mix(s, false),
                ))
                .child(shuffle_all(
                    s,
                    "mix-shuffle",
                    48.0,
                    20.0,
                    has_tracks,
                    |s: &mut State| browse::play_mix(s, true),
                ))
                .child(save_to_library(s, "mix-save", &card.title, tracks)),
        );
    let header = row()
        .key("mix-header")
        .w_full()
        .gap(if window_w >= 1024.0 { 40.0 } else { 24.0 })
        .items_end()
        .child(
            el().size(art, art)
                .radius(28.0)
                .clip_rounded(28.0)
                .shadow(30.0, 60.0, t.shadow)
                .child(mosaic(s, tracks, art)),
        )
        .child(about);

    let mut list = col().key("mix-tracks").w_full().mt(40.0);
    for i in 0..tracks.len() {
        list = list.child(track_row(s, "mix", tracks, i, None));
    }
    let mut out = col().key("mix").w_full().child(header).child(list);
    if !has_tracks {
        out = out.child(
            text("Danh sách này chưa có bài nào phát được.")
                .font(TextStyle::new(16.0, 400.0))
                .color(t.text2)
                .mt(40.0),
        );
    }
    out
}
