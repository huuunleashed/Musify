//! What opens under the toolbar while arranging (`RelaxMode.tsx`'s `Popover`s): the list of
//! widgets to add, the ready-made layouts, and a widget's own options. Glass panels hung under
//! the button that opened them, closed by a press anywhere else.

use rune::{Align, Color, Cursor, El, Side, Transition, col, el, row, text};

use super::MENU_MARK;
use super::icons::{Glyph, glyph};
use crate::app::State;
use crate::glass::Variant;
use crate::relax::Menu;
use crate::relax::layout::{Choice, Kind, PRESETS, WidgetOption};
use crate::theme::{Theme, font};
use crate::views::glass_panel;

/// `wide`: `sm:w-[23rem]`.
const WIDTH: f32 = 368.0;
/// The add list's room: `max-h-[min(34rem,70vh)]`.
const MOST: f32 = 544.0;

/// The widget's icon in the list of widgets (`ICONS`).
fn icon_of(kind: Kind) -> Glyph {
    match kind {
        Kind::Clock => Glyph::Clock,
        Kind::Player => Glyph::CirclePlay,
        Kind::Artwork => Glyph::Image,
        Kind::Waveform => Glyph::AudioWaveform,
        Kind::Lyrics => Glyph::MicVocal,
        Kind::Queue => Glyph::ListMusic,
        Kind::Calendar => Glyph::CalendarDays,
        Kind::Notes => Glyph::StickyNote,
        Kind::Focus => Glyph::Timer,
        Kind::Breathe => Glyph::Wind,
        Kind::Today => Glyph::ChartColumn,
    }
}

/// The panel that is open, if any.
pub fn menu(s: &State, window: (f32, f32)) -> Option<El> {
    let t = &s.theme;
    let width = WIDTH.min(window.0 - 24.0);
    let (anchor, label, body, align) = match &s.relax.menu {
        Menu::Closed => return None,
        Menu::Add => (
            "rx-add",
            "Thêm tiện ích",
            add_list(s, window.1),
            Align::Start,
        ),
        Menu::Presets => ("rx-presets", "Bố cục mẫu", presets(s), Align::Start),
        Menu::Options(id) => {
            let item = s.relax.layout.iter().find(|i| i.id == *id)?;
            ("", "", options(s, item), Align::End)
        }
    };
    let (anchor, label) = match &s.relax.menu {
        Menu::Options(id) => (
            format!("rx-options-{id}"),
            format!(
                "Tùy chỉnh {}",
                s.relax
                    .layout
                    .iter()
                    .find(|i| i.id == *id)
                    .map_or("", |i| i.kind.spec().label)
            ),
        ),
        _ => (anchor.to_owned(), label.to_owned()),
    };
    let _ = t;
    Some(
        glass_panel(MENU_MARK, 24.0, Variant::Panel)
            .key("rx-menu")
            .role("dialog")
            .label(label)
            .w(width)
            .anchored_fit(anchor, Side::Bottom, align, 8.0)
            .modal(true, |s: &mut State| s.relax.menu = Menu::Closed)
            // The web's popovers appear and go at once; a fading pane would lose its backdrop.
            .transition(Transition::none())
            .child(col().w_full().min_h(0.0).padding(8.0).child(body)),
    )
}

