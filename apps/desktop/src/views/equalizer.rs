//! Bộ chỉnh âm (`apps/web/src/player/EqualizerPanel.tsx`): the switch, the presets, the curve
//! as it will be heard, ten faders and the preamp, in a glass dialog over the window (the web's
//! `Dialog wide`). It opens from the Now Playing sheet's sliders button and from the settings
//! page, as on the web.

use rune::{
    Color, Cursor, Drag, El, LineCap, Phase, Shadow, Shape, TextStyle, Transition, Tx, canvas, col,
    el, row, text,
};

use super::glass_panel;
use crate::app::State;
use crate::equalizer::{
    self, BANDS, CURVE_RATE, LIMIT_DB, PRESETS, band_label, preset_of, response_at, safe_preamp,
    signed, signed_number,
};
use crate::glass::{Variant, mark};
use crate::theme::{Theme, font, motion};
use crate::ui::{Icon, icon};

/// The web dialog's `wide` width (44rem) and padding (`sm:p-7`).
const WIDTH: f32 = 704.0;
const PAD: f32 = 28.0;
/// A fader's box (`h-44 w-9`) and the inset its track and knob travel within (`0.5rem`).
const FADER_H: f32 = 176.0;
const FADER_W: f32 = 36.0;
const INSET: f32 = 8.0;
const KNOB: f32 = 32.0;
/// The curve's drawing box and its vertical range, a little past the faders (`CURVE_RANGE_DB`).
const CURVE_W: f32 = 600.0;
const CURVE_H: f32 = 150.0;
const CURVE_RANGE_DB: f64 = 18.0;
const CURVE_POINTS: usize = 120;
/// Bands of the fill's fade (`eq-fill`: accent at 45 % down to nothing).
const FILL_BANDS: usize = 12;

pub fn open(s: &mut State) {
    s.now_playing.equalizer_open = true;
    s.now_playing.sleep_open = false;
}

pub fn close(s: &mut State) {
    s.now_playing.equalizer_open = false;
}

/// The sheet's sliders button (`EqualizerButton`, the icon variant): accent while it is on.
pub fn button(s: &State) -> El {
    let t = &s.theme;
    let on = s.playback.equalizer().settings.enabled;
    let label = if on {
        "Bộ chỉnh âm: đang bật"
    } else {
        "Bộ chỉnh âm"
    };
    el().key("np-equalizer")
        .role("button")
        .label(label)
        .help(label)
        .has_popup(rune::HasPopup::Dialog)
        .expanded(s.now_playing.equalizer_open)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .hover_fill(t.press)
        .press_scale(0.92)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(open)
        .child(sliders_icon(20.0, if on { t.accent } else { t.text3 }))
}

/// The dialog, when it is open: the window dims behind it, and a click there closes it.
pub fn dialog(s: &State, window: (f32, f32)) -> Option<El> {
    if !s.now_playing.equalizer_open {
        return None;
    }
    let t = &s.theme;
    let width = WIDTH.min(window.0 - 24.0);
    let body = col()
        .key("eq-body")
        .w_full()
        .max_h(window.1 - 32.0)
        .scroll(rune::ScrollSpec::default())
        .child(
            col()
                .w_full()
                .padding(PAD)
                .child(header(t))
                .child(panel(s, width - 2.0 * PAD).mt(20.0)),
        );
    let panel = glass_panel(mark::EQUALIZER, 28.0, Variant::Panel)
        .key("eq-dialog")
        .role("dialog")
        .labelled_by("eq-title")
        .w(width)
        .clip_rounded(28.0)
        .modal(true, close)
        .transition(Transition::offset(0.0, 24.0).combined(Transition::scale(0.94)))
        .child(body);
    Some(
        crate::glass::host(el())
            .key("eq-layer")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .child(
                el().key("eq-backdrop")
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .fill(rune::oklcha(0.0, 0.0, 0.0, 0.45))
                    .a11y_hidden()
                    .transition(Transition::opacity()),
            )
            .child(panel),
    )
}

