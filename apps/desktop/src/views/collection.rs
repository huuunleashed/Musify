//! A playlist or an album opened as a page, and a mood or genre's playlists
//! (`features/collection/CollectionPage.tsx`, `tracks/CollectionView.tsx`), with the pieces the
//! search and artist pages share with them: cards (`tracks/CollectionCard.tsx`), shelves
//! (`tracks/Shelf.tsx`) and the play and shuffle buttons.

use rune::{Cursor, El, TextStyle, col, el, row, text};

use super::{PAGE_PAD, glass_panel_with};
use crate::api::{CollectionKind, CollectionPage, Track};
use crate::app::State;
use crate::art::Size;
use crate::catalog::{collection_eyebrow, kind_label, total_length};
use crate::glass::{Optics, Variant, mark};
use crate::library::model::Saved;
use crate::theme::{Theme, font, motion};
use crate::ui::{Icon, collection_card, cover, error_notice, icon, row_skeletons, track_row};

/// `font-display text-2xl sm:text-3xl font-bold`: a shelf's title.
fn shelf_font() -> TextStyle {
    font::display()
}

/// `text-sm font-semibold uppercase tracking-wide`: what kind of page this is.
pub(super) fn eyebrow(label: &str, t: &Theme) -> El {
    text(label.to_uppercase())
        .font(TextStyle::new(14.0, 600.0).tracking(0.35))
        .color(t.text2)
}

/// A shelf card's width: `w-36 sm:w-44 xl:w-52 2xl:w-60`.
pub(super) fn shelf_card_width(window_w: f32) -> f32 {
    if window_w >= 1536.0 {
        240.0
    } else if window_w >= 1280.0 {
        208.0
    } else if window_w >= 640.0 {
        176.0
    } else {
        144.0
    }
}

/// A titled row that scrolls sideways (`Shelf`). It runs to the window's edges, so cards
/// scroll under the page's padding instead of being cut at it, with room for covers to grow.
pub(super) fn shelf(key: &str, title: &str, gap: f32, items: Vec<El>, t: &Theme) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .mt(48.0)
        .child(
            text(title.to_owned())
                .font(shelf_font())
                .color(t.text)
                .role("heading")
                .level(2),
        )
        .child(side_scroller(&format!("{key}-scroll"), gap, items).mt(8.0))
}

/// Cards in a row that scrolls sideways, bleeding to the window's edges (`bleed`).
pub(super) fn side_scroller(key: &str, gap: f32, items: Vec<El>) -> El {
    let mut strip = row().px(PAGE_PAD).py(8.0).gap(gap).items_start();
    for item in items {
        strip = strip.child(item);
    }
    el().key(key.to_owned())
        .ml(-PAGE_PAD)
        .mr(-PAGE_PAD)
        .scroll_x()
        .child(strip)
}

/// "Phát": the page's one primary action, on tinted glass with the page's optics, as the web.
pub(super) fn play_all(
    s: &State,
    key: &str,
    optics: Optics,
    height: f32,
    icon_size: f32,
    enabled: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    let t = &s.theme;
    let r = height / 2.0;
    let mut button = glass_panel_with(mark::PLAY_ALL, r, Variant::Tinted, optics)
        .key(key.to_owned())
        .role("button")
        .label("Phát")
        .disabled(!enabled)
        .focusable(enabled)
        .press_on_return()
        .h(height)
        .child(
            row()
                .h_full()
                .px(24.0)
                .gap(8.0)
                .center_y()
                .radius(r)
                .hover_brightness(1.08)
                .child(icon(Icon::Play, icon_size, t.on_accent))
                .child(
                    text("Phát")
                        .font(TextStyle::new(16.0, 600.0))
                        .color(t.on_accent),
                ),
        );
    if enabled {
        button = button
            .cursor(Cursor::Pointer)
            .press_scale(0.95)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(on_press);
    } else {
        button = button.opacity(0.5);
    }
    button
}

/// "Trộn bài": the quiet button beside "Phát".
pub(super) fn shuffle_all(
    s: &State,
    key: &str,
    height: f32,
    icon_size: f32,
    enabled: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    quiet_action(
        s,
        key,
        (Icon::Shuffle, "Trộn bài"),
        (height, icon_size),
        enabled,
        on_press,
    )
}

