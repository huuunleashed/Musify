//! The widgets of music (`apps/web/src/features/relax/MusicWidgets.tsx`): the player in five
//! looks, the cover, the sound wave, the lyrics, the queue and today's tally.

use std::f32::consts::TAU;

use rune::{
    Beat, Color, Current, Drag, Easing, El, LineCap, Phase, Sequence, Shadow, Shape, SurfaceFit,
    TextStyle, Tx, col, el, row, text,
};

use super::icons::{Glyph, glyph};
use super::{Wx, fluid, pointer, quiet, shade};
use crate::api::{Track, format_time};
use crate::app::State;
use crate::art::Size;
use crate::lyrics::Shown;
use crate::relax::lyrics_key;
use crate::settings::lyric_font::{Face, LyricFont};
use crate::settings::scheme::{Scheme, theme_for};
use crate::theme::{Theme, font, motion};
use crate::ui::{Icon, cover, favorite_button, icon, playing_bars};

// ---------------------------------------------------------------- the player's parts

/// The ink-filled round button in the middle: pause while it plays, play otherwise.
fn play_toggle(w: &Wx, t: &Theme, size: f32) -> El {
    let p = &w.s.playback;
    let playing = p.is_playing();
    let label = if playing { "Tạm dừng" } else { "Phát" };
    el().key(w.key("play"))
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .press_on_return()
        .cursor(pointer(w.s))
        .size(size, size)
        .radius(size / 2.0)
        .center()
        .fill(t.text)
        .press_scale(0.95)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(|s: &mut State| s.toggle())
        .child(icon(
            if playing { Icon::Pause } else { Icon::Play },
            size * 0.45,
            t.on_accent,
        ))
}

/// Back or forward: `size-11` and quiet.
fn skip(w: &Wx, t: &Theme, forward: bool) -> El {
    let label = if forward {
        "Bài tiếp theo"
    } else {
        "Bài trước"
    };
    el().key(w.key(if forward { "next" } else { "prev" }))
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .press_on_return()
        .cursor(pointer(w.s))
        .size(44.0, 44.0)
        .radius(22.0)
        .center()
        .hover_fill(t.hover)
        .press_scale(0.92)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| {
            if forward {
                s.next();
            } else {
                s.previous();
            }
        })
        .child(icon(
            if forward { Icon::Next } else { Icon::Previous },
            20.0,
            t.text,
        ))
}

/// The heart, the transport and the way to the full player.
fn controls(w: &Wx, t: &Theme, big: bool, track: &Track) -> El {
    row()
        .w_full()
        .gap(4.0)
        .justify_between()
        .center_y()
        .child(favorite_button(w.s, &w.key("heart"), track))
        .child(skip(w, t, false))
        .child(play_toggle(w, t, if big { 56.0 } else { 48.0 }))
        .child(skip(w, t, true))
        .child(
            el().key(w.key("expand"))
                .role("button")
                .label("Mở trình phát")
                .help("Mở trình phát")
                .focusable(true)
                .press_on_return()
                .cursor(pointer(w.s))
                .size(40.0, 40.0)
                .radius(20.0)
                .center()
                .hover_fill(t.hover)
                .on_press(|s: &mut State, tx: &mut Tx| crate::now_playing::open(s, tx))
                .child(glyph(Glyph::Maximize2, 16.0, t.text2)),
        )
}