fn header(t: &Theme) -> El {
    row()
        .w_full()
        .items_start()
        .justify_between()
        .gap(16.0)
        .child(
            text("Bộ chỉnh âm")
                .key("eq-title")
                .font(font::title().lh(32.0))
                .color(t.text)
                .role("heading")
                .level(2),
        )
        .child(
            el().key("eq-close")
                .role("button")
                .label("Đóng")
                .help("Đóng")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(40.0, 40.0)
                .radius(20.0)
                .mt(-4.0)
                .mr(-8.0)
                .center()
                .hover_fill(t.press)
                .press_scale(0.92)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(close)
                .child(icon(Icon::Close, 20.0, t.text2)),
        )
}

/// `EqualizerPanel`: everything under the title.
fn panel(s: &State, width: f32) -> El {
    let t = &s.theme;
    let settings = &s.playback.equalizer().settings;
    let on = settings.enabled;
    let mut bands = row()
        .key("eq-bands")
        .role("group")
        .label("Các dải tần")
        .w_full()
        .mt(12.0)
        .gap(2.0);
    for i in 0..BANDS.len() {
        bands = bands.child(fader(s, i));
    }
    let shaped = col()
        .key("eq-shaped")
        .w_full()
        .mt(20.0)
        .opacity(if on { 1.0 } else { 0.55 })
        .child(curve(s, on, width))
        .child(bands)
        .child(
            row()
                .w_full()
                .mt(20.0)
                .gap(16.0)
                .items_end()
                .child(preamp(s).grow(1.0).min_w(0.0))
                .child(reset_button(t)),
        )
        .child(
            text("Nhấp đúp vào một dải để đưa về 0 dB.")
                .font(font::small())
                .color(t.text3)
                .mt(12.0),
        );
    col()
        .w_full()
        .child(switch(s))
        .child(presets(s).mt(16.0))
        .child(shaped)
}

/// `Switch`: the whole row is the control.
fn switch(s: &State) -> El {
    let t = &s.theme;
    let on = s.playback.equalizer().settings.enabled;
    let hint = if on {
        "Đang chỉnh âm trên thiết bị này."
    } else {
        "Tắt: nhạc phát nguyên bản."
    };
    row()
        .key("eq-switch")
        .role("switch")
        .label("Bộ chỉnh âm")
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
        .on_press(|s: &mut State| {
            s.playback
                .equalize(|eq| eq.set_enabled(!eq.settings.enabled))
        })
        .child(
            col()
                .shrink()
                .min_w(0.0)
                .child(
                    text("Bộ chỉnh âm")
                        .font(TextStyle::new(16.0, 500.0).lh(24.0))
                        .color(t.text),
                )
                .child(
                    text(hint)
                        .font(TextStyle::new(14.0, 400.0).lh(20.0))
                        .color(t.text2)
                        .wrap(),
                ),
        )
        .child(
            el().size(48.0, 28.0)
                .radius(14.0)
                .fill(if on { t.accent } else { t.press })
                .a11y_hidden()
                .child(
                    el().key("eq-switch-knob")
                        .pin(Some(if on { 24.0 } else { 4.0 }), Some(4.0), None, None)
                        .size(20.0, 20.0)
                        .radius(10.0)
                        .fill(if on { t.on_accent } else { t.text2 }),
                ),
        )
}

/// "Kiểu âm thanh": a pill per preset, the matching one pressed; "Tùy chỉnh" when none match.
fn presets(s: &State) -> El {
    let t = &s.theme;
    let current = preset_of(&s.playback.equalizer().settings.gains).map(|p| p.id);
    let mut group = row()
        .key("eq-presets")
        .role("group")
        .label("Kiểu âm thanh")
        .w_full()
        .gap(6.0)
        .flex_wrap();
    for p in &PRESETS {
        let pressed = current == Some(p.id);
        let id = p.id;
        group = group.child(
            el().key(format!("eq-preset-{id}"))
                .role("button")
                .label(p.label)
                .checked(pressed)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(32.0)
                .px(12.0)
                .radius(16.0)
                .center()
                .fill(if pressed { t.text } else { t.hover })
                .hover_fill(if pressed { t.text } else { t.press })
                .press_scale(0.96)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(move |s: &mut State| s.playback.equalize(|eq| eq.apply_preset(id)))
                .child(text(p.label).font(font::medium()).color(if pressed {
                    t.on_accent
                } else {
                    t.text
                })),
        );
    }
    if current.is_none() {
        group = group.child(
            el().key("eq-preset-custom")
                .h(32.0)
                .px(12.0)
                .radius(16.0)
                .center()
                .border(1.0, t.line)
                .child(text("Tùy chỉnh").font(font::medium()).color(t.text2)),
        );
    }
    group
}

