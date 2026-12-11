//! The widgets of time (`apps/web/src/features/relax/TimeWidgets.tsx`): clocks in six faces and
//! any zone, a month with its lunar days, a scratch pad, a focus timer and a breathing guide.

use std::f32::consts::{PI, TAU};

use rune::{
    Beat, Color, Easing, El, Gradient, LineCap, Sequence, Shadow, Shape, TextStyle, Tx, col, el,
    row, text, text_input,
};

use super::icons::{Glyph, glyph};
use super::{Wx, capitalise, fluid, pointer, shade};
use crate::app::State;
use crate::relax::calendar::{self, WEEKDAYS};
use crate::relax::clock::{self, Wall};
use crate::relax::clock_words::spoken_time;
use crate::relax::layout::ZONES;
use crate::relax::lunar::{self, short_lunar, to_lunar};
use crate::relax::rhythm::{
    self, BreathPattern, FocusPhase, breath_at, focus_lengths, pause_focus, remaining, skip_focus,
    start_focus,
};
use crate::theme::{Theme, font, motion};
use crate::ui::{Icon, icon};

fn pad(n: u32) -> String {
    format!("{n:02}")
}

/// The font the big figures are set in: display, tabular, `leading-none`.
fn figures(size: f32, weight: f32) -> TextStyle {
    font::display_face(size, weight)
        .features("'tnum' 1")
        .lh(size)
}

// ---------------------------------------------------------------- the clock

