//! The small pieces the rooms pages share: Lucide's outlines the other pages do not hold, the
//! quiet capsules and round buttons (`QUIET`, `ICON_BUTTON` in `RoomView.tsx`), the field
//! (`FIELD` in `Lobby.tsx`), the switch (`design/Switch.tsx`), a member's picture, and the
//! track rows the room's lists are made of.

use rune::{
    Align, Color, Cursor, El, LineCap, Shape, TextEdit, TextStyle, Tx, canvas, col, el, row, text,
    text_input,
};

use crate::app::State;
use crate::art::Size;
use crate::rooms::protocol::Person;
use crate::rooms::{avatar, protocol::RoomTrack};
use crate::theme::{Theme, font, motion};
use crate::ui::cover;

// ---------------------------------------------------------------- type

pub(super) fn base() -> TextStyle {
    TextStyle::new(16.0, 400.0).lh(24.0)
}
pub(super) fn base_medium() -> TextStyle {
    TextStyle::new(16.0, 500.0).lh(24.0)
}
pub(super) fn base_semibold() -> TextStyle {
    TextStyle::new(16.0, 600.0).lh(24.0)
}
pub(super) fn sm() -> TextStyle {
    TextStyle::new(14.0, 400.0).lh(20.0)
}
pub(super) fn sm_medium() -> TextStyle {
    TextStyle::new(14.0, 500.0).lh(20.0)
}
pub(super) fn sm_semibold() -> TextStyle {
    TextStyle::new(14.0, 600.0).lh(20.0)
}
pub(super) fn xs() -> TextStyle {
    TextStyle::new(12.0, 400.0).lh(16.0)
}
pub(super) fn xs_tabular() -> TextStyle {
    xs().features("'tnum' 1")
}
/// `font-display` at `size`, bold.
pub(super) fn display(size: f32, line: f32) -> TextStyle {
    font::display_face(size, 700.0).lh(line)
}

// ---------------------------------------------------------------- icons

/// Lucide's outlines for what only these pages draw.
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Radio,
    Link,
    LogOut,
    ThumbsUp,
    Check,
    Close,
    Plus,
    Send,
}

fn outline(which: Glyph) -> &'static str {
    match which {
        Glyph::Radio => {
            "M4.9 19.1C1 15.2 1 8.8 4.9 4.9M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5M12 10a2 2 0 1 0 0 4a2 2 0 1 0 0-4M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5M19.1 4.9C23 8.8 23 15.1 19.1 19"
        }
        Glyph::Link => "M9 17H7A5 5 0 0 1 7 7h2M15 7h2a5 5 0 1 1 0 10h-2M8 12h8",
        Glyph::LogOut => "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9",
        Glyph::ThumbsUp => {
            "M7 10v12M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z"
        }
        Glyph::Check => "M20 6L9 17l-5-5",
        Glyph::Close => "M18 6L6 18M6 6l12 12",
        Glyph::Plus => "M5 12h14M12 5v14",
        Glyph::Send => {
            "M3.714 3.048a.498.498 0 0 0-.683.627l2.843 7.627a2 2 0 0 1 0 1.396l-2.842 7.627a.498.498 0 0 0 .682.627l18-8.5a.5.5 0 0 0 0-.904zM6 12h16"
        }
    }
}

/// An icon `size` points square, stroked as `lucide-react` draws it (2 on a 24 grid); `filled`
/// colours the inside too (`fill="currentColor"`).
pub(super) fn glyph(which: Glyph, size: f32, color: Color, filled: bool) -> El {
    let d = outline(which);
    let shape = Shape::new().view_box(24.0, 24.0);
    let shape = if filled {
        shape.fill_svg(d, color)
    } else {
        shape
    };
    canvas(shape.stroke_svg(d, (size / 12.0).max(1.4), LineCap::Round, color))
        .size(size, size)
        .a11y_hidden()
}

// ---------------------------------------------------------------- buttons and fields

/// `QUIET`: `rounded-full bg-wash px-4 py-2.5 text-sm font-semibold`, with an icon.
pub(super) fn quiet(
    t: &Theme,
    key: &str,
    label: &str,
    lead: Option<Glyph>,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(40.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .radius(20.0)
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy());
    if let Some(lead) = lead {
        button = button.child(glyph(lead, 16.0, t.text, false));
    }
    button
        .child(text(label.to_owned()).font(sm_semibold()).color(t.text))
        .on_press(on_press)
}

