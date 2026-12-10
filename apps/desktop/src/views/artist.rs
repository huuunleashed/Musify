//! An artist's page (`features/artist/ArtistPage.tsx`): who they are, their best-known songs,
//! and artists like them. On wide windows who the artist is stays on the left while the music
//! fills the rest. Also the round artist portrait other pages list (`tracks/ArtistChip.tsx`).

use rune::{Cursor, El, TextStyle, col, el, row, text};

use super::collection::{play_all, shuffle_all, side_scroller};
use crate::api::{ArtistCard, ArtistProfile};
use crate::app::State;
use crate::art::Size;
use crate::catalog::{INITIAL_SONGS, artist_eyebrow};
use crate::glass::Optics;
use crate::theme::{font, motion};
use crate::ui::{
    cover, empty_state, error_notice, row_skeletons, section_title, track_row, wash_button,
};

/// A portrait's width in a row of artists: `w-28 sm:w-32 xl:w-40`.
pub(super) fn chip_width(window_w: f32) -> f32 {
    if window_w >= 1280.0 {
        160.0
    } else if window_w >= 640.0 {
        128.0
    } else {
        112.0
    }
}

/// An artist as a round portrait with the name under it (`ArtistChip`). Opens their page.
pub(super) fn artist_chip(s: &State, a: &ArtistCard, size: f32, key: String) -> El {
    let t = &s.theme;
    let id = a.id.clone();
    col()
        .key(key)
        .role("link")
        .label(a.name.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w(size)
        .items_center()
        .hover_group()
        .press_scale(0.98)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| s.open_artist(id.clone()))
        .child(cover(s, a.thumbnail.as_deref(), size, size / 2.0, Size::Tile).group_scale(1.04))
        .child(
            text(a.name.clone())
                .font(font::medium())
                .color(t.text)
                .truncate()
                .mt(8.0),
        )
}

pub fn artist(s: &State, id: &str, window_w: f32) -> El {
    let t = &s.theme;
    match s.catalog.artists.get(&id.to_owned()) {
        None => row_skeletons(8, t).key("artist-loading"),
        Some(Err(message)) => error_notice(
            "artist-error",
            "Không tải được trang nghệ sĩ.",
            message,
            t,
            |s: &mut State| s.retry_page(),
        ),
        Some(Ok(profile)) => page(s, profile, window_w),
    }
}

/// `/artist/name/:name`: tracks only carry a name, so the id is looked up first.
pub fn artist_named(s: &State, name: &str) -> El {
    let t = &s.theme;
    match s.catalog.named.get(&name.to_owned()) {
        Some(Err(message)) => error_notice(
            "artist-named-error",
            "Không tìm được nghệ sĩ.",
            message,
            t,
            |s: &mut State| s.retry_page(),
        ),
        Some(Ok(None)) => empty_state(
            "artist-named-empty",
            &format!("Chưa có trang cho “{name}”"),
            "Thử tìm tên nghệ sĩ trong mục Tìm kiếm.",
            t,
        ),
        _ => row_skeletons(8, t).key("artist-named-loading"),
    }
}

fn page(s: &State, a: &ArtistProfile, window_w: f32) -> El {
    let xl = window_w >= 1280.0;
    let mut who = col().w_full().child(header(s, a, window_w));
    if !a.description.trim().is_empty() {
        who = who.child(about(s, a));
    }
    let mut music = col().w_full().min_w(0.0).child(songs(s, a, xl));
    if !a.related_artists.is_empty() {
        music = music.child(related(s, a, window_w));
    }
    if xl {
        // `xl:grid-cols-[minmax(0,22rem)_minmax(0,1fr)] 2xl:…26rem`, the left column held in
        // view (`xl:sticky xl:top-24`) while the songs scroll.
        let side = if window_w >= 1536.0 { 416.0 } else { 352.0 };
        row()
            .key("artist")
            .w_full()
            .gap(56.0)
            .items_start()
            .child(col().w(side).sticky_top(96.0).child(who))
            .child(col().grow(1.0).shrink().min_w(0.0).child(music))
    } else {
        col().key("artist").w_full().child(who).child(music)
    }
}