fn x_of(frequency: f64) -> f32 {
    let (low, high) = (20f64.log10(), 20_000f64.log10());
    ((frequency.log10() - low) / (high - low)) as f32 * CURVE_W
}

fn y_of(db: f64) -> f32 {
    let db = db.clamp(-CURVE_RANGE_DB, CURVE_RANGE_DB);
    CURVE_H / 2.0 - (db / CURVE_RANGE_DB) as f32 * (CURVE_H / 2.0)
}

/// `ResponseCurve`: what the chain does to each frequency, drawn as it will be heard, so the
/// preamp the client adds against clipping shows too.
fn curve(s: &State, on: bool, width: f32) -> El {
    let t = &s.theme;
    let settings = &s.playback.equalizer().settings;
    let (gains, preamp) = settings.heard();
    let preamp = if on {
        safe_preamp(&gains, preamp, CURVE_RATE)
    } else {
        0.0
    };
    let points: Vec<[f32; 2]> = equalizer::log_frequencies(CURVE_POINTS)
        .into_iter()
        .map(|f| [x_of(f), y_of(response_at(f, &gains, preamp, CURVE_RATE))])
        .collect();
    let mut shape = Shape::new().view_box(CURVE_W, CURVE_H);
    for f in BANDS {
        let x = x_of(f);
        shape = shape.line([x, 0.0], [x, CURVE_H], 1.0, LineCap::Butt, t.line);
    }
    // The zero line, dashed `4 6`.
    let mut x = 0.0;
    while x < CURVE_W {
        let end = (x + 4.0 * CURVE_W / width).min(CURVE_W);
        shape = shape.line(
            [x, CURVE_H / 2.0],
            [end, CURVE_H / 2.0],
            1.0,
            LineCap::Butt,
            t.text3,
        );
        x += 10.0 * CURVE_W / width;
    }
    shape = fill_under(shape, &points, t.accent);
    shape = shape.stroke(points, 2.5, t.accent);
    canvas(shape)
        .key("eq-curve")
        .w_full()
        .h(112.0)
        .a11y_hidden()
}

/// The area under the curve, fading from 45 % accent at the top of the box to nothing at its
/// foot: horizontal bands of triangles, each band a step down.
fn fill_under(shape: Shape, points: &[[f32; 2]], accent: Color) -> Shape {
    let mut tris = Vec::new();
    let mut colors = Vec::new();
    let band_h = CURVE_H / FILL_BANDS as f32;
    for b in 0..FILL_BANDS {
        let (top, bottom) = (b as f32 * band_h, (b + 1) as f32 * band_h);
        let alpha = 0.45 * (1.0 - (b as f32 + 0.5) / FILL_BANDS as f32);
        let color = accent.alpha(alpha);
        for pair in points.windows(2) {
            let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
            let (a, c) = (y0.clamp(top, bottom), y1.clamp(top, bottom));
            if a >= bottom && c >= bottom {
                continue;
            }
            tris.extend_from_slice(&[
                [x0, a],
                [x1, c],
                [x1, bottom],
                [x0, a],
                [x1, bottom],
                [x0, bottom],
            ]);
            colors.extend_from_slice(&[color, color]);
        }
    }
    shape.triangles(tris, colors)
}

/// The gain a fader's pointer position stands for, on the 0.5 dB steps the web's range has.
fn gain_at(y: f32, height: f32) -> f64 {
    let travel = (height - 2.0 * INSET).max(1.0);
    let fraction = f64::from(((y - INSET) / travel).clamp(0.0, 1.0));
    let db = LIMIT_DB - fraction * 2.0 * LIMIT_DB;
    (db * 2.0).round() / 2.0
}

