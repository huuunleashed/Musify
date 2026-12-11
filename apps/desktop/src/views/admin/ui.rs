//! The small pieces every admin tab uses (`apps/web/src/features/admin/ui.tsx`): its buttons
//! and fields, badges, a person's line, a figure with its label, a meter, a titled section, and
//! the icons the page draws.

use rune::{
    Align, Beat, Color, Cursor, El, LineCap, Sequence, Shape, TextEdit, TextStyle, Tx, canvas, col,
    el, row, text, text_input,
};

use crate::admin::model::{self, Level, ManagedUser, Role, Status};
use crate::app::State;
use crate::art::Size;
use crate::theme::{Theme, font, motion};

// ---------------------------------------------------------------- type

pub fn base() -> TextStyle {
    TextStyle::new(16.0, 400.0).lh(24.0)
}
pub fn base_medium() -> TextStyle {
    TextStyle::new(16.0, 500.0).lh(24.0)
}
pub fn base_semibold() -> TextStyle {
    TextStyle::new(16.0, 600.0).lh(24.0)
}
pub fn sm() -> TextStyle {
    TextStyle::new(14.0, 400.0).lh(20.0)
}
pub fn sm_medium() -> TextStyle {
    TextStyle::new(14.0, 500.0).lh(20.0)
}
pub fn sm_semibold() -> TextStyle {
    TextStyle::new(14.0, 600.0).lh(20.0)
}
pub fn xs() -> TextStyle {
    TextStyle::new(12.0, 400.0).lh(16.0)
}
pub fn xs_semibold() -> TextStyle {
    TextStyle::new(12.0, 600.0).lh(16.0)
}
/// `font-display text-2xl font-bold` (24 on 32).
pub fn title() -> TextStyle {
    font::display_face(24.0, 700.0).lh(32.0)
}
/// A figure (`font-display tabular font-bold leading-none`).
pub fn figures(size: f32) -> TextStyle {
    font::display_face(size, 700.0)
        .lh(size)
        .features("'tnum' 1")
}
/// Numbers that change or align (`tabular`).
pub fn tabular(style: TextStyle) -> TextStyle {
    style.features("'tnum' 1")
}

// ---------------------------------------------------------------- icons

/// Lucide's outlines for what this page draws.
#[derive(Clone, Copy)]
pub enum Glyph {
    Eye,
    Chart,
    UserCheck,
    Users,
    Megaphone,
    Gift,
    Server,
    ShieldCheck,
    Search,
    UserPlus,
    Pencil,
    Key,
    Trash,
    Send,
    Wrench,
    Refresh,
    Check,
    Close,
    CircleCheck,
    TriangleAlert,
    OctagonAlert,
    ChevronDown,
    ChevronRight,
}

