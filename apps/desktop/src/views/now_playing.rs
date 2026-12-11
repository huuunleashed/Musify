//! Trình phát đầy đủ (`apps/web/src/player/NowPlaying.tsx`, `Scrubber.tsx`, `Lyrics.tsx`,
//! `SleepButton.tsx`): an opaque sheet that slides up over the whole window, lit from behind by
//! the artwork's colours. On the left the artwork, the title, the scrubber, the transport and
//! the volume; on the right the lyrics or the queue. The web's wide-screen (`lg`) layout, which
//! every size of this window uses.

use std::f32::consts::TAU;
use std::time::Instant;

use rune::{
    Beat, Color, Cursor, Drag, Edge, El, HasPopup, LineCap, Phase, ScrollSnapAlign, ScrollSnapType,
    ScrollSource, ScrollSpec, Sequence, Shadow, Shape, Spring, SurfaceFit, TextStyle, Transition,
    Tx, canvas, col, el, row, text,
};

use super::{glass_panel, glass_panel_with};
use crate::api::{Track, format_time};
use crate::app::State;
use crate::art::Size;
use crate::glass::{Optics, Variant, mark};
use crate::lyrics::Shown;
use crate::now_playing::{self as np, Panel, QueueDrag};
use crate::player::{Repeat, Sharing};
use crate::sleep::{self, Sleep};
use crate::theme::{Theme, font, motion};
use crate::ui::{Icon, cover, icon};

/// `stiffness 300, damping 34`: the sheet rising and falling.
fn sheet_spring() -> Spring {
    Spring::from_stiffness_damping(300.0, 34.0, 1.0)
}
/// `stiffness 260, damping 22`: the artwork breathing with playback.
fn art_spring() -> Spring {
    Spring::from_stiffness_damping(260.0, 22.0, 1.0)
}

/// One row of the queue (`py-1.5` around a 2.75rem cover).
const ROW_H: f32 = 56.0;
/// How many played and waiting tracks the queue shows (`QUEUE_HISTORY`, `QUEUE_PREVIEW`).
const QUEUE_HISTORY: usize = 50;
const QUEUE_PREVIEW: usize = 50;

pub fn now_playing(s: &State, size: (f32, f32)) -> El {
    let np = &s.now_playing;
    let Some(track) = s.playback.current().filter(|_| np.open) else {
        return el().key("np-none");
    };
    let t = &s.theme;
    let (w, h) = size;
    // `max-w-[120rem]` around `px-12`, centred.
    let side = 48.0 + ((w - 1920.0) / 2.0).max(0.0);
    let content = row()
        .key("np-content")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .pt(20.0)
        .pb(40.0)
        .px(side)
        .gap(64.0)
        .child(controls(s, track, w))
        .child(panel(s, h));
    let sheet = el()
        .key("now-playing")
        .role("dialog")
        .label("Đang phát")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(t.bg)
        .clip_rounded(0.0)
        .modal(false, np::close)
        .on_layout_tx(|s: &mut State, [_, _, w, h], tx: &mut Tx| {
            s.now_playing.backdrop.size = (w, h);
            tx.live_only();
        })
        // Transform only, as on the web: fading would cut the glass off from its backdrop.
        .transition(Transition::move_edge(Edge::Bottom).fade_last(0.01))
        .transition_motion(sheet_spring(), sheet_spring())
        .child(backdrop(s))
        // The sheet covers the titlebar: its top band still moves the window.
        .child(
            el().key("np-drag-band")
                .pin(Some(0.0), Some(0.0), Some(0.0), None)
                .h(super::TITLEBAR)
                .window_drag(),
        )
        .child(content)
        // Over the sheet a toast has to be the sheet's own (`views::view` leaves it out then).
        .children(super::toast::toast(s));
    // The equalizer's dialog is drawn over the whole window (`views::view`): settings opens it
    // too.
    sheet
}

/// The artwork's colours, and the grain over them (`PlayerBackdrop`).
fn backdrop(s: &State) -> El {
    el().key("np-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden()
        .child(
            el().w_full()
                .h_full()
                .pixels_fit(&s.now_playing.backdrop.pixels, SurfaceFit::Fill),
        )
        .child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .pixels_tile(
                    &s.aurora.grain,
                    [crate::aurora::GRAIN as f32, crate::aurora::GRAIN as f32],
                )
                .opacity(0.035),
        )
}

// ---------------------------------------------------------------- the left column

/// The player's column, and its artwork, at most (`max-w-md 2xl:max-w-xl`).
fn column_max(window_w: f32) -> f32 {
    if window_w >= 1536.0 { 576.0 } else { 448.0 }
}

fn controls(s: &State, track: &Track, window_w: f32) -> El {
    let t = &s.theme;
    let p = &s.playback;
    let max_w = column_max(window_w);
    let max_art = max_w;
    let top = row()
        .w_full()
        .h(44.0)
        .justify_between()
        .center_y()
        .child(close_button(t))
        .child(
            row()
                .center_y()
                .child(super::backdrop_menu::backdrop_button(s))
                .child(super::equalizer::button(s))
                .child(sleep_button(s))
                .child(crate::ui::more_button(s, "np-more", track, None)),
        );
    let playing = p.is_playing();
    let art = el()
        .key("np-art")
        .aspect_fit(1.0)
        .radius(32.0)
        .box_shadow(Shadow {
            x: 0.0,
            y: 40.0,
            blur: 100.0,
            spread: -30.0,
            color: rune::oklcha(0.0, 0.0, 0.0, 0.85),
            inset: false,
        })
        .scale(if playing { 1.0 } else { 0.86 })
        .scale_motion(art_spring())
        .a11y_hidden()
        .child(artwork(s, track));
    let art_box = row()
        .key("np-art-box")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .max_h(max_art)
        .mt(24.0)
        .justify_center()
        .items_start()
        .child(art);
    let second = match &p.error {
        Some(err) => text(err.clone())
            .font(TextStyle::new(16.0, 400.0).lh(24.0))
            .color(t.warn)
            .wrap()
            .role("alert"),
        None => text(track.artist.clone())
            .font(TextStyle::new(18.0, 400.0).lh(28.0))
            .color(t.text2)
            .truncate(),
    };
    let titles = row()
        .w_full()
        .mt(32.0)
        .gap(8.0)
        .items_start()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(8.0)
                .child(
                    text(track.title.clone())
                        .key("np-title")
                        .font(font::display_face(36.0, 700.0).lh(45.0))
                        .color(t.text)
                        .wrap()
                        .max_lines(3)
                        .role("heading")
                        .level(2),
                )
                .child(second),
        )
        .child(crate::ui::favorite_button(s, "np-heart", track).mt(4.0));
    let inner = col()
        .key("np-controls")
        .w_full()
        .max_w(max_w)
        .h_full()
        .min_h(0.0)
        .justify_center()
        .child(top)
        .child(art_box)
        .child(titles)
        .child(scrubber(s).mt(24.0))
        .child(transport(s).mt(12.0))
        .child(volume(s).mt(16.0));
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .items_center()
        .child(inner)
}

