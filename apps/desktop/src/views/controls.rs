//! The controls the settings page, the nav's settings popover and the Now Playing sheet's
//! popovers share (`apps/web/src/design/Segmented.tsx`, `Range.tsx`, and the capsules the page
//! is made of).

use rune::{
    Color, Cursor, Drag, El, LineCap, Phase, Shape, TextStyle, Tx, canvas, col, el, row, text,
};

use crate::app::State;
use crate::theme::{Theme, font, motion};

// ---------------------------------------------------------------- icons

/// Lucide's outlines for what only these controls draw.
#[derive(Clone, Copy)]
pub(super) enum Sym {
    SlidersHorizontal,
    SlidersVertical,
    ImagePlus,
    RefreshCw,
    Sparkles,
    Type,
    Check,
    Trash,
    ChevronRight,
    UserRound,
    Download,
    Upload,
    Sofa,
}

pub(super) fn symbol(which: Sym, size: f32, color: Color) -> El {
    let d = match which {
        Sym::SlidersHorizontal => {
            "M21 4h-7M10 4H3M21 12h-9M8 12H3M21 20h-5M12 20H3M14 2v4M8 10v4M16 18v4"
        }
        Sym::SlidersVertical => {
            "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4"
        }
        Sym::ImagePlus => {
            "M16 5h6M19 2v6M21 11.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h7.5M21 15l-3.086-3.086a2 2 0 0 0-2.828 0L6 21M11 9a2 2 0 1 0-4 0a2 2 0 1 0 4 0"
        }
        Sym::RefreshCw => {
            "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8M21 3v5h-5M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16M8 16H3v5"
        }
        Sym::Sparkles => {
            "M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0zM20 3v4M22 5h-4M4 17v2M5 18H3"
        }
        Sym::Type => "M4 7V4h16v3M9 20h6M12 4v16",
        Sym::Check => "M20 6L9 17l-5-5",
        Sym::Trash => {
            "M3 6h18M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2M10 11v6M14 11v6"
        }
        Sym::ChevronRight => "M9 18l6-6-6-6",
        Sym::UserRound => "M12 13a5 5 0 1 0 0-10a5 5 0 1 0 0 10M20 21a8 8 0 0 0-16 0",
        Sym::Download => "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3",
        Sym::Upload => "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M17 8l-5-5-5 5M12 3v12",
        Sym::Sofa => {
            "M20 9V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v3M2 16a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-5a2 2 0 0 0-4 0v1.5a.5.5 0 0 1-.5.5h-11a.5.5 0 0 1-.5-.5V11a2 2 0 0 0-4 0zM4 18v2M20 18v2M12 4v9"
        }
    };
    let width = match which {
        Sym::Check => (size / 12.0).max(1.4) * 1.5,
        _ => (size / 12.0).max(1.4),
    };
    canvas(
        Shape::new()
            .view_box(24.0, 24.0)
            .stroke_svg(d, width, LineCap::Round, color),
    )
    .size(size, size)
    .a11y_hidden()
}

// ---------------------------------------------------------------- type

pub(super) fn xs() -> TextStyle {
    TextStyle::new(12.0, 400.0).lh(16.0)
}
pub(super) fn xs_medium() -> TextStyle {
    TextStyle::new(12.0, 500.0).lh(16.0)
}
pub(super) fn sm_semibold() -> TextStyle {
    TextStyle::new(14.0, 600.0).lh(20.0)
}
pub(super) fn sm_medium() -> TextStyle {
    TextStyle::new(14.0, 500.0).lh(20.0)
}
pub(super) fn sm() -> TextStyle {
    TextStyle::new(14.0, 400.0).lh(20.0)
}
/// A figure that changes (`tabular`).
fn figure() -> TextStyle {
    xs().features("'tnum' 1")
}

// ---------------------------------------------------------------- segmented (`Segmented.tsx`)

