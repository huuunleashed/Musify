//! Musify Conclude (`apps/web/src/features/conclude/ConcludePage.tsx`, `conclude.css`): a deck
//! of glass cards in the window's own space, over two lights that take each card's colours. The
//! card in front is the one lens (one big lens is drawn every frame, so the cards beside it are
//! flat, as the web's are); the others sit turned away and set back, half hidden. The arrows,
//! the wheel, the keys, a drag and the dots turn pages. What is on a page is `slides`; the
//! picture to save is `poster`; the choice of month or year is `picker`.

mod picker;
mod poster;
mod slides;

use rune::{
    Beat, Color, Cursor, Curve, Drag, Easing, El, Phase, Sequence, Shadow, Transition, Tx,
    WheelEvent, WheelHandler, col, el, row, text,
};

use super::lucide::{Lucide, lucide};
use super::{PAGE_PAD, glass_panel_with};
use crate::app::{Load, State};
use crate::conclude::motion::{self, Place};
use crate::conclude::{Slide, Story};
use crate::glass::{Optics, Variant};
use crate::theme::{font, motion as springs};

/// The glass marks this page uses, in its block (`glass::mark`): the front card, the picker's
/// capsule and its list.
pub(super) mod mark {
    pub const CARD: u32 = 400;
    pub const PICKER: u32 = 401;
    pub const CHOICES: u32 = 402;
}

/// Where the deck sits: from `--deck-top` (9.5 rem) to `--deck-bottom` (8.5 rem) from the edges.
const DECK_TOP: f32 = 152.0;
const DECK_BOTTOM: f32 = 136.0;
/// The card is at most 68 rem wide and 44 rem tall (`.conclude-card`), and corners 2.5 rem.
const CARD_MAX_W: f32 = 1088.0;
const CARD_MAX_H: f32 = 704.0;
const CARD_RADIUS: f32 = 40.0;
/// Cards drawn each side of the front one.
const DISTANCE: usize = 1;
/// The cards' `perspective` (px).
const EYE: f32 = 1800.0;
/// How long after a page comes to the front its glass waits to appear: the card turns first.
const LENS_AFTER: f64 = 0.5;

/// How the deck turns: 720 ms on `cubic-bezier(0.2, 0.8, 0.2, 1)`.
fn turning() -> Curve {
    Curve::tween(0.72, Easing::cubic(0.2, 0.8, 0.2, 1.0))
}

/// The card's size for the window: what the deck's room allows.
pub(super) fn card_size(window: (f32, f32)) -> (f32, f32) {
    let room = (window.1 - DECK_TOP - DECK_BOTTOM).max(240.0);
    ((window.0 - 32.0).min(CARD_MAX_W), room.min(CARD_MAX_H))
}

/// The whole window while the page is open.
pub fn stage(s: &State, window: (f32, f32)) -> El {
    let c = &s.conclude;
    let reduced = s.appearance.reduced;
    let width = window.0;
    // Lands whole, as a page does: its glass cards would show black while it faded in.
    let mut stage = crate::glass::host_whole(el())
        .key("conclude")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        // The wheel turns pages: down or right is next, one flick one page.
        .on_wheel_handler(WheelHandler::new(
            |s: &mut State, e: WheelEvent, _: &mut Tx| {
                s.conclude
                    .wheel(if e.dy.abs() >= e.dx.abs() { e.dy } else { e.dx });
                true
            },
        ))
        // A drag carries the deck along, and turns the page if it went far enough or fast.
        .on_drag(
            move |s: &mut State, d: &mut Drag, _: &mut Tx| match d.phase {
                Phase::Down => s.conclude.begin_drag(),
                Phase::Move => {
                    if d.dx.abs() > 8.0 && d.dx.abs() > d.dy.abs() {
                        s.conclude.follow(d.dx / (width * 0.62));
                    }
                }
                Phase::Up => {
                    if d.cancelled() {
                        s.conclude.follow(0.0);
                    } else {
                        s.conclude.end_drag(d.dx);
                    }
                }
            },
        )
        .child(orbs(s, window, reduced));
    stage = match &c.story {
        Load::Ready(story) => stage.children(deck(s, story, window, reduced)),
        Load::Failed(message) => stage.child(failed(s, message)),
        Load::Idle | Load::Loading => stage.child(loading(s, window)),
    };
    // The poster is mounted for the frame it is read back in, off to the side.
    stage
        .children(picker::choices(s))
        .children(poster::poster(s))
}

