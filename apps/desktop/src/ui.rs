//! Shared pieces: vector icons, buttons, artwork, track rows.

use rune::{Color, Cursor, El, LineCap, Shape, SurfaceFit, TextStyle, canvas, col, el, row, text};

use crate::api::{Track, format_time};
use crate::app::State;
use crate::art::Size;
use crate::theme::{Theme, font, motion};

// ---------------------------------------------------------------- icons (24 × 24)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Home,
    Play,
    Pause,
    Next,
    Previous,
    Search,
    Volume,
    User,
    Note,
    Close,
    Spinner,
    Retry,
    /// lucide `arrow-left`.
    Back,
    /// lucide `shuffle`.
    Shuffle,
    /// lucide `list-music`.
    ListMusic,
    /// lucide `arrow-up-right`.
    ArrowUpRight,
}

pub fn icon(which: Icon, size: f32, color: Color) -> El {
    let s = Shape::new().view_box(24.0, 24.0);
    let shape = match which {
        Icon::Home => s.stroke_svg("M4 10.5L12 4l8 6.5V19a1 1 0 0 1-1 1h-4.5v-6h-5v6H5a1 1 0 0 1-1-1Z", 1.9, LineCap::Round, color),
        Icon::Play => s.fill_svg("M8 5.6v12.8c0 .8.9 1.3 1.6.9l10.3-6.4c.6-.4.6-1.3 0-1.7L9.6 4.8C8.9 4.3 8 4.8 8 5.6Z", color),
        Icon::Pause => s.fill_svg("M7.5 5h2.6c.5 0 .9.4.9.9v12.2c0 .5-.4.9-.9.9H7.5c-.5 0-.9-.4-.9-.9V5.9c0-.5.4-.9.9-.9Zm6.4 0h2.6c.5 0 .9.4.9.9v12.2c0 .5-.4.9-.9.9h-2.6c-.5 0-.9-.4-.9-.9V5.9c0-.5.4-.9.9-.9Z", color),
        Icon::Next => s.fill_svg("M4.5 6.3v11.4c0 .7.8 1.1 1.4.7l8.2-5.7c.5-.4.5-1.1 0-1.5L5.9 5.6c-.6-.4-1.4 0-1.4.7ZM17 5.5h1.6c.5 0 .9.4.9.9v11.2c0 .5-.4.9-.9.9H17c-.5 0-.9-.4-.9-.9V6.4c0-.5.4-.9.9-.9Z", color),
        Icon::Previous => s.fill_svg("M19.5 6.3v11.4c0 .7-.8 1.1-1.4.7l-8.2-5.7c-.5-.4-.5-1.1 0-1.5l8.2-5.6c.6-.4 1.4 0 1.4.7ZM7 5.5H5.4c-.5 0-.9.4-.9.9v11.2c0 .5.4.9.9.9H7c.5 0 .9-.4.9-.9V6.4c0-.5-.4-.9-.9-.9Z", color),
        Icon::Search => s.stroke_svg("M10.8 4a6.8 6.8 0 1 0 0 13.6a6.8 6.8 0 1 0 0-13.6M20 20l-4.4-4.4", 2.0, LineCap::Round, color),
        Icon::Volume => s
            .fill_svg("M4 9.4c0-.5.4-.9.9-.9h2.6l4-3.4c.6-.5 1.5-.1 1.5.7v12.4c0 .8-.9 1.2-1.5.7l-4-3.4H4.9c-.5 0-.9-.4-.9-.9Z", color)
            .stroke_svg("M15.8 9.2a4 4 0 0 1 0 5.6M18.3 6.6a7.6 7.6 0 0 1 0 10.8", 1.8, LineCap::Round, color),
        Icon::User => s.stroke_svg("M12 12.2a4 4 0 1 0 0-8a4 4 0 0 0 0 8M4.6 20a7.4 7.4 0 0 1 14.8 0", 1.8, LineCap::Round, color),
        Icon::Note => s.stroke_svg("M9.5 17.5V6.2l9-1.7v11.3M9.5 17.5a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0M18.5 15.8a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0", 1.6, LineCap::Round, color),
        Icon::Close => s.stroke_svg("M6.5 6.5l11 11M17.5 6.5l-11 11", 2.0, LineCap::Round, color),
        Icon::Retry => s.stroke_svg("M20 11.5A8 8 0 1 1 17.7 6M20 4v5h-5", 2.0, LineCap::Round, color),
        Icon::Spinner => s.stroke_svg("M12 3.5a8.5 8.5 0 1 0 8.5 8.5", 2.2, LineCap::Round, color),
        Icon::Back => s.stroke_svg("M12 19l-7-7l7-7M19 12H5", 2.0, LineCap::Round, color),
        Icon::Shuffle => s.stroke_svg("M18 14l4 4l-4 4M18 2l4 4l-4 4M2 18h1.97a4 4 0 0 0 3.3-1.7l5.45-7.6a4 4 0 0 1 3.3-1.7H22M2 6h1.97a4 4 0 0 1 3.45 1.97M22 18h-6.04a4 4 0 0 1-3.3-1.8l-.36-.45", 2.0, LineCap::Round, color),
        Icon::ListMusic => s.stroke_svg("M21 15V6M18.5 18a2.5 2.5 0 1 0 0-5a2.5 2.5 0 0 0 0 5M12 12H3M16 6H3M12 18H3", 2.0, LineCap::Round, color),
        Icon::ArrowUpRight => s.stroke_svg("M7 7h10v10M7 17L17 7", 2.0, LineCap::Round, color),
    };
    canvas(shape).size(size, size).a11y_hidden()
}