/// A labelled row of mutually exclusive choices: the legend over a `rounded-full bg-wash p-1`
/// track, the chosen one in ink. `options` are the value, a key for it, and its label.
pub(super) fn segmented<T: Copy + PartialEq + 'static>(
    t: &Theme,
    key: &str,
    label: &str,
    current: T,
    options: &[(T, &str, &str)],
    choose: fn(&mut State, T),
) -> El {
    let mut track = row()
        .key(key.to_owned())
        .role("group")
        .label(label.to_owned())
        .w_full()
        .gap(4.0)
        .padding(4.0)
        .radius(20.0)
        .fill(t.hover);
    for &(value, id, words) in options {
        let on = value == current;
        track = track.child(
            el().key(format!("{key}-{id}"))
                .role("button")
                .label(words.to_owned())
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .grow(1.0)
                .h(28.0)
                .px(12.0)
                .radius(14.0)
                .center()
                .fill(if on { t.text } else { Color::TRANSPARENT })
                .hover_group()
                .on_press(move |s: &mut State| choose(s, value))
                .child(
                    text(words.to_owned())
                        .font(xs_medium())
                        .color(if on { t.on_accent } else { t.text2 })
                        .group_color(if on { t.on_accent } else { t.text }),
                ),
        );
    }
    col()
        .key(format!("{key}-field"))
        .w_full()
        .child(text(label.to_owned()).font(xs()).color(t.text2))
        .child(track.mt(6.0))
}

// ---------------------------------------------------------------- range (`Range.tsx`)

/// What a slider spans and how it moves.
#[derive(Clone, Copy)]
pub(super) struct Span {
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

impl Span {
    /// The default: a fraction in 5 % steps.
    pub const UNIT: Span = Span {
        min: 0.0,
        max: 1.0,
        step: 0.05,
    };

    /// Where `value` stands along the track, 0 to 1.
    pub fn fraction(self, value: f32) -> f32 {
        if self.max > self.min {
            ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The value at `fraction` along the track, snapped to a step.
    pub fn at(self, fraction: f32) -> f32 {
        let raw = self.min + fraction.clamp(0.0, 1.0) * (self.max - self.min);
        let snapped = (raw / self.step).round() * self.step;
        // `0.1 × 3` is not 0.3: keep what is shown and what is stored from drifting.
        let value = (snapped * 1000.0).round() / 1000.0;
        value.clamp(self.min, self.max)
    }
}

/// `percent` in `Range.tsx`: a fraction as a percentage.
pub(super) fn percent(value: f32) -> String {
    format!("{}%", (value * 100.0).round())
}

/// A labelled slider for a setting that is a matter of degree: the label and the value over the
/// track (the web's `.scrubber`), and what the two ends mean under it.
#[allow(clippy::too_many_arguments)]
pub(super) fn range(
    t: &Theme,
    key: &str,
    label: &str,
    ends: (&str, &str),
    value: f32,
    span: Span,
    shown: String,
    enabled: bool,
    set: fn(&mut State, f32),
) -> El {
    let track = super::now_playing::bar(key, span.fraction(value), enabled, t)
        .w_full()
        .mt(6.0)
        .role("slider")
        .label(label.to_owned())
        .range_value(f64::from(value), f64::from(span.min), f64::from(span.max))
        .range_step(f64::from(span.step))
        .a11y_value(shown.clone())
        .disabled(!enabled)
        .on_step(move |s: &mut State, steps: i32, _: &mut Tx| {
            set(
                s,
                span.at(span.fraction(value) + steps as f32 * span.step / (span.max - span.min)),
            );
        })
        .on_set_value(move |s: &mut State, v: f64, _: &mut Tx| {
            set(s, span.at(span.fraction(v as f32)));
        })
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            if d.w <= 0.0 || !enabled {
                return;
            }
            set(s, span.at(d.x / d.w));
            if matches!(d.phase, Phase::Move) {
                tx.instant();
            }
        });
    col()
        .key(format!("{key}-field"))
        .w_full()
        .child(
            row()
                .w_full()
                .justify_between()
                .a11y_hidden()
                .child(text(label.to_owned()).font(xs()).color(t.text2))
                .child(text(shown).font(figure()).color(t.text2)),
        )
        .child(track)
        .child(
            row()
                .w_full()
                .justify_between()
                .a11y_hidden()
                .child(
                    text(ends.0.to_owned())
                        .font(TextStyle::new(11.0, 400.0).lh(16.0))
                        .color(t.text3),
                )
                .child(
                    text(ends.1.to_owned())
                        .font(TextStyle::new(11.0, 400.0).lh(16.0))
                        .color(t.text3),
                ),
        )
}

// ---------------------------------------------------------------- capsules

/// The quiet capsule with an icon (`rounded-full bg-wash px-5 py-2.5 text-sm font-semibold`).
pub(super) fn pill_button(
    t: &Theme,
    key: &str,
    label: &str,
    icon: Option<Sym>,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .self_start()
        .h(40.0)
        .px(20.0)
        .gap(8.0)
        .center_y()
        .radius(20.0)
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy());
    if let Some(icon) = icon {
        button = button.child(symbol(icon, 16.0, t.text));
    }
    button
        .child(text(label.to_owned()).font(sm_semibold()).color(t.text))
        .on_press(on_press)
}