/// The large cover, filling the square the layout gives it.
fn artwork(s: &State, track: &Track) -> El {
    let t = &s.theme;
    let frame = el()
        .w_full()
        .h_full()
        .radius(32.0)
        .clip_rounded(32.0)
        .fill(t.field);
    match s.art.get(track.thumbnail.as_deref(), Size::Cover) {
        Some(pixels) => frame.child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill)),
        None => frame.center().child(icon(Icon::Note, 96.0, t.text3)),
    }
}

/// `Thu nhỏ trình phát`: clear glass with a chevron (optics bezel 10, refraction 14).
fn close_button(t: &Theme) -> El {
    glass_panel_with(
        mark::NP_CLOSE,
        22.0,
        Variant::Clear,
        Optics::with(10.0, 14.0),
    )
    .key("np-close")
    .role("button")
    .label("Thu nhỏ trình phát")
    .help("Thu nhỏ trình phát")
    .focusable(true)
    .press_on_return()
    .cursor(Cursor::Pointer)
    .size(44.0, 44.0)
    .center()
    .press_scale(0.92)
    .press_motion(motion::snappy(), motion::snappy())
    .on_press(np::close)
    .child(glyph(Glyph::ChevronDown, 24.0, t.text))
}

/// A quiet round button (`QUIET_BUTTON`): `size` points, an icon in `ink`.
fn quiet(key: &str, label: &str, size: f32, t: &Theme) -> El {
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
        .hover_fill(t.press)
        .press_scale(0.9)
        .press_motion(motion::snappy(), motion::snappy())
}

fn transport(s: &State) -> El {
    let t = &s.theme;
    let p = &s.playback;
    let failed = p.error.is_some();
    // Following a room: skipping is the host's, and pausing is for oneself alone.
    let following = p.sharing() == Sharing::Following;
    let label = if failed {
        "Thử lại"
    } else if p.is_playing() {
        if following {
            "Tạm dừng cho riêng bạn"
        } else {
            "Tạm dừng"
        }
    } else if following {
        "Nghe cùng phòng"
    } else {
        "Phát"
    };
    let skip_ink = if following { t.text3 } else { t.text };
    let state_icon = if p.is_loading() {
        spinner(32.0, t.on_accent)
    } else if failed {
        icon(Icon::Retry, 32.0, t.on_accent)
    } else if p.is_playing() {
        icon(Icon::Pause, 32.0, t.on_accent)
    } else {
        icon(Icon::Play, 32.0, t.on_accent).offset(2.0, 0.0)
    };
    // `variant="tinted"`: the glass carries the accent, for the one primary action in a view
    // (optics bezel 16, refraction 22).
    let play = glass_panel_with(
        mark::NP_PLAY,
        40.0,
        Variant::Tinted,
        Optics::with(16.0, 22.0),
    )
    .key("np-play")
    .role("button")
    .label(label)
    .help(label)
    .focusable(true)
    .press_on_return()
    .cursor(Cursor::Pointer)
    .size(80.0, 80.0)
    .center()
    .press_scale(0.9)
    .press_motion(motion::snappy(), motion::snappy())
    .on_press(|s: &mut State| s.toggle())
    .child(state_icon);
    let shuffle_on = p.shuffle;
    let repeat = p.repeat;
    row()
        .key("np-transport")
        .w_full()
        .justify_between()
        .center_y()
        .child(
            quiet("np-shuffle", "Trộn bài", 44.0, t)
                .checked(shuffle_on)
                .on_press(|s: &mut State| s.playback.toggle_shuffle())
                .child(glyph(
                    Glyph::Shuffle,
                    20.0,
                    if shuffle_on { t.accent } else { t.text2 },
                )),
        )
        .child(
            quiet("np-prev", "Bài trước", 56.0, t)
                .on_press(|s: &mut State| s.previous())
                .child(icon(Icon::Previous, 28.0, skip_ink)),
        )
        .child(play)
        .child(
            quiet("np-next", "Bài tiếp theo", 56.0, t)
                .on_press(|s: &mut State| s.next())
                .child(icon(Icon::Next, 28.0, skip_ink)),
        )
        .child(
            quiet("np-repeat", repeat.label(), 44.0, t)
                .on_press(|s: &mut State| s.playback.cycle_repeat())
                .child(glyph(
                    if repeat == Repeat::One {
                        Glyph::Repeat1
                    } else {
                        Glyph::Repeat
                    },
                    20.0,
                    if repeat == Repeat::Off {
                        t.text2
                    } else {
                        t.accent
                    },
                )),
        )
}

/// A loader that turns, as `animate-spin` does.
fn spinner(size: f32, color: Color) -> El {
    const TURN: &[Beat] = &[
        Beat::new(0.0).rotate(0.0),
        Beat::new(1.0).rotate(TAU).easing(rune::Easing::LINEAR),
    ];
    el().size(size, size)
        .sequence(Sequence::new(TURN).repeating())
        .child(icon(Icon::Spinner, size, color))
}