/// How far into the track, as a thin line. The scrubber beside it is the way to seek.
fn progress(w: &Wx, t: &Theme) -> El {
    let p = &w.s.playback;
    let duration = p.duration();
    let share = if duration > 0.0 {
        (p.time() / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    el().h(4.0)
        .radius(2.0)
        .clip_rounded(2.0)
        .fill(t.press)
        .a11y_hidden()
        .child(el().h_full().w_frac(share).radius(2.0).fill(t.text))
}

/// The seek bar with the time on each side (`Scrubber`).
fn scrubber(w: &Wx, t: &Theme) -> El {
    let p = &w.s.playback;
    let duration = p.duration();
    let max = duration.max(1.0);
    let value = p.time().min(max);
    let enabled = duration > 0.0;
    let slider =
        crate::views::now_playing::bar(&w.key("scrubber"), (value / max) as f32, enabled, t)
            .w_full()
            .role("slider")
            .label("Vị trí phát")
            .range_value(value, 0.0, max)
            .range_step(1.0)
            .a11y_value(format!(
                "{} trên {}",
                format_time(value),
                format_time(duration)
            ))
            .disabled(!enabled)
            .on_step(|s: &mut State, steps: i32, _: &mut Tx| {
                let to = s.playback.time() + f64::from(steps);
                s.playback.seek(to);
            })
            .on_set_value(|s: &mut State, v: f64, _: &mut Tx| s.playback.seek(v))
            .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| {
                let duration = s.playback.duration();
                if duration <= 0.0 || d.w <= 0.0 {
                    return;
                }
                let at = f64::from((d.x / d.w).clamp(0.0, 1.0)) * duration;
                match d.phase {
                    Phase::Down => {
                        d.data = s.playback.time() as f32;
                        s.playback.scrub = Some(at);
                    }
                    Phase::Move => {
                        s.playback.scrub = Some(at);
                        tx.instant();
                    }
                    Phase::Up => {
                        s.playback.scrub = None;
                        let to = if d.cancelled() { f64::from(d.data) } else { at };
                        s.playback.seek(to);
                    }
                }
            });
    let tabular = TextStyle::new(12.0, 400.0).lh(16.0).features("'tnum' 1");
    col().w_full().gap(4.0).child(slider).child(
        row()
            .w_full()
            .justify_between()
            .a11y_hidden()
            .child(text(format_time(value)).font(tabular).color(t.text3))
            .child(
                text(if duration > 0.0 {
                    format!("-{}", format_time(duration - value))
                } else {
                    String::new()
                })
                .font(tabular)
                .color(t.text3),
            ),
    )
}

/// The title and the artist.
fn heading(t: &Theme, track: &Track, size: f32) -> El {
    col()
        .min_w(0.0)
        .child(
            text(track.title.clone())
                .font(TextStyle::new(size, 700.0).lh(size * 1.25))
                .color(t.text)
                .truncate(),
        )
        .child(
            text(track.artist.clone())
                .font(font::body())
                .color(t.text2)
                .truncate()
                .mt(2.0),
        )
}

/// The cover as a square of `size`.
fn art(w: &Wx, track: &Track, size: f32, radius: f32) -> El {
    cover(w.s, track.thumbnail.as_deref(), size, radius, Size::Tile).shadow(
        8.0,
        24.0,
        Color::BLACK.alpha(0.3),
    )
}

/// Cover, title, scrubber and every control: across or down, by the widget's shape.
fn full(w: &Wx, track: &Track) -> El {
    let t = w.t();
    let across = w.w >= w.h * 1.7;
    let side = if across {
        (w.h - 32.0).min(w.w * 0.32)
    } else {
        (w.w - 48.0).min(w.h - 210.0)
    };
    let mut body = if across {
        row().items_center()
    } else {
        col().justify_end()
    };
    body = body.w_full().h_full().padding(16.0).gap(16.0);
    if side >= 56.0 {
        body = body.child(el().self_center().child(art(w, track, side, 16.0)));
    }
    body.child(
        col()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .justify_center()
            .gap(8.0)
            .child(heading(t, track, fluid(w.w, w.h, 0.045, 0.12, 15.0, 26.0)))
            .child(scrubber(w, t))
            .child(controls(w, t, w.h > 220.0, track)),
    )
}

/// One row: a small cover, the title, play and next; a thin line for the time.
fn compact(w: &Wx, track: &Track) -> El {
    let t = w.t();
    col()
        .w_full()
        .h_full()
        .justify_center()
        .px(16.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(cover(
                    w.s,
                    track.thumbnail.as_deref(),
                    48.0,
                    12.0,
                    Size::Thumb,
                ))
                .child(
                    el().grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .child(heading(t, track, 15.0)),
                )
                .child(
                    row()
                        .center_y()
                        .child(play_toggle(w, t, 44.0))
                        .child(skip(w, t, true)),
                ),
        )
        .child(progress(w, t))
}

/// The cover fills the widget; the title and controls sit on a shade at its foot.
fn cover_look(w: &Wx, track: &Track) -> El {
    // Always light on a dark shade, whatever the scheme: the cover decides the colours.
    let dark = theme_for(Scheme::Dark, w.t().accent);
    let picture = match w.s.art.get(track.thumbnail.as_deref(), Size::Cover) {
        Some(pixels) => el()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .pixels_fit(pixels, SurfaceFit::Fill),
        None => el()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(w.t().field)
            .center()
            .child(icon(Icon::Note, 64.0, w.t().text3)),
    };
    el().w_full().h_full().child(picture).child(
        col()
            .pin(Some(0.0), None, Some(0.0), Some(0.0))
            .linear_gradient(
                0.0,
                [
                    (0.0, Color::BLACK.alpha(0.8)),
                    (0.5, Color::BLACK.alpha(0.45)),
                    (1.0, Color::TRANSPARENT),
                ],
            )
            .padding(16.0)
            .pt(56.0)
            .gap(8.0)
            .child(heading(
                &dark,
                track,
                fluid(w.w, w.h, 0.05, 0.1, 15.0, 28.0),
            ))
            .child(scrubber(w, &dark))
            .child(controls(w, &dark, false, track)),
    )
}

/// `relax-spin`: a turn in four seconds, forever.
const SPIN: &[Beat] = &[
    Beat::new(0.0).rotate(0.0),
    Beat::new(4.0).rotate(TAU).easing(Easing::LINEAR),
];

/// The record: grooves, the cover as its label and a hole for the spindle, turning while the
/// music plays; the sheen over it stays put, as light would.
fn vinyl_disc(w: &Wx, track: &Track, size: f32) -> El {
    let playing = w.s.playback.is_playing();
    let reduced = w.s.appearance.reduced;
    let r = size / 2.0;
    let label = size * 0.36;
    let mut disc = el()
        .key(w.key("disc"))
        .size(size, size)
        .radius(r)
        .clip_rounded(r)
        .center()
        .fill(rune::oklch(0.14, 0.006, 265.0))
        .shape_with(move |[w, _], _| {
            // Grooves: 1.5-point rings of two near blacks, from the label out.
            let centre = [w / 2.0, w / 2.0];
            let mut shape = Shape::new();
            let mut radius = w * 0.18 + 0.75;
            let mut dark = false;
            while radius < w / 2.0 {
                let ring: Vec<[f32; 2]> = (0..72)
                    .map(|i| {
                        let a = TAU * i as f32 / 72.0;
                        [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
                    })
                    .collect();
                shape = shape.stroke_with(
                    ring,
                    true,
                    1.5,
                    LineCap::Butt,
                    if dark {
                        rune::oklch(0.12, 0.006, 265.0)
                    } else {
                        rune::oklch(0.17, 0.006, 265.0)
                    },
                );
                dark = !dark;
                radius += 1.5;
            }
            // The dark ring round the label.
            let around: Vec<[f32; 2]> = (0..96)
                .map(|i| {
                    let a = TAU * i as f32 / 96.0;
                    let r = w * 0.25;
                    [centre[0] + r * a.cos(), centre[1] + r * a.sin()]
                })
                .collect();
            shape.stroke_with(
                around,
                true,
                (w * 0.0106).max(1.0),
                LineCap::Butt,
                rune::oklcha(0.1, 0.005, 265.0, 0.9),
            )
        })
        .child(
            el().size(label, label)
                .radius(label / 2.0)
                .clip_rounded(label / 2.0)
                .child(cover(
                    w.s,
                    track.thumbnail.as_deref(),
                    label,
                    label / 2.0,
                    Size::Thumb,
                ))
                .child(
                    // The spindle hole.
                    el().pin(
                        Some(label * 0.46),
                        Some(label * 0.46),
                        Some(label * 0.46),
                        Some(label * 0.46),
                    )
                    .radius(label * 0.04)
                    .fill(rune::oklch(0.1, 0.005, 265.0)),
                ),
        );
    if playing && !reduced {
        disc = disc.sequence(Sequence::new(SPIN).repeating().fps(15.0));
    }
    let white = |a: f32| Color::WHITE.alpha(a);
    let sheen = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(r)
        .conic_gradient(
            [0.5, 0.5],
            20.0f32.to_radians(),
            [
                (0.0, Color::TRANSPARENT),
                (0.06, Color::TRANSPARENT),
                (0.11, white(0.1)),
                (0.18, Color::TRANSPARENT),
                (0.5, Color::TRANSPARENT),
                (0.61, white(0.08)),
                (0.68, Color::TRANSPARENT),
                (1.0, Color::TRANSPARENT),
            ],
        )
        .a11y_hidden();
    el().size(size, size)
        .radius(r)
        .box_shadow(Shadow {
            y: 22.0,
            blur: 44.0,
            spread: -18.0,
            color: rune::oklcha(0.0, 0.0, 0.0, 0.7),
            ..Shadow::default()
        })
        .box_shadow(Shadow {
            spread: 1.0,
            color: white(0.06),
            ..Shadow::default()
        })
        .child(disc)
        .child(sheen)
}

/// A record turning while the music plays, the cover as its label.
fn vinyl(w: &Wx, track: &Track) -> El {
    let t = w.t();
    let across = w.w >= w.h * 1.3;
    let disc = if across {
        (w.h - 32.0).min(w.w * 0.46)
    } else {
        (w.w - 40.0).min(w.h - 190.0)
    };
    let mut body = if across {
        row().items_center()
    } else {
        col().justify_end()
    };
    body = body.w_full().h_full().padding(16.0).gap(20.0);
    if disc >= 72.0 {
        body = body.child(el().self_center().child(vinyl_disc(w, track, disc)));
    }
    body.child(
        col()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .justify_center()
            .gap(8.0)
            .child(heading(t, track, fluid(w.w, w.h, 0.045, 0.12, 15.0, 26.0)))
            .child(scrubber(w, t))
            .child(controls(w, t, false, track)),
    )
}

/// No cover: the title set large, like a poster, with the controls small beneath.
fn poster(w: &Wx, track: &Track) -> El {
    let t = w.t();
    let size = fluid(w.w, w.h, 0.085, 0.2, 20.0, 76.0);
    let small = fluid(w.w, w.h, 0.03, 0.07, 13.0, 22.0);
    col()
        .w_full()
        .h_full()
        .justify_between()
        .padding(20.0)
        .gap(12.0)
        .child(
            col()
                .min_w(0.0)
                .child(
                    text(track.title.clone())
                        .font(font::display_face(size, 800.0).lh((size * 0.95).round()))
                        .color(t.text)
                        .wrap()
                        .max_lines(3)
                        .w_full(),
                )
                .child(
                    text(track.artist.clone())
                        .font(TextStyle::new(small, 400.0).lh((small * 1.4).round()))
                        .color(t.text2)
                        .truncate()
                        .mt(8.0),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(4.0)
                .center_y()
                .child(skip(w, t, false))
                .child(play_toggle(w, t, 44.0))
                .child(skip(w, t, true))
                .child(el().grow(1.0).ml(12.0).child(progress(w, t).w_full())),
        )
}

/// The playing track with its controls, in the look the listener chose.
pub fn player(w: &Wx) -> El {
    let t = w.t();
    let Some(track) = w.s.playback.current() else {
        let favourites = &w.s.library.synced().favorites;
        let mut body = col().center().gap(12.0).child(
            text("Chưa phát bài nào.")
                .key(w.key("none"))
                .font(font::body())
                .color(t.text2),
        );
        if let Some(first) = favourites.first() {
            let _ = first;
            body = body.child(
                row()
                    .key(w.key("favourites"))
                    .role("button")
                    .label("Phát Yêu thích")
                    .focusable(true)
                    .press_on_return()
                    .cursor(pointer(w.s))
                    .h(36.0)
                    .px(16.0)
                    .gap(8.0)
                    .center_y()
                    .radius(18.0)
                    .fill(t.text)
                    .hover_brightness(0.92)
                    .on_press(|s: &mut State| {
                        let list: Vec<Track> = s
                            .library
                            .synced()
                            .favorites
                            .iter()
                            .map(crate::library::model::Saved::to_track)
                            .collect();
                        s.play_tracks(list, 0);
                    })
                    .child(icon(Icon::Play, 16.0, t.on_accent))
                    .child(
                        text("Phát Yêu thích")
                            .font(font::strong())
                            .color(t.on_accent),
                    ),
            );
        }
        return el().w_full().h_full().center().padding(16.0).child(body);
    };
    match w.item.option("look") {
        "compact" => compact(w, track),
        "cover" => cover_look(w, track),
        "vinyl" => vinyl(w, track),
        "type" => poster(w, track),
        _ => full(w, track),
    }
}

// ---------------------------------------------------------------- the cover

/// The cover, as large as the widget allows; it rests a little smaller while paused.
pub fn artwork(w: &Wx) -> El {
    let Some(track) = w.s.playback.current() else {
        return quiet(w, "Ảnh bìa sẽ hiện ở đây khi có bài đang phát.");
    };
    let side = w.w.min(w.h).max(0.0);
    let playing = w.s.playback.is_playing();
    el().w_full().h_full().center().child(
        el().key(w.key("cover"))
            .size(side, side)
            .radius(28.0)
            .box_shadow(Shadow {
                y: 25.0,
                blur: 50.0,
                spread: -12.0,
                color: Color::BLACK.alpha(0.5),
                ..Shadow::default()
            })
            .scale(if playing { 1.0 } else { 0.92 })
            .scale_motion(motion::soft())
            .a11y_hidden()
            .child(cover(
                w.s,
                track.thumbnail.as_deref(),
                side,
                28.0,
                Size::Cover,
            )),
    )
}

// ---------------------------------------------------------------- the wave

/// What is playing, drawn: soft waves in the cover's colours, silk, an orb or bars. The picture
/// is made in `relax::keep_waves`; this only shows it.
pub fn waveform(w: &Wx) -> El {
    let mut face = el()
        .key(w.key("wave"))
        .role("img")
        .label("Sóng nhạc của bài đang phát")
        .w_full()
        .h_full();
    if let Some(wave) = w.s.relax.waves.get(&w.item.id) {
        face = face.pixels_fit(&wave.pixels, SurfaceFit::Fill);
    }
    face
}

// ---------------------------------------------------------------- the lyrics

/// The typeface a lyrics widget sets its lines in: the listener's for the player, or its own.
fn face_of(w: &Wx) -> &'static Face {
    match w.item.option("font") {
        "player" => LyricFont::face(w.s.settings.lyric_font),
        key => LyricFont::parse(key).face(),
    }
}

/// Lyrics that follow the music, sized to the widget, in the player's font or its own.
pub fn lyrics(w: &Wx) -> El {
    let t = w.t();
    let Some(_track) = w.s.playback.current() else {
        return quiet(w, "Phát một bài để xem lời.");
    };
    let face = face_of(w);
    let size = fluid(w.w, w.h, 0.055, 0.09, 15.0, 30.0);
    let scroll = lyrics_key(&w.item.id);
    let r = &w.s.relax;
    let say = |words: &str| {
        text(words.to_owned())
            .font(TextStyle::new(size * 0.7, 400.0).lh(size * 0.7 * 1.5))
            .color(t.text2)
            .wrap()
            .py(24.0)
    };
    let body = match &r.lyrics.shown {
        Shown::Loading => {
            let mut bars = col().w_full().gap(16.0).pt(24.0).a11y_hidden();
            for (i, frac) in [0.8, 0.6, 0.72, 0.48, 0.66].into_iter().enumerate() {
                bars = bars.child(
                    el().key(format!("{scroll}-bar-{i}"))
                        .h(size)
                        .w_frac(frac)
                        .radius(size / 2.0)
                        .fill(t.hover),
                );
            }
            bars
        }
        Shown::Failed => row()
            .w_full()
            .gap(4.0)
            .pt(24.0)
            .child(
                text("Không tải được lời bài hát.")
                    .font(TextStyle::new(size * 0.7, 400.0).lh(size))
                    .color(t.text2),
            )
            .child(
                el().key(format!("{scroll}-retry"))
                    .role("button")
                    .label("Thử lại")
                    .focusable(true)
                    .press_on_return()
                    .cursor(pointer(w.s))
                    .on_press(|s: &mut State| {
                        if let Some(track) = s.playback.current().cloned() {
                            let api = s.api.clone();
                            s.relax.lyrics.retry(&api, &track);
                        }
                    })
                    .child(
                        text("Thử lại")
                            .font(TextStyle::new(size * 0.7, 600.0).lh(size))
                            .color(t.text)
                            .text_decoration(rune::TextDecoration::underline(0.."Thử lại".len())),
                    ),
            ),
        Shown::Instrumental => say("Bản nhạc không lời."),
        Shown::Missing => say("Chưa có lời cho bài này."),
        Shown::Plain(words) => text(words.clone())
            .font(face.plain())
            .color(t.text2)
            .wrap()
            .py(24.0),
        Shown::Synced(lines) => {
            // Padding lets the first and last lines reach the middle of the widget.
            let pad = (w.h * 0.42).round();
            let mut list = col().w_full().gap(size * 0.4).py(pad);
            for (i, line) in lines.iter().enumerate() {
                let on = r.lyric_active == Some(i);
                let at = line.time;
                let words = if line.text.is_empty() {
                    "♪".to_owned()
                } else {
                    line.text.clone()
                };
                let mut item = el()
                    .key(crate::relax::line_key(&scroll, i))
                    .role("button")
                    .label(words.clone())
                    .cursor(pointer(w.s))
                    .w_full()
                    .hover_group()
                    .on_press(move |s: &mut State| s.playback.seek(at));
                if on {
                    item = item.current(Current::True);
                }
                list = list.child(
                    item.child(
                        text(words)
                            .font(face.style(size, face.weight).lh(size * 1.375))
                            .color(if on { t.text } else { t.text3 })
                            .group_color(if on { t.text } else { t.text2 })
                            .wrap()
                            .w_full()
                            .origin(0.0, 0.5)
                            .scale(if on { 1.04 } else { 1.0 }),
                    ),
                );
            }
            list
        }
    };
    let _ = LyricFont::Display;
    col()
        .key(scroll)
        .w_full()
        .h_full()
        .px(20.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(40.0)
        .child(shade(w, body))
}

// ---------------------------------------------------------------- the queue

/// What plays next; a tap jumps there.
pub fn queue(w: &Wx) -> El {
    let t = w.t();
    let p = &w.s.playback;
    let next = p.upcoming();
    let base = p.index.map_or(0, |i| i + 1);
    let mut list = col().w_full().py(8.0);
    for (i, track) in next.iter().take(60).enumerate() {
        let index = base + i;
        list = list.child(
            row()
                .key(w.key(&format!("row-{index}-{}", track.id)))
                .role("button")
                .label(format!("{} – {}", track.title, track.artist))
                .focusable(true)
                .press_on_return()
                .cursor(pointer(w.s))
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(12.0)
                .center_y()
                .radius(12.0)
                .hover_fill(t.hover)
                .on_press(move |s: &mut State| play_index(s, index))
                .child(cover(
                    w.s,
                    track.thumbnail.as_deref(),
                    36.0,
                    8.0,
                    Size::Thumb,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .child(
                            text(track.title.clone())
                                .font(font::medium())
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(track.artist.clone())
                                .font(font::small())
                                .color(t.text2)
                                .truncate(),
                        ),
                ),
        );
    }
    let body = if next.is_empty() {
        quiet(w, "Không còn bài nào trong hàng chờ.").grow(1.0)
    } else {
        col()
            .key(w.key("list"))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .mx(-8.0)
            .mt(4.0)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(24.0)
            .child(list)
    };
    col()
        .w_full()
        .h_full()
        .px(16.0)
        .pt(16.0)
        .pb(8.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .child(
                    text("Hàng chờ")
                        .font(font::strong())
                        .color(t.text)
                        .role("heading")
                        .level(2),
                )
                .child(
                    text(format!("{} bài", next.len()))
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(t.text2),
                ),
        )
        .child(body)
}

/// Plays the queue's `index`, and asks for its cover.
fn play_index(s: &mut State, index: usize) {
    let api = s.api.clone();
    s.playback.play_at(&api, index);
    if let Some(t) = s.playback.current().cloned() {
        s.art.want(&api, t.thumbnail.as_deref(), Size::Cover);
        s.art.want(&api, t.thumbnail.as_deref(), Size::Thumb);
    }
}

// ---------------------------------------------------------------- today

/// Today so far, from the play log on this computer.
pub fn today(w: &Wx) -> El {
    let t = w.t();
    let today = &w.s.relax.today;
    let busiest = today.hours.iter().copied().max().unwrap_or(0).max(1);
    let size = fluid(w.w, w.h, 0.2, 0.22, 28.0, 64.0);
    let mut line = format!("{} lượt nghe", today.plays);
    if let Some(artist) = &today.artist {
        line.push_str(&format!(" · nhiều nhất: {artist}"));
    }
    let mut body = col().w_full().h_full().padding(16.0).child(
        row()
            .center_y()
            .gap(8.0)
            .child(
                text("Hôm nay")
                    .font(font::strong())
                    .color(t.text)
                    .role("heading")
                    .level(2),
            )
            .child(if w.s.playback.current().is_some() {
                playing_bars(w.s.playback.is_playing(), t)
            } else {
                el()
            }),
    );
    body = body
        .child(el().grow(1.0))
        .child(
            row()
                .items_end()
                .child(shade(
                    w,
                    text(today.minutes.to_string())
                        .font(font::display_face(size, 800.0).lh(size))
                        .color(t.text),
                ))
                .child(
                    text("phút")
                        .font(TextStyle::new(16.0, 600.0).lh(24.0))
                        .color(t.text2)
                        .ml(4.0),
                ),
        )
        .child(shade(
            w,
            text(line)
                .font(font::body())
                .color(t.text2)
                .truncate()
                .mt(4.0),
        ));
    if w.h >= 190.0 {
        let mut hours = row()
            .w_full()
            .h(40.0)
            .gap(2.0)
            .items_end()
            .mt(12.0)
            .a11y_hidden();
        for (hour, count) in today.hours.iter().enumerate() {
            let share = (*count as f32 / busiest as f32).clamp(0.0, 1.0);
            hours = hours.child(
                el().key(w.key(&format!("hour-{hour}")))
                    .grow(1.0)
                    .h_frac(share.max(0.06))
                    .radius(2.0)
                    .fill(t.accent)
                    .opacity(if *count > 0 { 0.9 } else { 0.18 }),
            );
        }
        body = body.child(hours);
    }
    body
}