/// The time and date where the listener is, or anywhere they choose; and the lunar date.
pub fn clock(w: &Wx) -> El {
    let t = w.t();
    let item = w.item;
    let zone = item.option("zone");
    let face = item.option("face");
    let at = clock::wall_for(zone, clock::unix_now());
    let city = (zone != "local")
        .then(|| ZONES.iter().find(|c| c.value == zone).map(|c| c.label))
        .flatten();
    let date = clock::date_line(&at);
    // The lunar calendar is Vietnam's; it means nothing beside a clock for Tokyo.
    let lunar = (zone == "local" || zone == "Asia/Ho_Chi_Minh")
        .then(|| to_lunar(i64::from(at.day), i64::from(at.month), i64::from(at.year)));
    let label = format!(
        "{} giờ {} phút{}, {}",
        pad(at.hour),
        pad(at.minute),
        city.map(|c| format!(" ở {c}")).unwrap_or_default(),
        date
    );
    let mut lines: Vec<String> = Vec::new();
    lines.extend(city.map(str::to_owned));
    lines.push(date.clone());
    lines.extend(lunar.map(|l| format!("{} âm lịch", short_lunar(l))));
    let timer = |content: El| {
        el().key(w.key("timer"))
            .role("timer")
            .label(label.clone())
            .w_full()
            .h_full()
            .padding(12.0)
            .child(content)
    };
    let details = |centre: bool| {
        let mut c = col().min_w(0.0).shrink();
        for line in &lines {
            let mut line = text(capitalise(line))
                .font(font::body())
                .color(t.text2)
                .truncate();
            if centre {
                line = line.align(rune::Align::Center);
            }
            c = c.child(shade(w, line));
        }
        c
    };

    match face {
        "analog" | "rings" => {
            let room_for_text = w.h > w.w * 0.8 + 40.0 || w.w > w.h * 1.6;
            let across = w.w > w.h * 1.6;
            let room = if room_for_text && !across { 56.0 } else { 24.0 };
            let size = 40.0f32.max((w.w - 24.0).min(w.h - room));
            let size = if across { size.min(w.h - 24.0) } else { size };
            let face = if face == "rings" {
                rings_face(w, &at, size)
            } else {
                analog_face(t, &at, size)
            };
            let mut body = if across { row() } else { col() };
            body = body.w_full().h_full().center().gap(16.0).child(face);
            if room_for_text {
                body = body.child(details(!across));
            }
            timer(body)
        }
        "stacked" => {
            let each = 20.0f32.max((w.h * 0.44).min(w.w * 0.4));
            let beside = w.w > each * 2.4;
            let [art_1, art_2] = art_pair(w);
            let hours = shade(
                w,
                text(pad(at.hour))
                    .font(figures_tight(each, 800.0))
                    .color(t.text),
            );
            // The minutes in the cover's colours: `.relax-art-text`.
            let minutes = shade(
                w,
                text(pad(at.minute))
                    .font(figures_tight(each, 800.0))
                    .color(t.text)
                    .text_gradient(Gradient::linear_deg(
                        120.0,
                        [(0.0, art_1), (0.5, t.accent), (1.0, art_2)],
                    )),
            );
            let mut body = row()
                .w_full()
                .h_full()
                .center()
                .gap(w.w * 0.06)
                .child(col().child(hours).child(minutes));
            if beside {
                body = body.child(details(false));
            }
            timer(body)
        }
        "words" => {
            let spoken = spoken_time(at.hour, at.minute);
            let size = fluid(w.w, w.h, 0.075, 0.2, 16.0, 72.0);
            let part = if spoken.part == "đêm" {
                "ban đêm".to_owned()
            } else {
                format!("buổi {}", spoken.part)
            };
            let mut sub = vec![part];
            sub.extend(city.map(str::to_owned));
            sub.push(date);
            let small = (size * 0.32).clamp(12.0, 20.0);
            timer(
                col()
                    .w_full()
                    .h_full()
                    .justify_center()
                    .px(8.0)
                    .child(shade(
                        w,
                        text(capitalise(&spoken.words))
                            .font(font::display_face(size, 700.0).lh((size * 1.02).round()))
                            .color(t.text)
                            .wrap()
                            .max_lines(3)
                            .w_full(),
                    ))
                    .child(shade(
                        w,
                        text(capitalise(&sub.join(" · ")))
                            .font(TextStyle::new(small, 400.0).lh((small * 1.4).round()))
                            .color(t.text2)
                            .truncate()
                            .mt(8.0),
                    )),
            )
        }
        _ => {
            let thin = face == "thin";
            let time = if thin {
                fluid(w.w, w.h, 0.3, 0.56, 24.0, 240.0)
            } else {
                fluid(w.w, w.h, 0.27, 0.48, 22.0, 220.0)
            };
            let small = (time * if thin { 0.12 } else { 0.16 }).clamp(12.0, 22.0);
            let seconds = !thin && w.w > time * 3.4;
            let weight = if thin { 200.0 } else { 800.0 };
            let style = figures_tight(time, weight);
            let mut line = row().items_start();
            line = line.child(shade(w, text(pad(at.hour)).font(style).color(t.text)));
            let colon = shade(w, text(":").font(style).color(t.text));
            // The thin clock's colon breathes, slowly (`relax-colon`).
            line = line.child(if thin && !w.s.appearance.reduced {
                colon.sequence(Sequence::new(COLON).repeating().fps(6.0))
            } else {
                colon
            });
            line = line.child(shade(w, text(pad(at.minute)).font(style).color(t.text)));
            if seconds {
                line = line.child(
                    shade(
                        w,
                        text(pad(at.second))
                            .font(figures_tight(time * 0.3, weight))
                            .color(t.text2),
                    )
                    .ml(4.0),
                );
            }
            let mut body = col().w_full().h_full().center().child(line);
            if w.h > time + small * 1.6 + 20.0 {
                body = body.child(shade(
                    w,
                    text(capitalise(&lines.join(" · ")))
                        .font(TextStyle::new(small, 400.0).lh((small * 1.4).round()))
                        .color(t.text2)
                        .truncate()
                        .mt(if thin { 12.0 } else { 4.0 }),
                ));
            }
            timer(body)
        }
    }
}

/// Display figures with the web's `tracking-tighter` and `leading-[0.84]` for the stacked face,
/// or `tracking-tight` and `leading-none` otherwise: the digits sit close.
fn figures_tight(size: f32, weight: f32) -> TextStyle {
    figures(size, weight)
}

/// `relax-colon`: opacity 1 to 0.25 and back over four seconds, eased.
const COLON: &[Beat] = &[
    Beat::new(0.0).opacity(1.0),
    Beat::new(2.0)
        .opacity(0.25)
        .easing(Easing::cubic(0.42, 0.0, 0.58, 1.0)),
    Beat::new(4.0)
        .opacity(1.0)
        .easing(Easing::cubic(0.42, 0.0, 0.58, 1.0)),
];

/// The cover's first and second lights (`--art-1`, `--art-2`).
fn art_pair(w: &Wx) -> [Color; 2] {
    let [a, b, ..] = w.s.appearance.art_lights();
    [a, b]
}