/// The web's `.scrubber`: a 6 pt track filled in ink to the value, on a 20 pt hit area; its
/// thumb shows on hover and focus.
pub(super) fn bar(key: &str, frac: f32, enabled: bool, t: &Theme) -> El {
    let frac = frac.clamp(0.0, 1.0);
    el().key(key)
        .h(20.0)
        .center_y()
        .hover_group()
        .cursor(if enabled {
            Cursor::Pointer
        } else {
            Cursor::Default
        })
        .opacity(if enabled { 1.0 } else { 0.5 })
        .child(
            el().w_full()
                .h(6.0)
                .radius(3.0)
                .fill(t.press)
                .a11y_hidden()
                .child(
                    el().h_full().w_frac(frac).radius(3.0).fill(t.text).child(
                        el().pin(None, Some(-4.0), Some(-7.0), None)
                            .size(14.0, 14.0)
                            .radius(7.0)
                            .fill(t.text)
                            .group_opacity(0.0, if enabled { 1.0 } else { 0.0 }),
                    ),
                ),
        )
}

fn scrubber(s: &State) -> El {
    let t = &s.theme;
    let p = &s.playback;
    let duration = p.duration();
    let max = duration.max(1.0);
    let value = p.time().min(max);
    // In a room only those who lead it may move the track.
    let enabled = duration > 0.0 && p.sharing() != Sharing::Following;
    let slider = bar("np-scrubber", (value / max) as f32, enabled, t)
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
            // The bar is not the follower's to move.
            if duration <= 0.0 || d.w <= 0.0 || s.playback.sharing() == Sharing::Following {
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

fn volume(s: &State) -> El {
    let t = &s.theme;
    let p = &s.playback;
    let level = if p.muted() { 0.0 } else { p.volume() };
    let which = if level == 0.0 {
        Glyph::VolumeX
    } else if level < 0.5 {
        Glyph::Volume1
    } else {
        Glyph::Volume2
    };
    let muted = p.muted();
    let slider = bar("np-volume", level, true, t)
        .grow(1.0)
        .min_w(0.0)
        .role("slider")
        .label("Âm lượng")
        .range_value(f64::from(level), 0.0, 1.0)
        .range_step(0.01)
        .a11y_value(format!("{} %", (level * 100.0).round()))
        .on_step(|s: &mut State, steps: i32, _: &mut Tx| {
            let level = if s.playback.muted() {
                0.0
            } else {
                s.playback.volume()
            };
            s.playback.set_volume(level + steps as f32 * 0.01);
        })
        .on_set_value(|s: &mut State, v: f64, _: &mut Tx| s.playback.set_volume(v as f32))
        .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| {
            if d.w <= 0.0 {
                return;
            }
            s.playback.set_volume((d.x / d.w).clamp(0.0, 1.0));
            if matches!(d.phase, Phase::Move) {
                tx.instant();
            }
        });
    row()
        .key("np-volume-row")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            quiet(
                "np-mute",
                if muted {
                    "Bật tiếng"
                } else {
                    "Tắt tiếng"
                },
                44.0,
                t,
            )
            .checked(muted)
            .on_press(|s: &mut State| s.playback.toggle_muted())
            .child(glyph(which, 20.0, t.text2)),
        )
        .child(slider)
}

// ---------------------------------------------------------------- the sleep timer