/// `Fader`: the gain above, a sunken track with the accent filled from the middle to the
/// knob, the knob, and the band below. The track and knob are drawn, not glass: each pane of
/// glass copies the frame, and twenty of them would be too many at once.
fn fader(s: &State, index: usize) -> El {
    let t = &s.theme;
    let value = s.playback.equalizer().settings.gains[index];
    let position = ((LIMIT_DB - value) / (2.0 * LIMIT_DB)) as f32;
    let travel = FADER_H - 2.0 * INSET;
    let fill_top = INSET + travel * position.min(0.5);
    let fill_h = travel * (position - 0.5).abs();
    let label = band_label(BANDS[index]);
    let black = |a: f32| rune::oklcha(0.0, 0.0, 0.0, a);
    // The web's sunken track and clear knob are glass; on a light page the well is a faint
    // shade and the knob nearly white.
    let light = t.tone == crate::settings::scheme::Tone::Light;
    let (well, well_rim, well_shade) = if light {
        (rune::oklcha(0.2, 0.02, 265.0, 0.08), black(0.06), 0.12)
    } else {
        (black(0.28), Color::WHITE.alpha(0.06), 0.4)
    };
    // `pin` is left, top, right, bottom; everything centres on the 36 pt column.
    let centred = |w: f32| (FADER_W - w) / 2.0;
    let track = el()
        .pin(Some(centred(10.0)), Some(INSET), None, Some(INSET))
        .w(10.0)
        .radius(5.0)
        .fill(well)
        .border(1.0, well_rim)
        .box_shadow(Shadow {
            y: 1.0,
            blur: 3.0,
            color: black(well_shade),
            inset: true,
            ..Default::default()
        });
    let fill = el()
        .pin(Some(centred(6.0)), Some(fill_top), None, None)
        .h(fill_h)
        .w(6.0)
        .radius(3.0)
        .fill(t.accent);
    let knob = el()
        .pin(
            Some(centred(KNOB)),
            Some(INSET + travel * position - KNOB / 2.0),
            None,
            None,
        )
        .size(KNOB, KNOB)
        .radius(KNOB / 2.0)
        .fill(Color::WHITE.alpha(if light { 0.7 } else { 0.16 }))
        .border_gradient(
            1.0,
            Color::WHITE.alpha(if light { 1.0 } else { 0.55 }),
            Color::WHITE.alpha(if light { 0.4 } else { 0.12 }),
        )
        .box_shadow(Shadow {
            y: 2.0,
            blur: 6.0,
            color: black(if light { 0.22 } else { 0.45 }),
            ..Default::default()
        });
    let set = move |s: &mut State, db: f64| s.playback.equalize(|eq| eq.set_gain(index, db));
    let slider = el()
        .key(format!("eq-band-{index}"))
        .role("slider")
        .label(format!("{label}Hz"))
        .range_value(value, -LIMIT_DB, LIMIT_DB)
        .range_step(0.5)
        .a11y_value(signed(value))
        .focusable(true)
        .cursor(Cursor::Grab)
        .size(FADER_W, FADER_H)
        .on_step(move |s: &mut State, steps: i32, _: &mut Tx| {
            let now = s.playback.equalizer().settings.gains[index];
            set(s, now + f64::from(steps) * 0.5);
        })
        .on_set_value(move |s: &mut State, v: f64, _: &mut Tx| set(s, v))
        .on_double_press(move |s: &mut State| set(s, 0.0))
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            if d.h <= 0.0 {
                return;
            }
            match d.phase {
                // A second click resets the band; the rest of that press leaves it there.
                Phase::Down if d.clicks >= 2 => {
                    d.data = 1.0;
                    set(s, 0.0);
                }
                Phase::Down => {
                    d.data = 0.0;
                    set(s, gain_at(d.y, d.h));
                }
                Phase::Move if d.data == 0.0 => {
                    set(s, gain_at(d.y, d.h));
                    tx.instant();
                }
                _ => {}
            }
        })
        .child(track)
        .child(fill)
        .child(knob);
    let tabular = |weight: f32| TextStyle::new(11.0, weight).lh(16.0).features("'tnum' 1");
    col()
        .key(format!("eq-fader-{index}"))
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .child(
            text(signed_number(value))
                .font(tabular(600.0))
                .color(t.text2)
                .a11y_hidden(),
        )
        .child(slider)
        .child(
            text(label)
                .font(tabular(400.0))
                .color(t.text3)
                .a11y_hidden(),
        )
}