// ---------------------------------------------------------------- buttons

/// A round icon button. `label` is what a screen reader says and the tooltip.
pub fn icon_button(key: &str, label: &str, which: Icon, size: f32, t: &Theme) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(size, size)
        .radius(size / 2.0)
        .center()
        .hover_fill(t.hover)
        .press_fill(t.press)
        .press_scale(0.92)
        .press_motion(motion::snappy(), motion::snappy())
        .child(icon(which, size * 0.5, t.text))
}

pub fn text_button(key: &str, label: &str, primary: bool, t: &Theme) -> El {
    let (fill, ink) = if primary {
        (t.text, t.on_accent)
    } else {
        (t.field, t.text)
    };
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(38.0)
        .px(18.0)
        .radius(19.0)
        .center()
        .fill(fill)
        .hover_brightness(if primary { 0.92 } else { 1.25 })
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .child(text(label).font(font::strong()).color(ink))
}

// ---------------------------------------------------------------- artwork

/// A square cover, or a quiet placeholder until it arrives.
pub fn cover(s: &State, url: Option<&str>, size_pt: f32, radius: f32, which: Size) -> El {
    let t = &s.theme;
    let frame = el()
        .size(size_pt, size_pt)
        .radius(radius)
        .clip_rounded(radius)
        .fill(t.field);
    match s.art.get(url, which) {
        Some(img) => frame.child(
            el().w_full()
                .h_full()
                .pixels_fit(img.pixels(), SurfaceFit::Fill),
        ),
        None => frame
            .center()
            .child(icon(Icon::Note, size_pt * 0.42, t.text3)),
    }
}

// ---------------------------------------------------------------- track rows

/// One row of a track list. Pressing it plays `list` from `index`.
pub fn track_row(s: &State, list_key: &str, list: &[Track], index: usize) -> El {
    let t = &s.theme;
    let track = &list[index];
    let current = s.playback.current().is_some_and(|c| c.id == track.id);
    let id = track.id.clone();
    let list_key_owned = list_key.to_owned();
    let number = if current {
        el().size(28.0, 20.0).center().child(icon(
            if s.playback.is_playing() {
                Icon::Volume
            } else {
                Icon::Pause
            },
            16.0,
            t.accent,
        ))
    } else {
        el().size(28.0, 20.0).center().child(
            text(format!("{}", index + 1))
                .font(font::small())
                .color(t.text3),
        )
    };
    row()
        .key(format!("{list_key}-{index}-{id}"))
        .role("button")
        .label(format!("{} – {}", track.title, track.artist))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(60.0)
        .px(10.0)
        .gap(12.0)
        .center_y()
        .radius(12.0)
        .fill(if current { t.hover } else { Color::TRANSPARENT })
        .hover_fill(t.hover)
        .press_fill(t.press)
        .on_press(move |s: &mut State| s.play_from(&list_key_owned, index))
        .child(number)
        .child(cover(s, track.thumbnail.as_deref(), 44.0, 8.0, Size::Thumb))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(3.0)
                .child(
                    text(track.title.clone())
                        .font(font::strong())
                        .color(if current { t.accent } else { t.text })
                        .truncate(),
                )
                .child(
                    text(track.artist.clone())
                        .font(font::small())
                        .color(t.text2)
                        .truncate(),
                ),
        )
        .child(
            text(if track.duration > 0.0 {
                format_time(track.duration)
            } else {
                String::new()
            })
            .font(font::small())
            .color(t.text3),
        )
}

// ---------------------------------------------------------------- the web's list and page pieces
// (`tracks/TrackRow.tsx`, `design/Page.tsx`)

/// `font-display text-2xl font-bold`: a section's title. Inter stands in for Bricolage.
pub fn section_font() -> TextStyle {
    TextStyle::new(24.0, 700.0).tracking(-0.48)
}

/// A section's title, as a level-2 heading.
pub fn section_title(label: impl Into<String>, t: &Theme) -> El {
    text(label.into())
        .font(section_font())
        .color(t.text)
        .role("heading")
        .level(2)
}