pub fn glyph(which: Glyph, size: f32, color: Color) -> El {
    let d = match which {
        Glyph::Eye => {
            "M2.062 12.348a1 1 0 0 1 0-.696a10.75 10.75 0 0 1 19.876 0a1 1 0 0 1 0 .696a10.75 10.75 0 0 1-19.876 0M15 12a3 3 0 1 1-6 0a3 3 0 0 1 6 0z"
        }
        Glyph::Chart => "M3 3v16a2 2 0 0 0 2 2h16M18 17V9M13 17V5M8 17v-3",
        Glyph::UserCheck => {
            "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 3a4 4 0 1 0 0 8a4 4 0 1 0 0-8M16 11l2 2l4-4"
        }
        Glyph::Users => {
            "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M16 3.128a4 4 0 0 1 0 7.744M22 21v-2a4 4 0 0 0-3-3.87M9 3a4 4 0 1 0 0 8a4 4 0 1 0 0-8"
        }
        Glyph::Megaphone => {
            "M11 6a13 13 0 0 0 8.4-2.8A1 1 0 0 1 21 4v12a1 1 0 0 1-1.6.8A13 13 0 0 0 11 14H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2zM6 14a12 12 0 0 0 2.4 7.2a2 2 0 0 0 3.2-2.4A8 8 0 0 1 10 14M8 6v8"
        }
        Glyph::Gift => {
            "M4 8h16a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1zM12 8v13M19 12v7a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-7M7.5 8a2.5 2.5 0 0 1 0-5A4.8 8 0 0 1 12 8a4.8 8 0 0 1 4.5-5a2.5 2.5 0 0 1 0 5"
        }
        Glyph::Server => {
            "M4 2h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM4 14h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2zM6 6h.01M6 18h.01"
        }
        Glyph::ShieldCheck => {
            "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1zM9 12l2 2l4-4"
        }
        Glyph::Search => "M11 3a8 8 0 1 0 0 16a8 8 0 1 0 0-16M21 21l-4.34-4.34",
        Glyph::UserPlus => {
            "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 3a4 4 0 1 0 0 8a4 4 0 1 0 0-8M19 8v6M22 11h-6"
        }
        Glyph::Pencil => {
            "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497zM15 5l4 4"
        }
        Glyph::Key => {
            "M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4zM16.5 7a.5.5 0 1 0 0 1a.5.5 0 1 0 0-1"
        }
        Glyph::Trash => {
            "M3 6h18M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2M10 11v6M14 11v6"
        }
        Glyph::Send => {
            "M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2 0 0 1 1.112 1.11zM21.854 2.147l-10.94 10.939"
        }
        Glyph::Wrench => {
            "M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"
        }
        Glyph::Refresh => {
            "M3 12a9 9 0 0 1 9-9a9.75 9.75 0 0 1 6.74 2.74L21 8M21 3v5h-5M21 12a9 9 0 0 1-9 9a9.75 9.75 0 0 1-6.74-2.74L3 16M8 16H3v5"
        }
        Glyph::Check => "M20 6L9 17l-5-5",
        Glyph::Close => "M18 6L6 18M6 6l12 12",
        Glyph::CircleCheck => "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20M9 12l2 2l4-4",
        Glyph::TriangleAlert => {
            "M21.73 18l-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3M12 9v4M12 17h.01"
        }
        Glyph::OctagonAlert => {
            "M12 16h.01M12 8v4M15.312 2a2 2 0 0 1 1.414.586l4.688 4.688A2 2 0 0 1 22 8.688v6.624a2 2 0 0 1-.586 1.414l-4.688 4.688a2 2 0 0 1-1.414.586H8.688a2 2 0 0 1-1.414-.586l-4.688-4.688A2 2 0 0 1 2 15.312V8.688a2 2 0 0 1 .586-1.414l4.688-4.688A2 2 0 0 1 8.688 2z"
        }
        Glyph::ChevronDown => "M6 9l6 6l6-6",
        Glyph::ChevronRight => "M9 18l6-6-6-6",
    };
    let width = (size / 12.0).max(1.4);
    canvas(
        Shape::new()
            .view_box(24.0, 24.0)
            .stroke_svg(d, width, LineCap::Round, color),
    )
    .size(size, size)
    .a11y_hidden()
}

/// A glyph that turns, as `animate-spin` does.
pub fn spinning(which: Glyph, size: f32, color: Color) -> El {
    const TURN: &[Beat] = &[
        Beat::new(0.0).rotate(0.0),
        Beat::new(1.0)
            .rotate(std::f32::consts::TAU)
            .easing(rune::Easing::LINEAR),
    ];
    el().size(size, size)
        .sequence(Sequence::new(TURN).repeating())
        .child(glyph(which, size, color))
}

fn alpha(color: Color, a: f32) -> Color {
    Color { a, ..color }
}

// ---------------------------------------------------------------- buttons

#[derive(Clone, Copy)]
enum Look {
    /// `BUTTON`: the quiet capsule.
    Quiet,
    /// `PRIMARY`: ink on the page.
    Primary,
    /// `DANGER`: the danger colour.
    Danger,
}

/// The icon before a capsule's words: still, or turning while the work it asks for is done.
#[derive(Clone, Copy)]
pub enum Lead {
    Still(Glyph),
    Turning(Glyph),
}

/// One of the web's three capsules (`min-h-10 rounded-full px-4/5 py-2 text-sm font-semibold`),
/// dimmed and inert while disabled.
fn capsule(
    t: &Theme,
    look: Look,
    key: &str,
    label: &str,
    icon: Option<Lead>,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let (fill, ink, px) = match look {
        Look::Quiet => (t.hover, t.text, 16.0),
        Look::Primary => (t.text, t.on_accent, 20.0),
        Look::Danger => (t.danger, t.bg, 20.0),
    };
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return()
        .self_start()
        .h(40.0)
        .px(px)
        .gap(8.0)
        .center_y()
        .justify_center()
        .radius(20.0)
        .fill(fill);
    button = match icon {
        Some(Lead::Still(icon)) => button.child(glyph(icon, 16.0, ink)),
        Some(Lead::Turning(icon)) => button.child(spinning(icon, 16.0, ink)),
        None => button,
    };
    button = button.child(text(label.to_owned()).font(sm_semibold()).color(ink));
    if !enabled {
        return button.opacity(0.5);
    }
    button = button
        .cursor(Cursor::Pointer)
        .press_scale(if matches!(look, Look::Quiet) {
            0.96
        } else {
            0.95
        })
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(on_press);
    match look {
        Look::Quiet => button.hover_fill(t.press),
        _ => button.hover_brightness(0.94),
    }
}