/// A group in the appearance section: `h3 text-sm font-semibold`, its hint, then its body.
pub(super) fn group(t: &Theme, key: &str, title: &str, hint: Option<&str>, body: El) -> El {
    let mut head = col().w_full().child(
        text(title.to_owned())
            .font(sm_semibold())
            .color(t.text)
            .role("heading")
            .level(3),
    );
    if let Some(hint) = hint {
        head = head.child(
            text(hint.to_owned())
                .font(xs())
                .color(t.text3)
                .wrap()
                .w_full()
                .mt(2.0),
        );
    }
    col()
        .key(key.to_owned())
        .w_full()
        .child(head)
        .child(body.mt(12.0))
}

/// A section's title (`font-display text-2xl font-bold`).
pub(super) fn section_title(t: &Theme, title: &str) -> El {
    text(title.to_owned())
        .font(font::title().lh(32.0))
        .color(t.text)
        .role("heading")
        .level(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slider_snaps_to_its_step_and_stays_in_range() {
        let unit = Span::UNIT;
        assert_eq!(unit.at(0.0), 0.0);
        assert_eq!(unit.at(1.0), 1.0);
        assert_eq!(unit.at(0.5), 0.5);
        // The nearest of 5 % steps.
        assert_eq!(unit.at(0.712), 0.7);
        assert_eq!(unit.at(0.74), 0.75);
        assert_eq!(unit.at(-3.0), 0.0);
        assert_eq!(unit.at(9.0), 1.0);
    }

    #[test]
    fn a_slider_with_its_own_span_maps_both_ways() {
        let speed = Span {
            min: 0.5,
            max: 2.0,
            step: 0.1,
        };
        assert_eq!(speed.at(0.0), 0.5);
        assert_eq!(speed.at(1.0), 2.0);
        assert!((speed.fraction(1.25) - 0.5).abs() < 1e-6);
        assert_eq!(speed.at(speed.fraction(1.3)), 1.3);
        let blur = Span {
            min: 0.0,
            max: 24.0,
            step: 1.0,
        };
        assert_eq!(blur.at(0.5), 12.0);
        assert_eq!(blur.fraction(24.0), 1.0);
    }

    #[test]
    fn a_degenerate_slider_does_not_divide_by_zero() {
        let flat = Span {
            min: 1.0,
            max: 1.0,
            step: 1.0,
        };
        assert_eq!(flat.fraction(1.0), 0.0);
    }

    #[test]
    fn a_fraction_reads_as_a_percentage() {
        assert_eq!(percent(0.95), "95%");
        assert_eq!(percent(0.0), "0%");
    }
}