fn sleep_button(s: &State) -> El {
    let t = &s.theme;
    let np = &s.now_playing;
    let on = np.sleep.is_some();
    let label = format!("Hẹn giờ tắt. {}", sleep::summary(np.sleep, Instant::now()));
    let mut wrap = el().key("np-sleep-wrap").child(
        el().key("np-sleep")
            .role("button")
            .label(label.clone())
            .help(label)
            .has_popup(HasPopup::Dialog)
            .expanded(np.sleep_open)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .size(40.0, 40.0)
            .radius(20.0)
            .center()
            .fill(if np.sleep_open {
                t.press
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(t.press)
            .on_press(|s: &mut State, tx: &mut Tx| {
                let np = &mut s.now_playing;
                np.sleep_open = !np.sleep_open;
                np.sleep_index = sleep::nearest_index(sleep::DEFAULT_MINUTES);
                if np.sleep_open && np.sleep.is_none() {
                    tx.scroll_key_center_at(wheel_key(np.sleep_index), WHEEL_ROW * 2.5);
                }
            })
            .child(glyph(
                if on { Glyph::MoonFilled } else { Glyph::Moon },
                20.0,
                if on { t.accent } else { t.text3 },
            )),
    );
    if np.sleep_open {
        wrap = wrap.child(sleep_popover(s));
    }
    wrap
}

fn sleep_popover(s: &State) -> El {
    let t = &s.theme;
    glass_panel(mark::NP_POPOVER, 24.0, Variant::Panel)
        .key("np-sleep-pop")
        .role("dialog")
        .label("Hẹn giờ tắt")
        .pin(None, Some(48.0), Some(0.0), None)
        .w(368.0)
        .raise()
        .modal(true, |s: &mut State| s.now_playing.sleep_open = false)
        // The web's popovers appear and go at once; a fading pane would lose its backdrop.
        .transition(Transition::none())
        .child(
            col()
                .w_full()
                .padding(8.0)
                .child(
                    text("Hẹn giờ tắt")
                        .font(font::display_face(18.0, 700.0).lh(28.0))
                        .color(t.text)
                        .role("heading")
                        .level(2)
                        .px(12.0)
                        .pt(8.0),
                )
                .child(sleep_panel(s).padding(8.0)),
        )
}

/// `SleepTimerPanel`: a countdown while a timer runs, else the wheel, the presets and the two
/// ways to start.
fn sleep_panel(s: &State) -> El {
    let t = &s.theme;
    let np = &s.now_playing;
    let now = Instant::now();
    match np.sleep {
        Some(timer @ Sleep::At { .. }) => {
            let left = timer.left(now).unwrap_or_default();
            col()
                .w_full()
                .child(countdown(
                    timer.fraction_left(now),
                    sleep::remaining_clock(left.as_secs_f64()),
                    format!("Dừng lúc {}", sleep::clock_after(left)),
                    t,
                ))
                .child(
                    row()
                        .w_full()
                        .mt(16.0)
                        .gap(8.0)
                        .child(
                            wide_button("sleep-plus-5", "+5 phút", false, t)
                                .on_press(|s: &mut State| extend(s, 5)),
                        )
                        .child(
                            wide_button("sleep-plus-15", "+15 phút", false, t)
                                .on_press(|s: &mut State| extend(s, 15)),
                        ),
                )
                .child(stop_button(t).mt(8.0))
        }
        Some(Sleep::EndOfTrack) => {
            let (pos, dur) = (s.playback.time(), s.playback.duration());
            let fraction = if dur > 0.0 {
                (1.0 - pos / dur) as f32
            } else {
                0.0
            };
            col()
                .w_full()
                .child(countdown(
                    fraction,
                    sleep::remaining_clock((dur - pos).max(0.0)),
                    "Dừng khi hết bài này".into(),
                    t,
                ))
                .child(stop_button(t).mt(16.0))
        }
        None => {
            let minutes = sleep::sleep_minutes()[np.sleep_index];
            let mut presets = row()
                .role("group")
                .label("Chọn nhanh")
                .w_full()
                .mt(12.0)
                .gap(6.0)
                .justify_center()
                .flex_wrap();
            for preset in sleep::SLEEP_PRESETS {
                let on = minutes == preset;
                presets = presets.child(
                    el().key(format!("sleep-preset-{preset}"))
                        .role("button")
                        .label(sleep::minutes_label(preset))
                        .checked(on)
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .h(32.0)
                        .px(12.0)
                        .radius(16.0)
                        .center()
                        .fill(if on { t.text } else { t.hover })
                        .hover_fill(if on { t.text } else { t.press })
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            pick_minutes(s, sleep::nearest_index(preset), tx)
                        })
                        .child(
                            text(sleep::minutes_label(preset))
                                .font(font::medium())
                                .color(if on { t.on_accent } else { t.text }),
                        ),
                );
            }
            col().w_full().child(wheel(s)).child(presets).child(
                row()
                    .w_full()
                    .mt(16.0)
                    .gap(8.0)
                    .child(
                        wide_button("sleep-track", "Hết bài này", false, t).on_press(
                            |s: &mut State| {
                                np::set_sleep(s, Some(Sleep::EndOfTrack));
                                s.now_playing.sleep_open = false;
                                s.toast
                                    .show(sleep::summary(s.now_playing.sleep, Instant::now()));
                            },
                        ),
                    )
                    .child(wide_button("sleep-start", "Bắt đầu", true, t).on_press(
                        move |s: &mut State| {
                            np::set_sleep(s, Some(Sleep::minutes(minutes, Instant::now())));
                            s.now_playing.sleep_open = false;
                            s.toast
                                .show(sleep::summary(s.now_playing.sleep, Instant::now()));
                        },
                    )),
            )
        }
    }
}

fn extend(s: &mut State, minutes: u32) {
    if let Some(timer) = s.now_playing.sleep {
        np::set_sleep(s, Some(timer.extended(minutes)));
    }
}

fn pick_minutes(s: &mut State, index: usize, tx: &mut Tx) {
    let index = index.min(sleep::sleep_minutes().len() - 1);
    s.now_playing.sleep_index = index;
    tx.scroll_center_in("sleep-wheel", wheel_key(index));
}

fn wheel_key(i: usize) -> String {
    format!("sleep-row-{i}")
}

/// `BUTTON`: a full-width pill, filled in ink when it is the primary one.
fn wide_button(key: &str, label: &str, primary: bool, t: &Theme) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .grow(1.0)
        .h(44.0)
        .px(16.0)
        .radius(22.0)
        .center()
        .fill(if primary { t.text } else { t.hover })
        .hover_fill(if primary { t.text } else { t.press })
        .hover_brightness(if primary { 0.92 } else { 1.0 })
        .press_scale(0.97)
        .press_motion(motion::snappy(), motion::snappy())
        .child(
            text(label)
                .font(font::strong())
                .color(if primary { t.on_accent } else { t.text }),
        )
}

fn stop_button(t: &Theme) -> El {
    el().key("sleep-stop")
        .role("button")
        .label("Tắt hẹn giờ")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(44.0)
        .radius(22.0)
        .center()
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.97)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(|s: &mut State| {
            np::set_sleep(s, None);
            s.now_playing.sleep_open = false;
            s.toast.show("Đã tắt hẹn giờ");
        })
        .child(text("Tắt hẹn giờ").font(font::strong()).color(t.danger))
}

/// `MinuteWheel`: five 40 pt rows, the chosen one in the band in the middle. One slider to
/// the keyboard and assistive technology; to a pointer it scrolls and snaps.
const WHEEL_ROW: f32 = 40.0;