/// A circle of `n` points about (`x`, `y`), in the picture's own units.
fn circle(x: f32, y: f32, r: f32, n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| {
            let a = TAU * i as f32 / n as f32;
            [x + r * a.cos(), y + r * a.sin()]
        })
        .collect()
}

/// An arc of `share` of a turn from twelve o'clock, clockwise.
fn arc(x: f32, y: f32, r: f32, share: f32) -> Vec<[f32; 2]> {
    let n = ((share * 120.0).ceil() as usize).max(2);
    (0..=n)
        .map(|i| {
            let a = -PI / 2.0 + TAU * share * i as f32 / n as f32;
            [x + r * a.cos(), y + r * a.sin()]
        })
        .collect()
}

/// The clock with hands (`AnalogFace`): a disc, twelve ticks, hour and minute hands, a second
/// hand in the accent.
fn analog_face(t: &Theme, at: &Wall, size: f32) -> El {
    let t = *t;
    let (hour, minute, second) = (at.hour as f32, at.minute as f32, at.second as f32);
    el().key("rx-analog")
        .size(size, size)
        .a11y_hidden()
        .shape_with(move |[w, _], _| {
            let k = w / 100.0;
            let at = |p: [f32; 2]| [p[0] * k, p[1] * k];
            let mut shape = Shape::new()
                .fill(
                    circle(50.0, 50.0, 48.0, 96)
                        .into_iter()
                        .map(at)
                        .collect::<Vec<_>>(),
                    t.hover,
                )
                .stroke_with(
                    circle(50.0, 50.0, 48.0, 96)
                        .into_iter()
                        .map(at)
                        .collect::<Vec<_>>(),
                    true,
                    0.6 * k,
                    LineCap::Round,
                    t.text3,
                );
            let spoke = |angle: f32, from: f32, to: f32| {
                let (s, c) = (angle.to_radians().sin(), angle.to_radians().cos());
                [
                    at([50.0 + from * s, 50.0 - from * c]),
                    at([50.0 + to * s, 50.0 - to * c]),
                ]
            };
            for i in 0..12 {
                let major = i % 3 == 0;
                let [a, b] = spoke(i as f32 * 30.0, if major { 44.0 } else { 42.5 }, 39.0);
                shape = shape.line(
                    a,
                    b,
                    if major { 2.2 } else { 1.2 } * k,
                    LineCap::Round,
                    t.text2,
                );
            }
            let hand = |shape: Shape, angle: f32, length: f32, width: f32, colour: Color| {
                let [a, b] = spoke(angle, 0.0, length);
                shape.line(a, b, width * k, LineCap::Round, colour)
            };
            shape = hand(
                shape,
                (hour % 12.0) * 30.0 + minute * 0.5,
                24.0,
                3.6,
                t.text,
            );
            shape = hand(shape, minute * 6.0 + second * 0.1, 35.0, 2.4, t.text);
            shape = hand(shape, second * 6.0, 38.0, 1.0, t.accent);
            shape.fill(
                circle(50.0, 50.0, 2.4, 16)
                    .into_iter()
                    .map(at)
                    .collect::<Vec<_>>(),
                t.accent,
            )
        })
}

/// Three rings filling as the hour, the minute and the second go by, the time in the middle
/// (`RingsFace`).
fn rings_face(w: &Wx, at: &Wall, size: f32) -> El {
    let t = *w.t();
    let [art_1, art_2] = art_pair(w);
    let share = [
        (
            ((at.hour % 12) as f32 + at.minute as f32 / 60.0) / 12.0,
            45.0,
            t.accent,
        ),
        (
            (at.minute as f32 + at.second as f32 / 60.0) / 60.0,
            36.0,
            art_1,
        ),
        (at.second as f32 / 60.0, 27.0, art_2),
    ];
    el().key("rx-rings")
        .size(size, size)
        .center()
        .a11y_hidden()
        .shape_with(move |[w, _], _| {
            let k = w / 100.0;
            let mut shape = Shape::new();
            for (share, radius, colour) in share {
                let scaled = |points: Vec<[f32; 2]>| -> Vec<[f32; 2]> {
                    points.into_iter().map(|p| [p[0] * k, p[1] * k]).collect()
                };
                shape = shape.stroke_with(
                    scaled(circle(50.0, 50.0, radius, 96)),
                    true,
                    6.0 * k,
                    LineCap::Butt,
                    t.press,
                );
                shape = shape.stroke_with(
                    scaled(arc(50.0, 50.0, radius, share.max(0.004))),
                    false,
                    6.0 * k,
                    LineCap::Round,
                    colour,
                );
            }
            shape
        })
        .child(shade(
            w,
            text(format!("{}:{}", pad(at.hour), pad(at.minute)))
                .font(figures(size * 0.13, 800.0))
                .color(t.text),
        ))
}