/// The quiet capsule the web uses for "more" and "fewer" (`rounded-full bg-wash px-5 py-2.5
/// text-sm font-semibold`).
pub fn wash_button(key: impl Into<String>, label: impl Into<String>, t: &Theme) -> El {
    let label = label.into();
    el().key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(40.0)
        .px(20.0)
        .radius(20.0)
        .center()
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .child(text(label).font(font::strong()).color(t.text))
}

/// The three bars a playing row shows in place of its number.
fn playing_bars(t: &Theme) -> El {
    let bar = |h: f32| el().w(3.0).h(h).radius(1.5).fill(t.accent);
    row()
        .h(16.0)
        .gap(2.0)
        .items_end()
        .a11y_hidden()
        .child(bar(9.0))
        .child(bar(15.0))
        .child(bar(11.0))
}

/// One track in a list, as the web's `TrackRow`: an optional lead (a rank or a track number),
/// the cover, the title and artist, the length. Pressing it plays `list` from `index`. The web's
/// favourite button and track menu are not built here yet, so the row ends at the length.
pub fn track_row_lead(
    s: &State,
    list_key: &str,
    list: &[Track],
    index: usize,
    lead: Option<usize>,
) -> El {
    let t = &s.theme;
    let track = &list[index];
    let current = s.playback.current().is_some_and(|c| c.id == track.id);
    let list_key_owned = list_key.to_owned();
    let mut button = row()
        .key(format!("{list_key}-{index}-{}", track.id))
        .role("button")
        .label(format!("{} – {}", track.title, track.artist))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_w(0.0)
        .py(8.0)
        .pl(12.0)
        .pr(12.0)
        .gap(16.0)
        .center_y()
        .radius(16.0)
        .hover_group()
        .hover_fill(t.hover)
        .press_fill(t.press)
        .on_press(move |s: &mut State| s.play_from(&list_key_owned, index));
    if current {
        button = button.fill(t.hover);
    }
    if let Some(n) = lead {
        let mark = if current {
            playing_bars(t)
        } else {
            text(n.to_string())
                .font(TextStyle::new(18.0, 600.0).features("'tnum' 1"))
                .color(t.text3)
                .group_color(t.text)
        };
        button = button.child(el().w(36.0).center().child(mark));
    }
    button
        .child(cover(
            s,
            track.thumbnail.as_deref(),
            48.0,
            10.0,
            Size::Thumb,
        ))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    text(track.title.clone())
                        .font(TextStyle::new(16.0, 500.0))
                        .color(if current { t.accent } else { t.text })
                        .truncate(),
                )
                .child(
                    text(track.artist.clone())
                        .font(font::body())
                        .color(t.text2)
                        .truncate(),
                ),
        )
        .child(
            text(if track.duration > 0.0 {
                format_time(track.duration)
            } else {
                String::new()
            })
            .font(font::body().features("'tnum' 1"))
            .color(t.text3),
        )
}

/// `ErrorNotice`: what failed, the server's reason, and a way to try again.
pub fn error_notice(
    key: &str,
    title: &str,
    message: &str,
    t: &Theme,
    retry: impl Fn(&mut State) + 'static,
) -> El {
    col()
        .key(key.to_owned())
        .role("alert")
        .w_full()
        .mt(40.0)
        .padding(24.0)
        .radius(24.0)
        .fill(t.hover)
        .child(
            text(title.to_owned())
                .font(TextStyle::new(16.0, 600.0))
                .color(t.text)
                .wrap(),
        )
        .child(
            text(message.to_owned())
                .font(font::body())
                .color(t.text2)
                .wrap()
                .mt(4.0),
        )
        .child(
            row()
                .key(format!("{key}-retry"))
                .role("button")
                .label("Thử lại")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .self_start()
                .mt(16.0)
                .h(36.0)
                .px(16.0)
                .gap(8.0)
                .center_y()
                .radius(18.0)
                .fill(t.text)
                .hover_brightness(0.92)
                .press_scale(0.96)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(retry)
                .child(icon(Icon::Retry, 16.0, t.on_accent))
                .child(text("Thử lại").font(font::strong()).color(t.on_accent)),
        )
}

/// `EmptyState`: one line on what goes here, and how to fill it.
pub fn empty_state(key: &str, title: &str, hint: &str, t: &Theme) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .mt(40.0)
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(section_font())
                .color(t.text)
                .wrap(),
        )
        .child(
            text(hint.to_owned())
                .font(TextStyle::new(16.0, 400.0))
                .color(t.text2)
                .wrap(),
        )
}

/// `RowSkeletons`: placeholder rows shaped like a track list.
pub fn row_skeletons(count: usize, t: &Theme) -> El {
    let mut rows = col().w_full().mt(32.0).gap(8.0).a11y_hidden();
    for _ in 0..count {
        rows = rows.child(el().w_full().h(64.0).radius(16.0).fill(t.hover));
    }
    rows
}
