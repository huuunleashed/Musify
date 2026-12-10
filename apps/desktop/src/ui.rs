//! Shared pieces: vector icons, buttons, artwork, track rows.

use rune::{Color, Cursor, El, LineCap, Shape, SurfaceFit, canvas, col, el, row, text};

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