// ---------------------------------------------------------------- the calendar

/// A month of days, Monday first, with the lunar date under each when there is room.
pub fn calendar(w: &Wx) -> El {
    let t = w.t();
    let id = w.item.id.clone();
    let today = clock::wall_here();
    let shift = w.s.relax.calendar_shift(&id);
    let (year, month) = calendar::shifted(today.year, today.month, shift);
    let days = calendar::month_days(year, month);
    let show_lunar = w.h >= 300.0 && w.w >= 260.0;
    let today_lunar = to_lunar(
        i64::from(today.day),
        i64::from(today.month),
        i64::from(today.year),
    );
    let show_footer = w.h >= 340.0;
    let cell = ((w.w - 24.0) / 7.0).min((w.h - if show_footer { 104.0 } else { 76.0 }) / 6.0);
    let number = (cell * 0.36).clamp(11.0, 18.0);
    let title = if w.w < 230.0 {
        format!("Tháng {month}")
    } else {
        clock_month_title(month, year)
    };
    let step = |key: &str, label: &str, which: Glyph, by: i32, id: String| {
        el().key(w.key(key))
            .role("button")
            .label(label.to_owned())
            .help(label.to_owned())
            .focusable(true)
            .press_on_return()
            .cursor(pointer(w.s))
            .size(32.0, 32.0)
            .radius(16.0)
            .center()
            .hover_fill(t.hover)
            .on_press(move |s: &mut State| s.relax.shift_calendar(&id, Some(by)))
            .child(glyph(which, 16.0, t.text2))
    };
    let home_id = id.clone();
    let head = row()
        .w_full()
        .gap(4.0)
        .center_y()
        .child(
            row()
                .key(w.key("title"))
                .role("button")
                .label("Về tháng này")
                .help("Về tháng này")
                .focusable(true)
                .press_on_return()
                .cursor(pointer(w.s))
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .px(8.0)
                .py(4.0)
                .radius(14.0)
                .hover_fill(t.hover)
                .on_press(move |s: &mut State| s.relax.shift_calendar(&home_id, None))
                .child(
                    text(capitalise(&title))
                        .font(font::strong())
                        .color(t.text)
                        .truncate(),
                ),
        )
        .child(step(
            "prev",
            "Tháng trước",
            Glyph::ChevronLeft,
            -1,
            id.clone(),
        ))
        .child(step("next", "Tháng sau", Glyph::ChevronRight, 1, id));
    let mut weekdays = row().w_full();
    for day in WEEKDAYS {
        weekdays = weekdays.child(
            el().grow(1.0).center().pb(4.0).child(
                text(day)
                    .font(TextStyle::new(11.0, 600.0).lh(16.0))
                    .color(t.text3),
            ),
        );
    }
    let mut weeks = col().w_full().grow(1.0).min_h(0.0);
    for week in 0..6 {
        let mut line = row().w_full().grow(1.0).min_h(0.0);
        for day in &days[week * 7..week * 7 + 7] {
            let in_month = day.month == month;
            let is_today = (day.year, day.month, day.day) == (today.year, today.month, today.day);
            let ink = if is_today {
                t.on_accent
            } else if in_month {
                t.text
            } else {
                t.text3
            };
            let mut disc = col()
                .size(cell * 0.86, cell * 0.86)
                .radius(cell * 0.43)
                .center()
                .child(
                    text(day.day.to_string())
                        .font(
                            TextStyle::new(number, if is_today { 700.0 } else { 400.0 }).lh(number),
                        )
                        .color(ink),
                );
            if is_today {
                disc = disc.fill(t.accent);
            }
            if show_lunar {
                let first = day.lunar.day == 1;
                disc = disc.child(
                    text(if first {
                        format!("{}/{}", day.lunar.day, day.lunar.month)
                    } else {
                        day.lunar.day.to_string()
                    })
                    .font(TextStyle::new(10.0, 400.0).lh(10.0))
                    .color(if is_today {
                        t.on_accent
                    } else if first {
                        t.accent
                    } else {
                        t.text3
                    })
                    .mt(2.0),
                );
            }
            line = line.child(el().grow(1.0).center().child(disc));
        }
        weeks = weeks.child(line);
    }
    let mut body = col()
        .key(w.key("month"))
        .w_full()
        .h_full()
        .padding(12.0)
        .child(head)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .mt(4.0)
                .child(weekdays)
                .child(weeks),
        );
    if show_footer {
        body = body.child(
            text(format!(
                "Âm lịch: ngày {} tháng {}{}, năm {}",
                today_lunar.day,
                today_lunar.month,
                if today_lunar.leap { " nhuận" } else { "" },
                lunar::year_name(today_lunar.year)
            ))
            .font(font::small())
            .color(t.text2)
            .truncate()
            .px(4.0)
            .mt(8.0),
        );
    }
    body
}