pub fn button(
    t: &Theme,
    key: &str,
    label: &str,
    icon: Option<Glyph>,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let lead = icon.map(Lead::Still);
    capsule(t, Look::Quiet, key, label, lead, enabled, on_press)
}

/// [`button`] with an icon that may turn.
pub fn button_with(
    t: &Theme,
    key: &str,
    label: &str,
    lead: Lead,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    capsule(t, Look::Quiet, key, label, Some(lead), enabled, on_press)
}

pub fn primary(
    t: &Theme,
    key: &str,
    label: &str,
    icon: Option<Glyph>,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let lead = icon.map(Lead::Still);
    capsule(t, Look::Primary, key, label, lead, enabled, on_press)
}

pub fn danger(
    t: &Theme,
    key: &str,
    label: &str,
    icon: Option<Glyph>,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let lead = icon.map(Lead::Still);
    capsule(t, Look::Danger, key, label, lead, enabled, on_press)
}

/// `ICON_BUTTON`: `size-10`, round, a quiet icon that darkens on hover.
pub fn icon_button(
    t: &Theme,
    key: &str,
    label: &str,
    icon: El,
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
        .child(icon)
}

// ---------------------------------------------------------------- fields

/// `INPUT`: `rounded-2xl bg-wash px-4 py-2.5`, stronger while it has focus.
pub fn input(t: &Theme, edit: &TextEdit, key: &str, label: &str) -> El {
    text_input(edit, base())
        .single_line()
        .align_y(Align::Center)
        .key(key.to_owned())
        .label(label.to_owned())
        .color(t.text)
        .w_full()
        .h(44.0)
        .px(16.0)
        .radius(16.0)
        .fill(t.hover)
        .focus_fill(t.press)
}

/// The field of a `TextArea`: several lines, Return breaking them (as a `<textarea>`'s does).
/// Bind it (`on_edit`) and limit it, then give it to [`text_area`].
pub fn area_input(t: &Theme, edit: &TextEdit, key: &str, label: &str) -> El {
    text_input(edit, base())
        .return_inserts_newline(true)
        .key(key.to_owned())
        .label(label.to_owned())
        .color(t.text)
        .w_full()
}

/// `TextArea`: `min-h-32`, the text scrolling inside it past four and a half lines.
pub fn text_area(t: &Theme, key: &str, field: El) -> El {
    el().key(format!("{key}-box"))
        .w_full()
        .h(128.0)
        .px(16.0)
        .py(10.0)
        .radius(16.0)
        .fill(t.hover)
        .child(rune::auto_grow(field, 4, 4).min_h(108.0).max_h(108.0))
}

/// `Field`: the label over the input, and a hint under it.
pub fn field(t: &Theme, key: &str, label: &str, input: El, hint: Option<&str>) -> El {
    let mut out = col()
        .key(format!("{key}-field"))
        .w_full()
        .child(text(label.to_owned()).font(sm_medium()).color(t.text2));
    match hint {
        Some(hint) => {
            let id = format!("{key}-hint");
            out = out.child(input.mt(6.0).described_by(id.clone())).child(
                text(hint.to_owned())
                    .key(id)
                    .font(xs())
                    .color(t.text3)
                    .wrap()
                    .mt(4.0),
            );
        }
        None => out = out.child(input.mt(6.0)),
    }
    out
}