/// `rounded-full bg-wash px-5 font-semibold`: a button beside "Phát" (`which` is its icon and
/// label, `size` its height and the icon's).
fn quiet_action(
    s: &State,
    key: &str,
    which: (Icon, &str),
    size: (f32, f32),
    enabled: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    let t = &s.theme;
    let ((glyph, label), (height, icon_size)) = (which, size);
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .disabled(!enabled)
        .focusable(enabled)
        .press_on_return()
        .h(height)
        .px(20.0)
        .gap(8.0)
        .center_y()
        .radius(height / 2.0)
        .fill(t.hover)
        .child(icon(glyph, icon_size, t.text))
        .child(
            text(label.to_owned())
                .font(TextStyle::new(16.0, 600.0))
                .color(t.text),
        );
    if enabled {
        button = button
            .cursor(Cursor::Pointer)
            .hover_fill(t.press)
            .press_scale(0.95)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(on_press);
    } else {
        button = button.opacity(0.5);
    }
    button
}

// ---------------------------------------------------------------- a playlist or an album

/// The cover column: `minmax(0,15rem)`, `lg:minmax(0,19rem)`.
fn art_width(window_w: f32) -> f32 {
    if window_w >= 1024.0 { 304.0 } else { 240.0 }
}

pub fn collection(s: &State, kind: CollectionKind, id: &str, window_w: f32) -> El {
    let t = &s.theme;
    match s.catalog.collections.get(&(kind, id.to_owned())) {
        None => loading(t, window_w),
        Some(Err(message)) => error_notice(
            "collection-error",
            &format!("Không mở được {} này.", kind_label(kind).to_lowercase()),
            message,
            t,
            |s: &mut State| s.retry_page(),
        ),
        Some(Ok(page)) => opened(s, kind, page, window_w),
    }
}

/// Shaped like the page, while it loads.
fn loading(t: &Theme, window_w: f32) -> El {
    let art = art_width(window_w);
    let bar = |w: El, h: f32| w.h(h).radius(h / 2.0).fill(t.hover);
    col()
        .key("collection-loading")
        .w_full()
        .a11y_hidden()
        // The rows pulse on their own (`row_skeletons`); one pulse inside another would dip twice.
        .child(crate::ui::pulse(
            row()
                .w_full()
                .gap(if window_w >= 1024.0 { 40.0 } else { 24.0 })
                .items_end()
                .child(el().size(art, art).radius(28.0).fill(t.hover))
                .child(
                    col()
                        .grow(1.0)
                        .gap(12.0)
                        .child(bar(el().w(96.0), 16.0))
                        .child(bar(el().w_frac(0.75), 48.0))
                        .child(bar(el().w(160.0), 20.0)),
                ),
        ))
        .child(col().w_full().mt(40.0).child(row_skeletons(8, t)))
}

/// Four covers in a square, for a list with no cover of its own (`Mosaic`).
fn mosaic(s: &State, tracks: &[Track], size: f32) -> El {
    let covers: Vec<&str> = tracks
        .iter()
        .filter_map(|t| t.thumbnail.as_deref())
        .take(4)
        .collect();
    if covers.len() < 4 {
        return cover(s, covers.first().copied(), size, 0.0, Size::Cover);
    }
    let half = size / 2.0;
    let mut grid = el().size(size, size).flex_wrap();
    for url in covers {
        grid = grid.child(cover(s, Some(url), half, 0.0, Size::Quarter));
    }
    grid
}

/// "Lưu vào thư viện": the page's tracks as a new playlist under its title.
pub(super) fn save_to_library(s: &State, key: &str, title: &str, tracks: &[Track]) -> El {
    let (title, saved) = (
        title.to_owned(),
        tracks.iter().map(Saved::from_track).collect::<Vec<_>>(),
    );
    quiet_action(
        s,
        key,
        (Icon::ListPlus, "Lưu vào thư viện"),
        (48.0, 20.0),
        !tracks.is_empty(),
        move |s: &mut State| {
            let Some(id) = s.library.create_playlist(&title, None) else {
                return;
            };
            s.library.add_all_to_playlist(&id, &saved);
            s.toast.show(format!("Đã lưu \"{title}\" vào thư viện"));
        },
    )
}