fn clock_month_title(month: u32, year: i32) -> String {
    clock::month_title(month, year)
}

// ---------------------------------------------------------------- the notes

/// A scratch pad. Memory only: the hint under it says so.
pub fn notes(w: &Wx) -> El {
    // Made with the widget (`relax::keep_notes`): the field edits what the state holds.
    let fresh = rune::TextEdit::default();
    let edit = w.s.relax.notes.get(&w.item.id).unwrap_or(&fresh);
    notes_body(w, edit, w.item.id.clone())
}

fn notes_body(w: &Wx, edit: &rune::TextEdit, id: String) -> El {
    let t = w.t();
    col()
        .w_full()
        .h_full()
        .px(16.0)
        .pt(16.0)
        .pb(12.0)
        .child(
            text_input(edit, TextStyle::new(16.0, 400.0).lh(26.0))
                .return_inserts_newline(true)
                .key(w.key("note"))
                .label("Ghi chú, không được lưu lại")
                .placeholder("Ghi vài dòng…", t.text3)
                .color(t.text)
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .on_edit(move |s: &mut State| s.relax.note(&id)),
        )
        .child(
            text("Không lưu lại: đóng ứng dụng là mất.")
                .font(TextStyle::new(11.0, 400.0).lh(16.0))
                .color(t.text3)
                .wrap()
                .w_full()
                .mt(4.0),
        )
}

// ---------------------------------------------------------------- the focus timer