/// `Range` "Tiền khuếch đại": the label and value above a scrubber-style track, the ends below.
fn preamp(s: &State) -> El {
    let t = &s.theme;
    let value = s.playback.equalizer().settings.preamp;
    let frac = ((value + LIMIT_DB) / (2.0 * LIMIT_DB)) as f32;
    let set = |s: &mut State, db: f64| {
        let db = (db * 2.0).round() / 2.0;
        s.playback.equalize(|eq| eq.set_preamp(db));
    };
    let slider = super::now_playing::bar("eq-preamp", frac, true, t)
        .w_full()
        .mt(6.0)
        .role("slider")
        .label("Tiền khuếch đại")
        .range_value(value, -LIMIT_DB, LIMIT_DB)
        .range_step(0.5)
        .a11y_value(signed(value))
        .focusable(true)
        .on_step(move |s: &mut State, steps: i32, _: &mut Tx| {
            let now = s.playback.equalizer().settings.preamp;
            set(s, now + f64::from(steps) * 0.5);
        })
        .on_set_value(move |s: &mut State, v: f64, _: &mut Tx| set(s, v))
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            if d.w <= 0.0 {
                return;
            }
            let fraction = f64::from((d.x / d.w).clamp(0.0, 1.0));
            set(s, -LIMIT_DB + fraction * 2.0 * LIMIT_DB);
            if matches!(d.phase, Phase::Move) {
                tx.instant();
            }
        });
    let small = TextStyle::new(12.0, 400.0).lh(16.0);
    col()
        .key("eq-preamp-range")
        .child(
            row()
                .w_full()
                .justify_between()
                .a11y_hidden()
                .child(text("Tiền khuếch đại").font(small).color(t.text2))
                .child(
                    text(signed(value))
                        .font(small.features("'tnum' 1"))
                        .color(t.text2),
                ),
        )
        .child(slider)
        .child(
            row()
                .w_full()
                .justify_between()
                .a11y_hidden()
                .child(
                    text("\u{2212}12 dB")
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text3),
                )
                .child(
                    text("+12 dB")
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text3),
                ),
        )
}

/// "Đặt lại": flat again.
fn reset_button(t: &Theme) -> El {
    el().key("eq-reset")
        .role("button")
        .label("Đặt lại")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(44.0)
        .px(16.0)
        .radius(22.0)
        .center()
        .gap(8.0)
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(|s: &mut State| s.playback.equalize(|eq| eq.reset()))
        .child(
            canvas(Shape::new().view_box(24.0, 24.0).stroke_svg(
                "M3 12a9 9 0 1 0 9-9a9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5",
                2.0,
                LineCap::Round,
                t.text,
            ))
            .size(16.0, 16.0)
            .a11y_hidden(),
        )
        .child(text("Đặt lại").font(font::strong()).color(t.text))
}

/// Lucide's `sliders-vertical`.
fn sliders_icon(size: f32, color: Color) -> El {
    canvas(Shape::new().view_box(24.0, 24.0).stroke_svg(
        "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4",
        2.0,
        LineCap::Round,
        color,
    ))
    .size(size, size)
    .a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fader_maps_its_travel_to_twelve_decibels_each_way_in_half_steps() {
        assert_eq!(gain_at(INSET, FADER_H), LIMIT_DB);
        assert_eq!(gain_at(FADER_H - INSET, FADER_H), -LIMIT_DB);
        assert_eq!(gain_at(FADER_H / 2.0, FADER_H), 0.0);
        assert_eq!(gain_at(-50.0, FADER_H), LIMIT_DB);
        let g = gain_at(60.0, FADER_H);
        assert_eq!(g * 2.0, (g * 2.0).round());
    }

    #[test]
    fn the_curve_spans_its_box() {
        assert!(x_of(20.0).abs() < 1e-3);
        assert!((x_of(20_000.0) - CURVE_W).abs() < 1e-3);
        assert_eq!(y_of(0.0), CURVE_H / 2.0);
        assert_eq!(y_of(99.0), 0.0);
        assert_eq!(y_of(-99.0), CURVE_H);
    }
}