/// A `<select>`: the field that shows the choice made and opens the list of the others.
pub fn select(t: &Theme, pick: crate::admin::Pick, shown: &str, open: bool, enabled: bool) -> El {
    let field = row()
        .key(pick.key())
        .role("combobox")
        .label(pick.label())
        .expanded(open)
        .disabled(!enabled)
        .focusable(enabled)
        .press_on_return()
        .w_full()
        .h(44.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .radius(16.0)
        .fill(if open { t.press } else { t.hover })
        .child(
            text(shown.to_owned())
                .font(base())
                .color(t.text)
                .truncate()
                .shrink()
                .grow(1.0),
        )
        .child(glyph(Glyph::ChevronDown, 16.0, t.text2));
    if enabled {
        field
            .cursor(Cursor::Pointer)
            .hover_fill(t.press)
            .on_press(move |s: &mut State| crate::admin::toggle_select(s, pick))
    } else {
        field.opacity(0.5)
    }
}

/// A labelled `<select>` (`Select`), dimmed and shut while `enabled` is false.
pub fn select_field(
    t: &Theme,
    pick: crate::admin::Pick,
    shown: &str,
    open: bool,
    enabled: bool,
) -> El {
    field(
        t,
        pick.key(),
        pick.label(),
        select(t, pick, shown, open, enabled),
        None,
    )
}

/// A failure under a form or a list, said in the server's words (`Problem`).
pub fn problem(t: &Theme, key: &str, message: Option<&str>) -> Option<El> {
    message.map(|m| {
        text(m.to_owned())
            .key(key.to_owned())
            .role("alert")
            .font(sm())
            .color(t.danger)
            .wrap()
    })
}

/// `Switch`: the whole row is the control.
pub fn switch(
    t: &Theme,
    key: &str,
    label: &str,
    hint: Option<&str>,
    checked: bool,
    on_press: impl Fn(&mut State) + 'static,
) -> El {
    let mut words = col().shrink().min_w(0.0).child(
        text(label.to_owned())
            .font(base_medium())
            .color(t.text)
            .wrap(),
    );
    if let Some(hint) = hint {
        words = words.child(text(hint.to_owned()).font(sm()).color(t.text2).wrap());
    }
    row()
        .key(key.to_owned())
        .role("switch")
        .label(label.to_owned())
        .checked(checked)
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
        .child(words)
        .child(
            el().size(48.0, 28.0)
                .radius(14.0)
                .fill(if checked { t.accent } else { t.press })
                .a11y_hidden()
                .child(
                    el().key(format!("{key}-knob"))
                        .pin(
                            Some(if checked { 24.0 } else { 4.0 }),
                            Some(4.0),
                            None,
                            None,
                        )
                        .size(20.0, 20.0)
                        .radius(10.0)
                        .fill(if checked { t.on_accent } else { t.text2 }),
                ),
        )
}

/// `Segmented`: a labelled row of mutually exclusive choices.
pub fn segmented<T: Copy + PartialEq + 'static>(
    t: &Theme,
    key: &str,
    label: &str,
    value: T,
    options: &[(T, &'static str, &'static str)],
    on_pick: impl Fn(&mut State, T) + Clone + 'static,
) -> El {
    let mut track = row()
        .key(format!("{key}-options"))
        .role("group")
        .label(label.to_owned())
        .w_full()
        .mt(6.0)
        .padding(4.0)
        .gap(4.0)
        .radius(18.0)
        .fill(t.hover);
    for (option, wire, words) in options {
        let (option, on) = (*option, *option == value);
        let pick = on_pick.clone();
        track = track.child(
            row()
                .key(format!("{key}-{wire}"))
                .role("button")
                .label((*words).to_owned())
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .grow(1.0)
                .shrink()
                .h(28.0)
                .px(12.0)
                .center()
                .radius(14.0)
                .fill(if on { t.text } else { Color::TRANSPARENT })
                .hover_fill(if on { t.text } else { alpha(t.press, 0.5) })
                .on_press(move |s: &mut State| pick(s, option))
                .child(
                    text((*words).to_owned())
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(if on { t.on_accent } else { t.text2 }),
                ),
        );
    }
    col()
        .key(format!("{key}-segmented"))
        .w_full()
        .child(text(label.to_owned()).font(xs()).color(t.text2))
        .child(track)
}

// ---------------------------------------------------------------- badges and people

/// A small status pill (`rounded-full px-2.5 py-0.5 text-xs font-semibold`).
fn pill(label: &str, ink: Color, fill: Color) -> El {
    text(label.to_owned())
        .font(xs_semibold())
        .color(ink)
        .px(10.0)
        .py(2.0)
        .radius(10.0)
        .fill(fill)
        .shrink_by(0.0)
}