/// Three soft lights drawn as gradients (a blur this size would cost every frame), in the two
/// colours of the page in front, drifting slowly (`.conclude-orbs`).
fn orbs(s: &State, window: (f32, f32), reduced: bool) -> El {
    const DRIFT_A: &[Beat] = &[
        Beat::new(0.0),
        Beat::new(18.0).translate(115.0, 77.0).scale(1.15),
        Beat::new(36.0),
    ];
    const DRIFT_B: &[Beat] = &[
        Beat::new(0.0).translate(115.0, 77.0).scale(1.15),
        Beat::new(23.0),
        Beat::new(46.0).translate(115.0, 77.0).scale(1.15),
    ];
    const DRIFT_C: &[Beat] = &[
        Beat::new(0.0),
        Beat::new(29.0).translate(115.0, 77.0).scale(1.15),
        Beat::new(58.0),
    ];
    let [one, two] = s.conclude.lights_now(reduced);
    let mixed = {
        let m = motion::mix(
            [one.r, one.g, one.b, one.a],
            [two.r, two.g, two.b, two.a],
            0.5,
        );
        Color {
            r: m[0],
            g: m[1],
            b: m[2],
            a: m[3],
        }
    };
    let vmax = window.0.max(window.1);
    let light = |key: &str,
                 at: (f32, f32),
                 size: f32,
                 color: Color,
                 opacity: f32,
                 drift: &'static [Beat]| {
        el().key(key.to_owned())
            .pin(Some(at.0), Some(at.1), None, None)
            .size(size, size)
            .radial_gradient(
                [0.5, 0.5],
                [size / 2.0, size / 2.0],
                [
                    (
                        0.0,
                        Color {
                            a: opacity,
                            ..color
                        },
                    ),
                    (1.0, Color { a: 0.0, ..color }),
                ],
            )
            // Drifting over many seconds: ten looks a second are plenty, and let the window rest
            // between them.
            .sequence(Sequence::new(drift).repeating().fps(10.0))
            .a11y_hidden()
    };
    let big = vmax * 0.7;
    el().key("conclude-orbs")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_soft(0.0)
        .a11y_hidden()
        .child(light(
            "conclude-orb-1",
            (-0.2 * vmax, -0.16 * vmax),
            big,
            one,
            0.6,
            DRIFT_A,
        ))
        .child(light(
            "conclude-orb-2",
            (window.0 + 0.24 * vmax - big, window.1 + 0.26 * vmax - big),
            big,
            two,
            0.6,
            DRIFT_B,
        ))
        .child(light(
            "conclude-orb-3",
            (window.0 * 0.3, window.1 * 0.26),
            vmax * 0.42,
            mixed,
            0.45,
            DRIFT_C,
        ))
}

/// A card's worth of placeholder while the story is read (`Loading`).
fn loading(s: &State, window: (f32, f32)) -> El {
    let (w, h) = card_size(window);
    let t = &s.theme;
    el().key("conclude-loading")
        .pin(Some(0.0), Some(DECK_TOP), Some(0.0), Some(DECK_BOTTOM))
        .center()
        .a11y_hidden()
        .child(crate::ui::pulse(
            el().size(w, h).radius(CARD_RADIUS).fill(t.hover),
        ))
}

/// What a story that could not be told says (`ErrorNotice` under the nav).
fn failed(s: &State, message: &str) -> El {
    let t = &s.theme;
    col()
        .key("conclude-failed")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .px(PAGE_PAD)
        .pt(92.0)
        .child(crate::ui::error_notice(
            "conclude-error",
            "Không tải được bản xem trước",
            message,
            t,
            crate::conclude::retry,
        ))
}

/// The bar above the deck, the cards, the arrows and the dots.
fn deck(s: &State, story: &Story, window: (f32, f32), reduced: bool) -> Vec<El> {
    let t = &s.theme;
    let c = &s.conclude;
    let count = story.slides.len();
    let (w, h) = card_size(window);
    let deck_h = (window.1 - DECK_TOP - DECK_BOTTOM).max(240.0);

    // The cards, the front one last in the tree so its glass is drawn over the others.
    let mut cards = el()
        .key("conclude-deck")
        .role("group")
        .label(format!(
            "Musify Conclude, {}",
            crate::conclude::periods::label(story.report.period)
        ))
        .pin(Some(0.0), Some(DECK_TOP), Some(0.0), Some(DECK_BOTTOM));
    for (position, slide) in story.slides.iter().enumerate() {
        if position.abs_diff(c.index) > DISTANCE {
            continue;
        }
        let offset = position as f32 - c.index as f32 + c.drag;
        cards = cards.child(card(
            s,
            story,
            slide,
            position,
            offset,
            (w, h),
            (window.0, deck_h),
            reduced,
        ));
    }

    let arrow = |key: &'static str, label: &'static str, which: Lucide, left: bool, off: bool| {
        let top = DECK_TOP + deck_h / 2.0 - 24.0;
        let button = el()
            .key(key)
            .role("button")
            .label(label)
            .help(label)
            .focusable(!off)
            .disabled(off)
            .press_on_return()
            .size(48.0, 48.0)
            .radius(24.0)
            .center()
            .fill(t.press)
            .child(lucide(which, 20.0, t.text));
        let button = if left {
            button.pin(Some(16.0), Some(top), None, None)
        } else {
            button.pin(None, Some(top), Some(16.0), None)
        };
        if off {
            button.opacity(0.3)
        } else {
            button
                .cursor(Cursor::Pointer)
                .hover_fill(t.hover)
                .press_scale(0.94)
                .press_motion(springs::snappy(), springs::snappy())
                .on_press(move |s: &mut State| s.conclude.step(if left { -1 } else { 1 }))
        }
    };

    let mut dots = row()
        .key("conclude-dots")
        .role("group")
        .label("Các trang")
        .pin(Some(0.0), None, Some(0.0), Some(DECK_BOTTOM - 40.0))
        .justify_center();
    for (position, slide) in story.slides.iter().enumerate() {
        let here = position == c.index;
        dots = dots.child(
            el().key(format!("conclude-dot-{position}"))
                .role("button")
                .label(slide.label)
                .help(slide.label)
                .checked(here)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(20.0, 28.0)
                .center()
                .on_press(move |s: &mut State| s.conclude.go(position))
                .child(
                    el().size(if here { 17.6 } else { 7.2 }, 7.2)
                        .radius(3.6)
                        .fill(if here { t.text } else { t.text3 }),
                ),
        );
    }

    vec![
        bar(s, story),
        cards,
        arrow(
            "conclude-previous",
            "Trang trước",
            Lucide::ChevronLeft,
            true,
            c.index == 0,
        ),
        arrow(
            "conclude-next",
            "Trang sau",
            Lucide::ChevronRight,
            false,
            c.index + 1 >= count,
        ),
        dots,
    ]
}