/// "Thêm tiện ích": every widget with its icon, name and what it does.
fn add_list(s: &State, window_h: f32) -> El {
    let t = &s.theme;
    let mut list = col()
        .key("rx-add-list")
        .w_full()
        .gap(2.0)
        .max_h(MOST.min(window_h * 0.7))
        .min_h(0.0)
        .shrink()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    for kind in Kind::ALL {
        let spec = kind.spec();
        list = list.child(
            row()
                .key(format!("rx-add-{}", kind.key()))
                .role("menuitem")
                .label(spec.label)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .padding(8.0)
                .gap(12.0)
                .items_start()
                .radius(16.0)
                .hover_fill(t.press)
                .on_press(move |s: &mut State| {
                    s.relax.menu = Menu::Closed;
                    if let Err(words) = s.relax.add(kind) {
                        s.toast.show(words);
                    }
                })
                .child(
                    el().size(36.0, 36.0)
                        .radius(12.0)
                        .fill(t.hover)
                        .center()
                        .a11y_hidden()
                        .child(glyph(icon_of(kind), 16.0, t.text2)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .child(text(spec.label).font(font::strong()).color(t.text))
                        .child(
                            text(spec.hint)
                                .font(rune::TextStyle::new(12.0, 400.0).lh(16.5))
                                .color(t.text2)
                                .wrap()
                                .w_full(),
                        ),
                ),
        );
    }
    list
}

/// "Bố cục mẫu": the ready-made layouts, and what changing one replaces.
fn presets(s: &State) -> El {
    let t = &s.theme;
    let mut list = col().w_full().gap(2.0);
    for preset in &PRESETS {
        let id = preset.id;
        list = list.child(
            col()
                .key(format!("rx-preset-{id}"))
                .role("menuitem")
                .label(preset.label)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .padding(10.0)
                .radius(16.0)
                .hover_fill(t.press)
                .on_press(move |s: &mut State| s.relax.apply_preset(id))
                .child(text(preset.label).font(font::strong()).color(t.text))
                .child(
                    text(preset.hint)
                        .font(rune::TextStyle::new(12.0, 400.0).lh(16.5))
                        .color(t.text2)
                        .wrap()
                        .w_full(),
                ),
        );
    }
    list.child(
        text(format!(
            "Thay bố cục cho {}. Đang có {} tiện ích.",
            s.relax.shape().label(),
            s.relax.layout.len()
        ))
        .font(rune::TextStyle::new(12.0, 400.0).lh(16.0))
        .color(t.text3)
        .wrap()
        .w_full()
        .px(12.0)
        .pt(8.0)
        .pb(4.0),
    )
}

/// A widget's options: its name, then each choice it offers.
fn options(s: &State, item: &crate::relax::layout::Placement) -> El {
    let t = &s.theme;
    let spec = item.kind.spec();
    let mut body = col()
        .w_full()
        .padding(8.0)
        .gap(12.0)
        .child(text(spec.label).font(font::strong()).color(t.text));
    for option in spec.options {
        let chosen = item.option(option.key);
        body = body.child(if option.choices.len() > 3 {
            grid_of(t, &item.id, option, chosen)
        } else {
            segments(t, &item.id, option, chosen)
        });
    }
    body
}

/// Up to three exclusive choices as a track (`Segmented`).
fn segments(t: &Theme, id: &str, option: &WidgetOption, chosen: &str) -> El {
    let mut track = row()
        .key(format!("rx-opt-{id}-{}", option.key))
        .role("group")
        .label(option.label)
        .w_full()
        .gap(4.0)
        .padding(4.0)
        .radius(20.0)
        .fill(t.hover);
    for choice in option.choices {
        track = track.child(choice_button(t, id, option, choice, chosen, true));
    }
    col()
        .w_full()
        .child(text(option.label).font(font::small()).color(t.text2))
        .child(track.mt(6.0))
}

/// Four or more choices as a grid of three columns (the web's `grid-cols-3 gap-1.5` for up to
/// six; a longer list is a `<select>` there and a grid here).
fn grid_of(t: &Theme, id: &str, option: &WidgetOption, chosen: &str) -> El {
    let mut grid = row()
        .key(format!("rx-opt-{id}-{}", option.key))
        .role("group")
        .label(option.label)
        .w_full()
        .flex_wrap()
        .gap(6.0)
        .mt(6.0);
    for choice in option.choices {
        grid = grid.child(choice_button(t, id, option, choice, chosen, false));
    }
    col()
        .w_full()
        .child(text(option.label).font(font::small()).color(t.text2))
        .child(grid)
}

/// One choice. In a track it shares the width; in the grid, a third of it.
fn choice_button(
    t: &Theme,
    id: &str,
    option: &WidgetOption,
    choice: &Choice,
    chosen: &str,
    in_track: bool,
) -> El {
    let on = choice.value == chosen;
    let (widget, key, value) = (id.to_owned(), option.key, choice.value);
    let mut b = row()
        .key(format!("rx-opt-{id}-{key}-{value}"))
        .role("button")
        .label(choice.label)
        .checked(on)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .center()
        .px(8.0)
        .on_press(move |s: &mut State| s.relax.set_option(&widget, key, value));
    b = if in_track {
        b.grow(1.0)
            .h(28.0)
            .radius(14.0)
            .fill(if on { t.text } else { Color::TRANSPARENT })
            .hover_fill(if on { t.text } else { t.press })
    } else {
        // `min-h-10 rounded-2xl bg-wash`, a third of the row less its gaps.
        b.w((WIDTH - 16.0 - 16.0 - 12.0) / 3.0)
            .min_h(40.0)
            .radius(16.0)
            .fill(if on { t.text } else { t.hover })
            .hover_fill(if on { t.text } else { t.press })
    };
    b.child(
        text(choice.label)
            .font(if in_track {
                rune::TextStyle::new(12.0, 500.0).lh(16.0)
            } else {
                font::medium()
            })
            .color(if on { t.on_accent } else { t.text })
            .truncate(),
    )
}