fn wheel(s: &State) -> El {
    const ROW: f32 = WHEEL_ROW;
    let t = &s.theme;
    let all = sleep::sleep_minutes();
    let index = s.now_playing.sleep_index;
    let minutes = all[index];
    let mut list = col()
        .key("sleep-wheel")
        .role("slider")
        .label("Thời lượng hẹn giờ")
        .range_value(
            f64::from(minutes),
            f64::from(all[0]),
            f64::from(all[all.len() - 1]),
        )
        .a11y_value(sleep::minutes_label(minutes))
        .focusable(true)
        // The web's keys: up and left are earlier (fewer minutes), the page keys jump six.
        .on_key(|s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx| {
            use rune::Key;
            let last = sleep::sleep_minutes().len() as i64 - 1;
            let i = s.now_playing.sleep_index as i64;
            let to = match ev.key {
                Key::Up | Key::Left => i - 1,
                Key::Down | Key::Right => i + 1,
                Key::PageUp => i - 6,
                Key::PageDown => i + 6,
                Key::Home => 0,
                Key::End => last,
                _ => return false,
            };
            pick_minutes(s, to.clamp(0, last) as usize, tx);
            true
        })
        .on_step(|s: &mut State, steps: i32, tx: &mut Tx| {
            let i = s.now_playing.sleep_index as i64 + i64::from(steps);
            let last = sleep::sleep_minutes().len() as i64 - 1;
            pick_minutes(s, i.clamp(0, last) as usize, tx);
        })
        .w_full()
        .h(ROW * 5.0)
        .radius(16.0)
        .scroll(ScrollSpec::default())
        .scroll_snap_type(ScrollSnapType::y_mandatory())
        .clip_fade(0.0, ROW * 1.5, 0.0, ROW * 1.5)
        .on_scroll_snap(|s: &mut State, key: Option<&str>| {
            if let Some(i) = key
                .and_then(|k| k.strip_prefix("sleep-row-"))
                .and_then(|i| i.parse::<usize>().ok())
            {
                s.now_playing.sleep_index = i;
            }
        })
        .child(el().h(ROW * 2.0).a11y_hidden());
    for (i, value) in all.iter().enumerate() {
        let distance = i.abs_diff(index);
        list = list.child(
            el().key(wheel_key(i))
                .w_full()
                .h(ROW)
                .center()
                .scroll_snap_align(ScrollSnapAlign::Center)
                .cursor(Cursor::Pointer)
                .a11y_hidden()
                .opacity(match distance {
                    0 => 1.0,
                    1 => 0.55,
                    _ => 0.28,
                })
                .scale(if distance == 0 { 1.0 } else { 0.86 })
                .on_background_press(move |s: &mut State, tx: &mut Tx| pick_minutes(s, i, tx))
                .child(
                    text(sleep::minutes_label(*value))
                        .font(if distance == 0 {
                            font::display_face(21.6, 700.0).features("'tnum' 1")
                        } else {
                            font::display_face(17.6, 500.0).features("'tnum' 1")
                        })
                        .color(t.text),
                ),
        );
    }
    list = list.child(el().h(ROW * 2.0).a11y_hidden());
    el().key("sleep-wheel-wrap")
        .w_full()
        .h(ROW * 5.0)
        .child(
            el().pin(Some(4.0), Some(ROW * 2.0), Some(4.0), None)
                .h(ROW)
                .radius(16.0)
                .fill(t.press)
                .a11y_hidden(),
        )
        .child(list)
}

/// How much of the timer is left: a ring with the time in the middle.
fn countdown(fraction: f32, label: String, caption: String, t: &Theme) -> El {
    let fraction = fraction.clamp(0.0, 1.0);
    let ring = "M60 6a54 54 0 1 1 0 108a54 54 0 1 1 0-108";
    let mut shape =
        Shape::new()
            .view_box(120.0, 120.0)
            .stroke_svg(ring, 7.0, LineCap::Round, t.press);
    if fraction >= 0.999 {
        shape = shape.stroke_svg(ring, 7.0, LineCap::Round, t.accent);
    } else if fraction > 0.001 {
        let a = fraction * TAU;
        let (x, y) = (60.0 + 54.0 * a.sin(), 60.0 - 54.0 * a.cos());
        let large = i32::from(fraction > 0.5);
        shape = shape.stroke_svg(
            &format!("M60 6A54 54 0 {large} 1 {x:.3} {y:.3}"),
            7.0,
            LineCap::Round,
            t.accent,
        );
    }
    el().key("sleep-countdown")
        .size(160.0, 160.0)
        .self_center()
        .center()
        .child(
            canvas(shape)
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .a11y_hidden(),
        )
        .child(
            col()
                .items_center()
                .gap(2.0)
                .child(
                    text(label)
                        .font(
                            font::display_face(30.0, 700.0)
                                .lh(36.0)
                                .features("'tnum' 1"),
                        )
                        .color(t.text),
                )
                .child(text(caption).font(font::small()).color(t.text2)),
        )
}

// ---------------------------------------------------------------- the right column