/// The bar above the deck: the choice of month or year, and where in the story you are.
fn bar(s: &State, story: &Story) -> El {
    let t = &s.theme;
    let c = &s.conclude;
    let left = if story.owner.is_some() {
        picker::preview_pill(s, story)
    } else {
        picker::picker(s, story)
    };
    row()
        .key("conclude-bar")
        .pin(Some(0.0), Some(DECK_TOP - 60.0), Some(0.0), None)
        .px(PAGE_PAD)
        .gap(12.0)
        .center_y()
        .child(left)
        .child(el().grow(1.0))
        .child(
            text(format!("{} / {}", c.index + 1, story.slides.len()))
                .key("conclude-count")
                .font(font::strong().features("'tnum' 1"))
                .color(t.text2),
        )
}

/// One card of the deck: placed for its distance from the front, with the lens behind its words
/// when it is the front one and at rest, a flat tint otherwise.
#[allow(clippy::too_many_arguments)]
fn card(
    s: &State,
    story: &Story,
    slide: &Slide,
    position: usize,
    offset: f32,
    (w, h): (f32, f32),
    (deck_w, deck_h): (f32, f32),
    reduced: bool,
) -> El {
    let t = &s.theme;
    let c = &s.conclude;
    let active = position == c.index;
    let place: Place = motion::place(offset, reduced);
    let lens_on = active && c.drag == 0.0 && (reduced || c.now - c.moved_at() > LENS_AFTER);
    let black = |a: f32| Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a,
    };

    let mut body = slides::body(s, story, slide, position, (w, h), active, reduced);
    if !active {
        body = body.a11y_hidden();
    }
    let layer = if lens_on {
        // The one lens: `optics={{ bezel: 28, refraction: 44, dispersion: 0 }}`, no colour
        // fringing (three passes on a surface this size).
        glass_panel_with(
            mark::CARD,
            CARD_RADIUS,
            Variant::Regular,
            Optics {
                bezel: 28.0,
                refraction: 44.0,
                dispersion: 0.0,
            },
        )
        .key("conclude-lens")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden()
    } else {
        // The cards beside it are turned away and half hidden: a flat tint looks the same
        // there, and keeps the page smooth.
        el().key("conclude-flat")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(CARD_RADIUS)
            .fill(Color { a: 0.55, ..t.bg })
            .box_shadow(Shadow {
                y: 14.0,
                blur: 44.0,
                spread: -14.0,
                color: black(0.6),
                ..Default::default()
            })
            .a11y_hidden()
            .transition(Transition::opacity())
    };

    let mut card = el()
        .key(format!("conclude-card-{position}"))
        .pin(
            Some((deck_w - w) / 2.0),
            Some((deck_h - h) / 2.0),
            None,
            None,
        )
        .size(w, h)
        .radius(CARD_RADIUS)
        .offset(place.across * w, 0.0)
        .offset_motion(turning())
        .scale(place.scale)
        .scale_motion(turning())
        .rotate_y(place.turn)
        .rotate_y_motion(turning())
        .perspective(EYE)
        .paint_order(10 - offset.abs().round() as i16)
        .role("group")
        .label(format!(
            "{}, trang {} trên {}",
            slide.label,
            position + 1,
            story.slides.len()
        ))
        .child(layer)
        .child(body);
    if !active {
        card = card
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut State| s.conclude.go(position));
    }
    // Cards come and go at the edges of the deck; the lens fades itself.
    card.transition(Transition::opacity())
}