pub fn status_badge(t: &Theme, status: Status) -> El {
    let (ink, fill) = match status {
        Status::Approved => (t.accent, alpha(t.accent, 0.15)),
        Status::Pending => (t.warn, alpha(t.warn, 0.15)),
        Status::Rejected => (t.danger, alpha(t.danger, 0.15)),
        Status::Suspended => (t.text2, t.press),
    };
    pill(status.label(), ink, fill)
}

pub fn role_badge(t: &Theme, role: Role) -> Option<El> {
    (role == Role::Admin).then(|| pill("Quản trị", t.on_accent, t.text))
}

/// `LevelBadge`: how much an announcement matters, in a word.
pub fn level_badge(t: &Theme, level: Level) -> El {
    let (ink, fill) = match level {
        Level::Info => (t.text2, t.press),
        Level::Update => (t.accent, alpha(t.accent, 0.15)),
        Level::Warning => (t.warn, alpha(t.warn, 0.15)),
        Level::Urgent => (t.danger, alpha(t.danger, 0.15)),
    };
    pill(level.label(), ink, fill)
}

/// "Bảo trì", on a maintenance notice.
pub fn maintenance_badge(t: &Theme) -> El {
    row()
        .gap(4.0)
        .px(10.0)
        .py(2.0)
        .radius(10.0)
        .fill(alpha(t.warn, 0.15))
        .center_y()
        .shrink_by(0.0)
        .child(glyph(Glyph::Wrench, 12.0, t.warn))
        .child(text("Bảo trì").font(xs_semibold()).color(t.warn))
}

/// Picture, name and address: who a row is about (`Person`).
pub fn person(s: &State, user: &ManagedUser) -> El {
    let t = &s.theme;
    let name = model::name_of(user);
    let url = crate::account::model::picture_url(s.api.origin(), user.avatar.as_deref());
    row()
        .gap(12.0)
        .center_y()
        .min_w(0.0)
        .child(super::super::account::avatar_of(
            s,
            url.as_deref(),
            Size::Thumb,
            &name,
            40.0,
            sm_semibold(),
        ))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(name).font(base_semibold()).color(t.text).truncate())
                .child(
                    text(model::address_of(user))
                        .font(sm())
                        .color(t.text2)
                        .truncate(),
                ),
        )
}

/// One large figure with its label, and a line of context under it (`Figure`).
pub fn figure(t: &Theme, label: &str, value: &str, detail: Option<El>) -> El {
    let mut out = col()
        .min_w(0.0)
        .role("group")
        .label(format!("{label}: {value}"))
        .child(text(label.to_owned()).font(sm()).color(t.text2))
        .child(
            text(value.to_owned())
                .font(figures(36.0))
                .color(t.text)
                .mt(4.0)
                .wrap(),
        );
    if let Some(detail) = detail {
        out = out.child(detail.mt(6.0));
    }
    out
}

/// The line of context under a figure (`text-sm text-ink-3`).
pub fn detail(t: &Theme, words: impl Into<String>) -> El {
    text(words.into()).font(sm()).color(t.text3).wrap()
}

/// A filled bar for a share of something (`Meter`). Decorative: the figure is written beside it.
pub fn meter(t: &Theme, percent: f64, tone: Color) -> El {
    let frac = (percent / 100.0).clamp(0.0, 1.0) as f32;
    el().w_full()
        .h(6.0)
        .radius(3.0)
        .fill(t.press)
        .a11y_hidden()
        .child(el().h_full().w_frac(frac).radius(3.0).fill(tone))
}

/// A titled block (`Section`): `font-display text-2xl font-bold`, then `mt-5`.
pub fn section(t: &Theme, key: &str, title_text: &str, body: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .min_w(0.0)
        .child(
            text(title_text.to_owned())
                .font(title())
                .color(t.text)
                .role("heading")
                .level(2),
        )
        .child(el().w_full().mt(20.0).child(body))
}

/// A placeholder while an answer loads (`animate-pulse rounded-3xl bg-wash`).
pub fn placeholder(t: &Theme, height: f32, radius: f32) -> El {
    crate::ui::pulse(
        el().w_full()
            .h(height)
            .radius(radius)
            .fill(t.hover)
            .a11y_hidden(),
    )
}

/// A card on the page (`rounded-3xl bg-wash p-5`).
pub fn card(t: &Theme) -> El {
    col().w_full().padding(20.0).radius(24.0).fill(t.hover)
}

/// A thin line between rows (`divide-y divide-line`).
pub fn rule(t: &Theme) -> El {
    el().w_full().h(1.0).fill(t.line).a11y_hidden()
}