fn panel(s: &State, window_h: f32) -> El {
    let t = &s.theme;
    let current = s.now_playing.panel;
    let mut tabs = row()
        .key("np-tabs")
        .role("group")
        .label("Nội dung kèm theo")
        .gap(4.0)
        .padding(4.0)
        .radius(22.0)
        .fill(t.hover);
    for (which, label, key) in [
        (Panel::Lyrics, "Lời bài hát", "np-tab-lyrics"),
        (Panel::Queue, "Hàng chờ", "np-tab-queue"),
    ] {
        let on = current == which;
        tabs = tabs.child(
            el().key(key)
                .role("button")
                .label(label)
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(16.0)
                .radius(18.0)
                .center()
                .fill(if on { t.text } else { Color::TRANSPARENT })
                .hover_group()
                .on_press(move |s: &mut State, tx: &mut Tx| np::show_panel(s, which, tx))
                .child(
                    text(label)
                        .font(font::medium())
                        .color(if on { t.on_accent } else { t.text2 })
                        .group_color(if on { t.on_accent } else { t.text }),
                ),
        );
    }
    let body = match current {
        Panel::Lyrics => lyrics(s, window_h),
        Panel::Queue if s.playback.sharing() != Sharing::Off => shared_queue(s),
        Panel::Queue => queue(s),
    };
    let manual = s.now_playing.manual_scroll.clone();
    let scroller = col()
        .key(np::PANEL)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .mt(16.0)
        .pr(12.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(np::QUEUE_FADE)
        .on_scroll_offset(move |pos| {
            if matches!(pos.source, ScrollSource::Direct)
                && let Ok(mut m) = manual.lock()
            {
                *m = Some(Instant::now());
            }
        })
        .child(body);
    col()
        .key("np-side")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .py(24.0)
        .child(
            row()
                .w_full()
                .pr(12.0)
                .gap(8.0)
                .center_y()
                .child(tabs)
                // The lyric typeface, beside the tabs while the lyrics show. The web sets it at
                // the column's far edge; here that is under the window's caption buttons.
                .child(match current {
                    Panel::Lyrics => super::backdrop_menu::font_button(s),
                    Panel::Queue => el().key("np-font-none"),
                }),
        )
        .child(scroller)
}

/// In a room the room's queue comes first; a leader's own queue follows it.
fn shared_queue(s: &State) -> El {
    let t = &s.theme;
    let heading = |label: &str| {
        text(label.to_owned())
            .font(TextStyle::new(14.0, 600.0).lh(20.0))
            .color(t.text2)
            .role("heading")
            .level(3)
    };
    let mut body = col()
        .key("np-shared-queue")
        .w_full()
        .pt(40.0)
        .child(heading("Hàng chờ chung của phòng").mb(8.0))
        .child(super::rooms::room_queue(s, "np-room-queue"));
    if s.playback.sharing() == Sharing::Leading && !s.playback.upcoming().is_empty() {
        body = body
            .child(heading("Sau đó, từ hàng chờ của bạn").mt(32.0).mb(8.0))
            .child(up_next(s));
    }
    body
}

fn lyrics(s: &State, window_h: f32) -> El {
    let t = &s.theme;
    let np = &s.now_playing;
    // The listener's lyric typeface.
    let face = super::backdrop_menu::face(s);
    let quiet_text = |msg: &str| {
        text(msg)
            .font(TextStyle::new(16.0, 400.0).lh(24.0))
            .color(t.text2)
            .wrap()
            .pt(24.0)
    };
    match &np.lyrics.shown {
        Shown::Loading => {
            let mut bars = col()
                .key("np-lyrics-loading")
                .w_full()
                .gap(16.0)
                .pt(24.0)
                .a11y_hidden();
            for (i, frac) in [0.8, 0.6, 0.72, 0.48, 0.66].into_iter().enumerate() {
                bars = bars.child(
                    el().key(format!("np-lyrics-bar-{i}"))
                        .h(28.0)
                        .w_frac(frac)
                        .radius(14.0)
                        .fill(t.hover),
                );
            }
            bars
        }
        Shown::Failed => row()
            .key("np-lyrics-error")
            .w_full()
            .gap(4.0)
            .pt(24.0)
            .child(
                text("Không tải được lời bài hát.")
                    .font(TextStyle::new(16.0, 400.0).lh(24.0))
                    .color(t.text2),
            )
            .child(
                el().key("np-lyrics-retry")
                    .role("button")
                    .label("Thử lại")
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .on_press(|s: &mut State| {
                        if let Some(track) = s.playback.current().cloned() {
                            let api = s.api.clone();
                            s.now_playing.lyrics.retry(&api, &track);
                        }
                    })
                    .child(
                        text("Thử lại")
                            .font(TextStyle::new(16.0, 600.0).lh(24.0))
                            .color(t.text)
                            .text_decoration(rune::TextDecoration::underline(0.."Thử lại".len())),
                    ),
            ),
        Shown::Instrumental => quiet_text("Bản nhạc không lời.").key("np-lyrics-none"),
        Shown::Missing => quiet_text("Chưa có lời cho bài này.").key("np-lyrics-none"),
        Shown::Plain(words) => text(words.clone())
            .key("np-lyrics-plain")
            .font(face.plain())
            .color(t.text2)
            .wrap()
            .py(24.0),
        Shown::Synced(lines) => {
            // Padding lets the first and last lines reach the middle of the column.
            let pad = (window_h * 0.26).round();
            let mut list = col().key("np-lyrics").w_full().gap(12.0).py(pad);
            for (i, line) in lines.iter().enumerate() {
                let on = np.active == Some(i);
                let at = line.time;
                let words = if line.text.is_empty() {
                    "♪".to_owned()
                } else {
                    line.text.clone()
                };
                let mut it = el()
                    .key(np::line_key(i))
                    .role("button")
                    .label(words.clone())
                    .cursor(Cursor::Pointer)
                    .w_full()
                    .hover_group()
                    .on_press(move |s: &mut State| s.playback.seek(at));
                if on {
                    it = it.current(rune::Current::True);
                }
                list = list.child(
                    it.child(
                        text(words)
                            .font(face.line())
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
    }
}

/// The whole queue: what has played (dimmed), what is playing, what is next.
fn queue(s: &State) -> El {
    let t = &s.theme;
    let p = &s.playback;
    let mut body = col().key("np-queue").w_full().pt(40.0);
    let played = p.played();
    let from = played.len().saturating_sub(QUEUE_HISTORY);
    let shown_played = &played[from..];
    if !shown_played.is_empty() {
        let mut rows = col().w_full();
        for (k, track) in shown_played.iter().enumerate() {
            rows = rows.child(played_row(s, track, from + k));
        }
        body = body.child(
            col()
                .key("np-played")
                .role("region")
                .label("Đã phát")
                .w_full()
                .child(heading(format!("Đã phát · {}", shown_played.len()), t).mb(4.0))
                .child(rows),
        );
    }
    if let Some(current) = p.current() {
        body = body.child(
            col()
                .key(np::NOW_SECTION)
                .role("region")
                .label("Đang phát")
                .w_full()
                .mt(if shown_played.is_empty() { 0.0 } else { 20.0 })
                .child(heading("Đang phát".into(), t).mb(4.0))
                .child(now_row(s, current)),
        );
    }
    body.child(up_next(s).mt(20.0))
}

fn heading(label: String, t: &Theme) -> El {
    text(label.to_uppercase())
        .font(TextStyle::new(12.0, 600.0).lh(16.0).tracking(0.3))
        .color(t.text2)
        .role("heading")
        .level(3)
}

/// Cover, title and artist, as every queue row lays them out.
fn track_text(s: &State, track: &Track, title_color: Color, title_weight: f32) -> El {
    let t = &s.theme;
    row()
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .center_y()
        .child(cover(
            s,
            track.thumbnail.as_deref(),
            44.0,
            10.0,
            Size::Thumb,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(track.title.clone())
                        .font(TextStyle::new(14.0, title_weight).lh(20.0))
                        .color(title_color)
                        .truncate(),
                )
                .child(
                    text(track.artist.clone())
                        .font(TextStyle::new(12.0, 400.0).lh(16.0))
                        .color(t.text2)
                        .truncate(),
                ),
        )
}

fn duration_text(track: &Track, t: &Theme) -> El {
    text(if track.duration > 0.0 {
        format_time(track.duration)
    } else {
        String::new()
    })
    .font(TextStyle::new(12.0, 400.0).lh(16.0).features("'tnum' 1"))
    .color(t.text3)
}

/// A track that has already played: pressing it plays it again.
fn played_row(s: &State, track: &Track, index: usize) -> El {
    let t = &s.theme;
    row()
        .key(format!("np-played-{index}-{}", track.id))
        .role("button")
        .label(format!("{} – {}", track.title, track.artist))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(ROW_H)
        .pl(32.0)
        .pr(48.0)
        .gap(12.0)
        .center_y()
        .radius(12.0)
        .hover_fill(t.hover)
        .hover_group()
        .on_press(move |s: &mut State| play_at(s, index))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(12.0)
                .center_y()
                .group_opacity(0.6, 1.0)
                .child(track_text(s, track, t.text, 500.0))
                .child(duration_text(track, t)),
        )
}

fn now_row(s: &State, track: &Track) -> El {
    let t = &s.theme;
    row()
        .key("np-now-row")
        .current(rune::Current::True)
        .w_full()
        .h(ROW_H)
        .pl(32.0)
        .pr(16.0)
        .gap(12.0)
        .center_y()
        .radius(12.0)
        .fill(t.hover)
        .child(track_text(s, track, t.accent, 600.0))
        .child(crate::ui::playing_bars(s.playback.is_playing(), t))
}

fn up_next(s: &State) -> El {
    let t = &s.theme;
    let p = &s.playback;
    let waiting = p.upcoming();
    let shown = &waiting[..waiting.len().min(QUEUE_PREVIEW)];
    if shown.is_empty() {
        return text("Hết hàng chờ.")
            .key("np-up-empty")
            .font(font::body())
            .color(t.text2)
            .role("region")
            .label("Tiếp theo");
    }
    let drag = s.now_playing.drag.as_ref();
    let target = drag.map(|d| drop_place(d, shown.len()));
    let mut rows = col().key("np-up-rows").w_full();
    for (place, track) in shown.iter().enumerate() {
        rows = rows.child(queue_row(s, track, place, shown.len(), drag, target));
    }
    col()
        .key("np-up")
        .role("region")
        .label("Tiếp theo")
        .w_full()
        .child(
            row()
                .w_full()
                .mb(8.0)
                .justify_between()
                .center_y()
                .child(heading(format!("Tiếp theo · {}", shown.len()), t))
                .child(
                    el().key("np-clear")
                        .role("button")
                        .label("Xóa hàng chờ")
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .h(32.0)
                        .px(14.0)
                        .radius(16.0)
                        .center()
                        .fill(t.hover)
                        .hover_fill(t.press)
                        .on_press(|s: &mut State| {
                            s.playback.clear_upcoming();
                            s.now_playing.drag = None;
                        })
                        .child(text("Xóa hàng chờ").font(font::medium()).color(t.text)),
                ),
        )
        .child(rows)
}

/// Where a dragged row would land among `count` waiting tracks.
fn drop_place(d: &QueueDrag, count: usize) -> usize {
    let moved = (d.dy / ROW_H).round() as i64;
    (d.from as i64 + moved).clamp(0, count as i64 - 1) as usize
}

/// One waiting track. The grip moves it: drag it, or focus it and use the arrow keys.
fn queue_row(
    s: &State,
    track: &Track,
    place: usize,
    count: usize,
    drag: Option<&QueueDrag>,
    target: Option<usize>,
) -> El {
    let t = &s.theme;
    let index = s.playback.index.map_or(0, |i| i + 1 + place);
    let dragged = drag.is_some_and(|d| d.id == track.id);
    // Rows between the dragged one's start and where it would land step aside by a row.
    let shift = match (drag, target) {
        (Some(d), Some(to)) if !dragged => {
            if d.from < place && place <= to {
                -ROW_H
            } else if to <= place && place < d.from {
                ROW_H
            } else {
                0.0
            }
        }
        _ => 0.0,
    };
    let id = track.id.clone();
    let grip_id = track.id.clone();
    let key_id = track.id.clone();
    let remove_id = track.id.clone();
    let title = track.title.clone();
    let grip = el()
        .key(format!("np-grip-{}", track.id))
        .role("button")
        .label(format!(
            "Đổi chỗ {title}: kéo, hoặc dùng phím mũi tên lên và xuống"
        ))
        .focusable(true)
        .cursor(if dragged {
            Cursor::Grabbing
        } else {
            Cursor::Grab
        })
        .w(32.0)
        .h(44.0)
        .radius(8.0)
        .center()
        .hover_group()
        .on_key(move |s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx| {
            let step = match ev.key {
                rune::Key::Up => -1,
                rune::Key::Down => 1,
                _ => return false,
            };
            s.playback.nudge(&key_id, step);
            tx.focus(format!("np-grip-{key_id}"), true);
            true
        })
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            let waiting: Vec<String> = s.playback.upcoming().iter().map(|t| t.id.clone()).collect();
            let Some(from) = waiting.iter().position(|w| *w == grip_id) else {
                return;
            };
            match d.phase {
                Phase::Down => {
                    s.now_playing.drag = Some(QueueDrag {
                        id: grip_id.clone(),
                        from,
                        dy: 0.0,
                    });
                }
                Phase::Move => {
                    if let Some(drag) = s.now_playing.drag.as_mut() {
                        drag.dy = d.dy;
                    }
                    tx.animated();
                }
                Phase::Up => {
                    let Some(drag) = s.now_playing.drag.take() else {
                        return;
                    };
                    tx.instant();
                    if d.cancelled() {
                        return;
                    }
                    let to = drop_place(&drag, waiting.len().min(QUEUE_PREVIEW));
                    if to != drag.from {
                        let mut order = waiting;
                        let moved = order.remove(drag.from);
                        order.insert(to, moved);
                        s.playback.reorder(&order);
                    }
                }
            }
        })
        .child(glyph(Glyph::Grip, 16.0, t.text3).group_color(t.text));
    let main = row()
        .key(format!("np-up-play-{}", track.id))
        .role("button")
        .label(format!("{} – {}", track.title, track.artist))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .grow(1.0)
        .min_w(0.0)
        .h(ROW_H)
        .pr(8.0)
        .gap(12.0)
        .center_y()
        .on_press(move |s: &mut State| play_at(s, index))
        .child(track_text(s, track, t.text, 500.0))
        .child(duration_text(track, t));
    let remove = el()
        .key(format!("np-remove-{}", track.id))
        .role("button")
        .label(format!("Xóa {} khỏi hàng chờ", track.title))
        .help("Xóa khỏi hàng chờ")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .hover_fill(t.press)
        .hover_group()
        .on_press(move |s: &mut State| s.playback.remove(&remove_id))
        .child(glyph(Glyph::X, 16.0, t.text3).group_color(t.text));
    let mut it = row()
        .key(format!("np-up-{id}"))
        .w_full()
        .h(ROW_H)
        .center_y()
        .radius(12.0)
        .hover_fill(t.hover)
        .child(grip)
        .child(main)
        .child(remove);
    if dragged {
        let dy = drag.map_or(0.0, |d| d.dy);
        let lo = -(place as f32) * ROW_H;
        let hi = (count - 1 - place) as f32 * ROW_H;
        it = it
            .offset(0.0, dy.clamp(lo, hi))
            .offset_motion(rune::Anim::INSTANT)
            .raise()
            .fill(t.field)
            .shadow(8.0, 24.0, t.shadow);
    } else {
        it = it.offset(0.0, shift).offset_motion(motion::snappy());
    }
    it
}

fn play_at(s: &mut State, index: usize) {
    let api = s.api.clone();
    s.playback.play_at(&api, index);
    if let Some(t) = s.playback.current().cloned() {
        s.art.want(&api, t.thumbnail.as_deref(), Size::Cover);
        s.art.want(&api, t.thumbnail.as_deref(), Size::Thumb);
    }
}

// ---------------------------------------------------------------- keys

/// The player's keys that the rest of the window does not have yet (`useShortcuts.ts`): Up
/// and Down for the volume, M to mute, K to play or pause.
pub fn on_key(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    use rune::Key;
    let typing = tx.text_focused();
    // Going to search closes the sheet first, as `/` does on the web; the window's own
    // handler then goes there.
    if let Key::Text(k) = &ev.key
        && ((k == "/" && !typing) || (ev.mods.ctrl && (k == "f" || k == "k")))
    {
        np::close(s);
        return false;
    }
    if typing || ev.mods.ctrl || ev.mods.alt || s.playback.current().is_none() {
        return false;
    }
    let level = if s.playback.muted() {
        0.0
    } else {
        s.playback.volume()
    };
    match &ev.key {
        Key::Up => s.playback.set_volume(level + 0.1),
        Key::Down => s.playback.set_volume(level - 0.1),
        Key::Text(k) if k.eq_ignore_ascii_case("m") => s.playback.toggle_muted(),
        Key::Text(k) if k.eq_ignore_ascii_case("k") => s.toggle(),
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------- icons

/// Lucide's glyphs the sheet needs beyond `ui::Icon` (24 × 24, 2 pt round strokes).
#[derive(Clone, Copy)]
enum Glyph {
    ChevronDown,
    Shuffle,
    Repeat,
    Repeat1,
    Volume1,
    Volume2,
    VolumeX,
    Grip,
    X,
    Moon,
    MoonFilled,
}

const SPEAKER: &str = "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z";
const MOON: &str = "M12 3a6 6 0 0 0 9 9a9 9 0 1 1-9-9Z";
const REPEAT: &str =
    "M17 2l4 4l-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4l4-4M21 13v1a4 4 0 0 1-4 4H3";

fn glyph(which: Glyph, size: f32, color: Color) -> El {
    let s = Shape::new().view_box(24.0, 24.0);
    let stroke = |s: Shape, d: &str| s.stroke_svg(d, 2.0, LineCap::Round, color);
    let shape = match which {
        Glyph::ChevronDown => stroke(s, "M6 9l6 6l6-6"),
        Glyph::Shuffle => stroke(
            s,
            "M18 14l4 4l-4 4M18 2l4 4l-4 4M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-7.6a4 4 0 0 1 3.3-1.7H22M2 6h1.972a4 4 0 0 1 3.249 1.665l.646.907M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45",
        ),
        Glyph::Repeat => stroke(s, REPEAT),
        Glyph::Repeat1 => stroke(stroke(s, REPEAT), "M11 10h1v4"),
        Glyph::Volume1 => stroke(stroke(s, SPEAKER), "M16 9a5 5 0 0 1 0 6"),
        Glyph::Volume2 => stroke(
            stroke(s, SPEAKER),
            "M16 9a5 5 0 0 1 0 6M19.364 18.364a9 9 0 0 0 0-12.728",
        ),
        Glyph::VolumeX => stroke(stroke(s, SPEAKER), "M22 9l-6 6M16 9l6 6"),
        Glyph::Grip => s.fill_svg(
            "M11 5a2 2 0 1 1-4 0a2 2 0 1 1 4 0M11 12a2 2 0 1 1-4 0a2 2 0 1 1 4 0M11 19a2 2 0 1 1-4 0a2 2 0 1 1 4 0M17 5a2 2 0 1 1-4 0a2 2 0 1 1 4 0M17 12a2 2 0 1 1-4 0a2 2 0 1 1 4 0M17 19a2 2 0 1 1-4 0a2 2 0 1 1 4 0",
            color,
        ),
        Glyph::X => stroke(s, "M18 6L6 18M6 6l12 12"),
        Glyph::Moon => stroke(s, MOON),
        Glyph::MoonFilled => stroke(s.fill_svg(MOON, color), MOON),
    };
    canvas(shape).size(size, size).a11y_hidden()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cover_size_is_as_large_as_the_player_artwork() {
        assert!(crate::art::Size::Cover.points() >= super::column_max(f32::MAX));
    }
}