/// `mm:ss`, rounded up as the web counts down.
fn clock_left(ms: i64) -> String {
    let seconds = (ms.max(0) as f64 / 1000.0).ceil() as i64;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

/// Work, then rest, then work again: a Pomodoro timer.
pub fn focus(w: &Wx) -> El {
    let t = w.t();
    let id = w.item.id.clone();
    let choice = w.item.option("length");
    let lengths = focus_lengths(choice);
    let state = w.s.relax.timer(&id, choice);
    let now = clock::unix_millis();
    let left = remaining(&state, now);
    let total = lengths.of(state.phase).max(1);
    let progress = (1.0 - left as f32 / total as f32).clamp(0.0, 1.0);
    let running = state.ends_at.is_some();
    let compact = w.h < 170.0 || w.w < 150.0;
    let phase = if state.phase == FocusPhase::Work {
        "Tập trung"
    } else {
        "Nghỉ ngơi"
    };
    let ring = 60.0f32.max((w.w - 32.0).min(w.h - 84.0));
    let label = format!("{phase}, còn {}", clock_left(left));

    let toggle_id = id.clone();
    let skip_id = id.clone();
    let reset_id = id.clone();
    let toggle = el()
        .key(w.key("toggle"))
        .role("button")
        .label(if running {
            "Tạm dừng"
        } else {
            "Bắt đầu"
        })
        .help(if running {
            "Tạm dừng"
        } else {
            "Bắt đầu"
        })
        .focusable(true)
        .press_on_return()
        .cursor(pointer(w.s))
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .fill(t.text)
        .press_scale(0.92)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| {
            let choice = s
                .relax
                .layout
                .iter()
                .find(|i| i.id == toggle_id)
                .map_or("25", |i| i.option("length"));
            let state = s.relax.timer(&toggle_id, choice);
            let now = clock::unix_millis();
            let next = if state.ends_at.is_some() {
                pause_focus(state, now)
            } else {
                start_focus(state, now)
            };
            s.relax.set_timer(&toggle_id, next);
        })
        .child(icon(
            if running { Icon::Pause } else { Icon::Play },
            16.0,
            t.on_accent,
        ));
    let ghost = |key: &str, label: &str, child: El| {
        el().key(w.key(key))
            .role("button")
            .label(label.to_owned())
            .help(label.to_owned())
            .focusable(true)
            .press_on_return()
            .cursor(pointer(w.s))
            .size(40.0, 40.0)
            .radius(20.0)
            .center()
            .hover_fill(t.hover)
            .child(child)
    };
    let buttons = row()
        .gap(6.0)
        .center()
        .child(toggle)
        .child(
            ghost(
                "skip",
                if state.phase == FocusPhase::Work {
                    "Chuyển sang nghỉ"
                } else {
                    "Chuyển sang tập trung"
                },
                icon(Icon::Next, 16.0, t.text2),
            )
            .on_press(move |s: &mut State| {
                let choice = s
                    .relax
                    .layout
                    .iter()
                    .find(|i| i.id == skip_id)
                    .map_or("25", |i| i.option("length"));
                let state = s.relax.timer(&skip_id, choice);
                let next = skip_focus(state, focus_lengths(choice), clock::unix_millis());
                s.relax.set_timer(&skip_id, next);
            }),
        )
        .child(
            ghost("reset", "Đặt lại", glyph(Glyph::RotateCcw, 16.0, t.text2)).on_press(
                move |s: &mut State| {
                    let choice = s
                        .relax
                        .layout
                        .iter()
                        .find(|i| i.id == reset_id)
                        .map_or("25", |i| i.option("length"));
                    s.relax
                        .set_timer(&reset_id, rhythm::fresh_focus(focus_lengths(choice)));
                },
            ),
        );
    if compact {
        return col()
            .w_full()
            .h_full()
            .center()
            .gap(8.0)
            .padding(12.0)
            .child(
                text(format!("{phase} · {} phiên", state.done))
                    .font(TextStyle::new(12.0, 600.0).lh(16.0))
                    .color(t.text2),
            )
            .child(
                text(clock_left(left))
                    .key(w.key("clock"))
                    .role("timer")
                    .label(label)
                    .font(figures(30.0, 800.0))
                    .color(t.text),
            )
            .child(buttons);
    }
    let accent = if state.phase == FocusPhase::Work {
        t.accent
    } else {
        t.text2
    };
    let theme = *t;
    let dial = el()
        .size(ring, ring)
        .shape_with(move |[size, _], _| {
            let k = size / 100.0;
            let scaled = |points: Vec<[f32; 2]>| -> Vec<[f32; 2]> {
                points.into_iter().map(|p| [p[0] * k, p[1] * k]).collect()
            };
            let mut shape = Shape::new().stroke_with(
                scaled(circle(50.0, 50.0, 44.0, 96)),
                true,
                5.0 * k,
                LineCap::Butt,
                theme.hover,
            );
            if progress > 0.0 {
                shape = shape.stroke_with(
                    scaled(arc(50.0, 50.0, 44.0, progress)),
                    false,
                    5.0 * k,
                    LineCap::Round,
                    accent,
                );
            }
            shape
        })
        .child(
            col()
                .key(w.key("clock"))
                .role("timer")
                .label(label)
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .child(
                    text(phase)
                        .font(TextStyle::new(12.0, 600.0).lh(16.0))
                        .color(t.text2),
                )
                .child(
                    text(clock_left(left))
                        .font(figures(ring * 0.2, 800.0).lh(ring * 0.2 * 1.25))
                        .color(t.text),
                )
                .child(
                    text(format!("{} phiên xong", state.done))
                        .font(TextStyle::new(12.0, 400.0).lh(16.0))
                        .color(t.text3),
                ),
        );
    col()
        .w_full()
        .h_full()
        .center()
        .gap(12.0)
        .padding(16.0)
        .child(dial)
        .child(buttons)
}

// ---------------------------------------------------------------- the breathing guide

/// The circle's scale along one round of each pattern: small to full on the in-breath, held,
/// out and held, the steps eased as the web eases them (`0.5 − cos(πt) / 2`).
const SINE: Easing = Easing::cubic(0.37, 0.0, 0.63, 1.0);
const CALM: &[Beat] = &[
    Beat::new(0.0).scale(0.55),
    Beat::new(4.0).scale(1.0).easing(SINE),
    Beat::new(10.0).scale(0.55).easing(SINE),
];
const BOX: &[Beat] = &[
    Beat::new(0.0).scale(0.55),
    Beat::new(4.0).scale(1.0).easing(SINE),
    Beat::new(8.0).scale(1.0).easing(Easing::LINEAR),
    Beat::new(12.0).scale(0.55).easing(SINE),
    Beat::new(16.0).scale(0.55).easing(Easing::LINEAR),
];
const SLEEP: &[Beat] = &[
    Beat::new(0.0).scale(0.55),
    Beat::new(4.0).scale(1.0).easing(SINE),
    Beat::new(11.0).scale(1.0).easing(Easing::LINEAR),
    Beat::new(19.0).scale(0.55).easing(SINE),
];