/// A filled ink capsule (`rounded-full bg-ink px-5 py-3 font-semibold text-on-ink`, 40 % when
/// it cannot be pressed).
pub(super) fn ink_button(
    t: &Theme,
    key: &str,
    label: &str,
    enabled: bool,
    trailing: Option<El>,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .disabled(!enabled)
        .h(48.0)
        .px(20.0)
        .gap(8.0)
        .center_y()
        .radius(24.0)
        .fill(t.text);
    button = button.child(
        text(label.to_owned())
            .font(base_semibold())
            .color(t.on_accent),
    );
    if let Some(trailing) = trailing {
        button = button.child(trailing);
    }
    if enabled {
        button
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_brightness(0.92)
            .press_scale(0.96)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(on_press)
    } else {
        button.opacity(0.4)
    }
}

/// `ICON_BUTTON`: a round 40 pt button with an icon and a name for the screen reader.
pub(super) fn icon_button(
    t: &Theme,
    key: &str,
    label: &str,
    which: Glyph,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    el().key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .hover_fill(t.press)
        .press_scale(0.92)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(on_press)
        .child(glyph(which, 16.0, t.text2, false))
}

/// `FIELD`: `rounded-full bg-wash px-5 py-3`, a pill 48 pt high that fills while it has focus.
pub(super) fn field(t: &Theme, edit: &TextEdit, key: &str, label: &str, placeholder: &str) -> El {
    text_input(edit, base())
        .single_line()
        .align_y(Align::Center)
        .key(key.to_owned())
        .label(label.to_owned())
        .placeholder(placeholder.to_owned(), t.text3)
        .color(t.text)
        .h(48.0)
        .px(20.0)
        .radius(24.0)
        .fill(t.hover)
        .focus_fill(t.press)
}

/// `Switch`: an on/off setting. The whole row is the control.
pub(super) fn switch(
    t: &Theme,
    key: &str,
    label: &str,
    hint: &str,
    on: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    row()
        .key(key.to_owned())
        .role("switch")
        .label(label.to_owned())
        .checked(on)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_h(44.0)
        .radius(16.0)
        .center_y()
        .justify_between()
        .gap(16.0)
        .on_press(on_press)
        .child(
            col()
                .shrink()
                .min_w(0.0)
                .child(text(label.to_owned()).font(base_medium()).color(t.text))
                .child(text(hint.to_owned()).font(sm()).color(t.text2).wrap()),
        )
        .child(
            el().size(48.0, 28.0)
                .radius(14.0)
                .fill(if on { t.accent } else { t.press })
                .a11y_hidden()
                .child(
                    el().pin(Some(if on { 24.0 } else { 4.0 }), Some(4.0), None, None)
                        .size(20.0, 20.0)
                        .radius(10.0)
                        .fill(if on { t.on_accent } else { t.text2 }),
                ),
        )
}

// ---------------------------------------------------------------- people and tracks

/// A member's picture, or their initials (`Avatar`). Decorative: the name is always beside it.
pub(super) fn avatar_of(s: &State, person: &Person, size: f32, initials_font: TextStyle) -> El {
    let url = avatar::picture(s.api.origin(), person.avatar_url.as_deref());
    super::super::account::avatar_of(
        s,
        url.as_deref(),
        Size::Thumb,
        &person.name,
        size,
        initials_font,
    )
}

/// The cover, title and artist every room list row leads with: `grid-cols-[2.75rem_minmax(0,1fr)]`.
pub(super) fn track_cell(
    s: &State,
    track: &RoomTrack,
    second_line: String,
    note: Option<&str>,
) -> El {
    let t = &s.theme;
    let thumb = (!track.thumbnail.is_empty()).then_some(track.thumbnail.as_str());
    let mut text_col = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(
            text(track.title.clone())
                .font(sm_medium())
                .color(t.text)
                .truncate(),
        )
        .child(text(second_line).font(xs()).color(t.text2).truncate());
    if let Some(note) = note.filter(|n| !n.is_empty()) {
        text_col = text_col.child(
            text(format!("“{note}”"))
                .font(xs())
                .color(t.text3)
                .truncate(),
        );
    }
    row()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(12.0)
        .center_y()
        .child(cover(s, thumb, 44.0, 10.0, Size::Thumb))
        .child(text_col)
}