fn opened(s: &State, kind: CollectionKind, page: &CollectionPage, window_w: f32) -> El {
    let t = &s.theme;
    let card = &page.card;
    let art = art_width(window_w);
    let has_tracks = !page.tracks.is_empty();
    let picture = match card.thumbnail.as_deref() {
        Some(url) => cover(s, Some(url), art, 0.0, Size::Cover),
        None => mosaic(s, &page.tracks, art),
    };
    let mut about = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(eyebrow(&collection_eyebrow(kind, card.year), t))
        .child(
            // `font-display text-5xl xl:text-6xl font-bold leading-tight`.
            text(card.name.clone())
                .font({
                    let size = if window_w >= 1280.0 { 60.0 } else { 48.0 };
                    font::display_face(size, 700.0).lh(size * 1.25)
                })
                .color(t.text)
                .wrap()
                .mt(4.0)
                .role("heading")
                .level(1),
        );
    if let Some(byline) = card.subtitle.as_deref().filter(|b| !b.is_empty()) {
        about = about.child(
            text(byline.to_owned())
                .font(TextStyle::new(18.0, 400.0))
                .color(t.text2)
                .mt(8.0),
        );
    }
    about = about.child(
        text(format!(
            "{} bài · {}",
            page.tracks.len(),
            total_length(&page.tracks)
        ))
        .font(font::body())
        .color(t.text3)
        .mt(4.0),
    );
    if let Some(description) = page.description.as_deref().filter(|d| !d.is_empty()) {
        about = about.child(
            text(description.to_owned())
                .font(font::body())
                .color(t.text2)
                .max_lines(3)
                .max_w(768.0)
                .mt(12.0),
        );
    }
    about = about.child(
        row()
            .mt(20.0)
            .gap(8.0)
            .flex_wrap()
            .child(play_all(
                s,
                "collection-play",
                // `CollectionView`: optics={{ bezel: 14, refraction: 20 }}.
                Optics::with(14.0, 20.0),
                48.0,
                20.0,
                has_tracks,
                |s: &mut State| s.play_from("collection", 0),
            ))
            .child(shuffle_all(
                s,
                "collection-shuffle",
                48.0,
                20.0,
                has_tracks,
                |s: &mut State| s.play_from("collection-shuffled", 0),
            ))
            .child(save_to_library(
                s,
                "collection-save",
                &card.name,
                &page.tracks,
            )),
    );
    let header = row()
        .key("collection-header")
        .w_full()
        .gap(if window_w >= 1024.0 { 40.0 } else { 24.0 })
        .items_end()
        .child(
            el().size(art, art)
                .radius(28.0)
                .clip_rounded(28.0)
                .shadow(30.0, 60.0, t.shadow)
                .child(picture),
        )
        .child(about);

    let numbered = kind == CollectionKind::Album;
    let mut list = col().key("collection-tracks").w_full().mt(40.0);
    for i in 0..page.tracks.len() {
        list = list.child(track_row(
            s,
            "collection",
            &page.tracks,
            i,
            numbered.then_some(i + 1),
        ));
    }
    let mut out = col().w_full().child(header).child(list);
    if !has_tracks {
        out = out.child(
            text("Danh sách này chưa có bài nào phát được.")
                .font(TextStyle::new(16.0, 400.0))
                .color(t.text2)
                .mt(40.0),
        );
    }
    if !page.related.is_empty() {
        let size = shelf_card_width(window_w);
        let cards = page
            .related
            .iter()
            .enumerate()
            .map(|(i, c)| collection_card(s, c, size, format!("related-{i}-{}", c.id)))
            .collect();
        out = out.child(shelf(
            "collection-related",
            if kind == CollectionKind::Album {
                "Phiên bản khác"
            } else {
                "Bạn cũng có thể thích"
            },
            if window_w >= 1280.0 { 20.0 } else { 16.0 },
            cards,
            t,
        ));
    }
    out
}

// ---------------------------------------------------------------- a mood or a genre

pub fn genre(s: &State, id: &str, window_w: f32) -> El {
    let t = &s.theme;
    match s.catalog.genre_pages.get(&id.to_owned()) {
        None => row_skeletons(4, t).key("genre-loading"),
        Some(Err(message)) => error_notice(
            "genre-error",
            "Không mở được thể loại này.",
            message,
            t,
            |s: &mut State| s.retry_page(),
        ),
        Some(Ok(page)) => {
            let size = shelf_card_width(window_w);
            let gap = if window_w >= 1280.0 { 20.0 } else { 16.0 };
            let mut out = col()
                .key("genre")
                .w_full()
                .child(eyebrow("Khám phá", t))
                .child(
                    text(page.name.clone())
                        .font(font::display_face(48.0, 700.0))
                        .color(t.text)
                        .wrap()
                        .mt(4.0)
                        .role("heading")
                        .level(1),
                );
            for (n, section) in page.sections.iter().enumerate() {
                let cards = section
                    .items
                    .iter()
                    .enumerate()
                    .map(|(i, c)| collection_card(s, c, size, format!("genre-{n}-{i}-{}", c.id)))
                    .collect();
                out = out.child(shelf(
                    &format!("genre-shelf-{n}"),
                    &section.title,
                    gap,
                    cards,
                    t,
                ));
            }
            out
        }
    }
}