fn beats(pattern: BreathPattern) -> &'static [Beat] {
    match pattern {
        BreathPattern::Calm => CALM,
        BreathPattern::Box => BOX,
        BreathPattern::Sleep => SLEEP,
    }
}

/// A circle that grows as you breathe in and shrinks as you breathe out, with the step and a
/// countdown in words. With motion reduced the circle holds still and the words lead.
pub fn breathe(w: &Wx) -> El {
    let t = w.t();
    let id = w.item.id.clone();
    let pattern = BreathPattern::from_key(w.item.option("pattern"));
    let breather = w.s.relax.breather(&id);
    let paused = breather.is_some_and(|b| b.paused);
    let round = breather.map_or(0, |b| b.round);
    let (word, count) = breather.and_then(|b| b.moment).unwrap_or_else(|| {
        let m = breath_at(pattern, 0.0);
        (m.label, m.left)
    });
    let reduced = w.s.appearance.reduced;
    let size = 64.0f32.max(w.w.min(w.h) - 32.0);
    let [art_1, art_2] = art_pair(w);
    let steps = pattern.pace();
    let toggle_id = id.clone();
    let mut circle = el()
        .key(format!(
            "rx-{id}-circle-{}-{round}",
            w.item.option("pattern")
        ))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(size / 2.0)
        .radial_gradient(
            [0.35, 0.30],
            size * 0.955,
            [
                (0.0, art_1.mix(Color::WHITE, 0.25)),
                (0.72, art_2.alpha(0.7)),
                (1.0, art_2.alpha(0.7)),
            ],
        )
        .box_shadow(Shadow {
            blur: 70.0,
            color: art_1.alpha(0.45),
            ..Shadow::default()
        })
        .opacity(0.85)
        .a11y_hidden();
    circle = if reduced {
        circle.scale(0.8)
    } else if paused {
        // Held where the breath was: the pose a pause froze.
        let fill = breather.map_or(0.0, |b| b.held);
        circle.scale(0.55 + fill * 0.45)
    } else {
        circle.sequence(Sequence::new(beats(pattern)).repeating().fps(15.0))
    };
    let label = if paused {
        format!("Tiếp tục hít thở theo nhịp {steps}")
    } else {
        format!("Tạm dừng hướng dẫn hít thở, nhịp {steps}")
    };
    let mut words = col().center().child(shade(
        w,
        text(if paused { "Tạm dừng" } else { word })
            .font(TextStyle::new((size * 0.09).max(14.0), 600.0).lh((size * 0.09).max(14.0) * 1.5))
            .color(t.text),
    ));
    if !paused {
        words = words.child(shade(
            w,
            text(count.to_string())
                .font(
                    TextStyle::new((size * 0.07).max(12.0), 400.0)
                        .lh((size * 0.07).max(12.0) * 1.5)
                        .features("'tnum' 1"),
                )
                .color(t.text2),
        ));
    }
    el().w_full().h_full().center().child(
        el().key(w.key("guide"))
            .role("button")
            .label(label.clone())
            .help(label)
            .focusable(true)
            .press_on_return()
            .cursor(pointer(w.s))
            .size(size, size)
            .radius(size / 2.0)
            .center()
            .on_press(move |s: &mut State, tx: &mut Tx| {
                let _ = tx;
                let pattern = s
                    .relax
                    .layout
                    .iter()
                    .find(|i| i.id == toggle_id)
                    .map_or(BreathPattern::Calm, |i| {
                        BreathPattern::from_key(i.option("pattern"))
                    });
                s.relax
                    .toggle_breather(&toggle_id, pattern, s.relax.frame_clock());
            })
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radius(size / 2.0)
                    .border(1.0, t.text3.alpha(0.4))
                    .a11y_hidden(),
            )
            .child(circle)
            .child(words),
    )
}