/// The portrait, "Nghệ sĩ · …", the name and the two buttons. Stacked on wide windows,
/// side by side (`sm:grid-cols-[minmax(0,13rem)_1fr]`) on narrower ones.
fn header(s: &State, a: &ArtistProfile, window_w: f32) -> El {
    let t = &s.theme;
    let xl = window_w >= 1280.0;
    // `clamp(2.5rem, 3.6vw, 4.5rem)` beside the songs, `clamp(2.5rem, 7vw, 5rem)` above them.
    let name_size = if xl {
        (window_w * 0.036).clamp(40.0, 72.0)
    } else {
        (window_w * 0.07).clamp(40.0, 80.0)
    };
    let mut text_col = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(
            text(artist_eyebrow(&a.subscribers))
                .font(font::medium())
                .color(t.text2),
        )
        .child(
            text(a.name.clone())
                .font(
                    TextStyle::new(name_size, 800.0)
                        .lh(name_size * 0.95)
                        .tracking(name_size * -0.02),
                )
                .color(t.text)
                .wrap()
                .mt(4.0)
                .role("heading")
                .level(1),
        );
    if !a.songs.is_empty() {
        text_col = text_col.child(
            row()
                .mt(24.0)
                .gap(12.0)
                .flex_wrap()
                .child(play_all(
                    s,
                    "artist-play",
                    // `ArtistPage`: optics={{ bezel: 12, refraction: 16 }}.
                    Optics::with(12.0, 16.0),
                    48.0,
                    16.0,
                    true,
                    |s: &mut State| s.play_from("artist", 0),
                ))
                .child(shuffle_all(
                    s,
                    "artist-shuffle",
                    48.0,
                    16.0,
                    true,
                    |s: &mut State| s.play_from("artist-shuffled", 0),
                )),
        );
    }
    let size = if xl { 224.0 } else { 208.0 };
    let portrait = el()
        .size(size, size)
        .radius(size / 2.0)
        .shadow(30.0, 60.0, t.shadow)
        .child(cover(
            s,
            a.thumbnail.as_deref(),
            size,
            size / 2.0,
            Size::Cover,
        ));
    if xl {
        col()
            .key("artist-header")
            .w_full()
            .gap(24.0)
            .child(portrait)
            .child(text_col)
    } else {
        row()
            .key("artist-header")
            .w_full()
            .gap(40.0)
            .items_end()
            .child(portrait)
            .child(text_col)
    }
}

/// "Giới thiệu": four lines until it is opened.
fn about(s: &State, a: &ArtistProfile) -> El {
    let t = &s.theme;
    let open = s.catalog.about_open;
    let body = text(a.description.trim().to_owned())
        .font(TextStyle::new(16.0, 400.0).lh(24.0))
        .color(t.text2)
        .mt(12.0);
    col()
        .key("artist-about")
        .w_full()
        .mt(40.0)
        .child(section_title("Giới thiệu", t))
        .child(if open { body.wrap() } else { body.max_lines(4) })
        .child(
            el().key("artist-about-toggle")
                .role("button")
                .label(if open { "Thu gọn" } else { "Đọc thêm" })
                .expanded(open)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .mt(8.0)
                .on_press(|s: &mut State| s.catalog.about_open = !s.catalog.about_open)
                .child(
                    text(if open { "Thu gọn" } else { "Đọc thêm" })
                        .font(font::strong())
                        .color(t.text),
                ),
        )
}

/// "Bài hát nổi bật": ten, then all of them on request.
fn songs(s: &State, a: &ArtistProfile, xl: bool) -> El {
    let t = &s.theme;
    if a.songs.is_empty() {
        return empty_state(
            "artist-no-songs",
            "Chưa có bài hát",
            "Nghệ sĩ này chưa có bài nào trong danh mục.",
            t,
        );
    }
    let all = s.catalog.all_songs;
    let shown = if all {
        a.songs.len()
    } else {
        a.songs.len().min(INITIAL_SONGS)
    };
    let mut grid = el()
        .key("artist-songs")
        .w_full()
        .mt(12.0)
        .auto_fill_columns(400.0)
        .gaps(0.0, 32.0);
    for i in 0..shown {
        grid = grid.child(track_row(s, "artist", &a.songs, i, Some(i + 1)));
    }
    let mut section = col()
        .w_full()
        .mt(if xl { 0.0 } else { 48.0 })
        .child(section_title("Bài hát nổi bật", t))
        .child(grid);
    if a.songs.len() > INITIAL_SONGS {
        let label = if all {
            "Thu gọn".to_owned()
        } else {
            format!("Xem tất cả {} bài", a.songs.len())
        };
        section = section.child(
            row().mt(16.0).child(
                wash_button("artist-all-songs", label, t)
                    .expanded(all)
                    .on_press(|s: &mut State| s.toggle_all_songs()),
            ),
        );
    }
    section
}

/// "Nghệ sĩ liên quan": wrapped beside the songs on wide windows, a sideways row otherwise.
fn related(s: &State, a: &ArtistProfile, window_w: f32) -> El {
    let t = &s.theme;
    let size = chip_width(window_w);
    let chips: Vec<El> = a
        .related_artists
        .iter()
        .enumerate()
        .map(|(i, r)| artist_chip(s, r, size, format!("related-artist-{i}-{}", r.id)))
        .collect();
    let list = if window_w >= 1280.0 {
        let mut wrap = el().w_full().flex_wrap().gap(16.0).py(8.0);
        for chip in chips {
            wrap = wrap.child(chip);
        }
        wrap.mt(8.0)
    } else {
        side_scroller("artist-related-scroll", 16.0, chips).mt(8.0)
    };
    col()
        .key("artist-related")
        .w_full()
        .mt(48.0)
        .child(section_title("Nghệ sĩ liên quan", t))
        .child(list)
}
