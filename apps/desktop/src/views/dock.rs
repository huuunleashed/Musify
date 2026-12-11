//! The mini player (`apps/web/src/player/PlayerDock.tsx`): a glass capsule that rises once
//! something is queued. Round artwork, the title and artist, previous / play / next, and a
//! thin progress line along its bottom. Seeking and volume live in the full player.

use rune::{Color, Cursor, El, col, el, row, text};

use super::glass_panel;
use crate::app::State;
use crate::art::Size;
use crate::glass::{Variant, mark};
use crate::theme::{Theme, font, motion};
use crate::ui::{Icon, cover, icon};

const HEIGHT: f32 = 64.0;

pub fn dock(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let p = &s.playback;
    let Some(track) = p.current() else {
        return el().key("dock-none");
    };
    // `max-w-2xl xl:max-w-3xl`
    let max_w = if window_w >= 1280.0 { 768.0 } else { 672.0 };
    let failed = p.error.is_some();
    let second_line = match &p.error {
        Some(err) => text(err.clone())
            .font(font::small())
            .color(t.warn)
            .truncate()
            .role("alert"),
        None => {
            let artist = text(track.artist.clone())
                .font(font::small())
                .color(t.text2)
                .truncate();
            if s.playback.sharing() == crate::player::Sharing::Off {
                artist
            } else {
                // `Radio` before the artist while listening together.
                row()
                    .gap(6.0)
                    .center_y()
                    .child(
                        el().role("img")
                            .label("Đang nghe chung")
                            .child(super::rooms::radio_icon(14.0, t.accent)),
                    )
                    .child(artist)
            }
        }
    };
    let info = row()
        .key("dock-info")
        .role("button")
        .label(format!("Mở trình phát: {}", track.title))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .on_press(crate::now_playing::open)
        .grow(1.0)
        .shrink()
        .gap(12.0)
        .center_y()
        .radius(24.0)
        .child(cover(
            s,
            track.thumbnail.as_deref(),
            48.0,
            24.0,
            Size::Thumb,
        ))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(
                    text(track.title.clone())
                        .font(font::strong())
                        .color(t.text)
                        .truncate(),
                )
                .child(second_line),
        );
    let toggle_label = if failed {
        "Thử lại"
    } else if p.is_playing() {
        "Tạm dừng"
    } else {
        "Phát"
    };
    let toggle_icon = if p.is_loading() {
        Icon::Spinner
    } else if failed {
        Icon::Retry
    } else if p.is_playing() {
        Icon::Pause
    } else {
        Icon::Play
    };
    let capsule = glass_panel(mark::DOCK, 32.0, Variant::Regular)
        .key("dock")
        .role("region")
        .label("Trình phát")
        .w_full()
        .max_w(max_w)
        .h(HEIGHT)
        .child(
            row()
                .w_full()
                .h_full()
                .pl(8.0)
                .pr(12.0)
                .gap(8.0)
                .center_y()
                .child(info)
                .child(
                    control("dock-prev", "Bài trước", Icon::Previous, false, t)
                        .on_press(|s: &mut State| s.previous()),
                )
                .child(
                    control("dock-play", toggle_label, toggle_icon, true, t)
                        .on_press(|s: &mut State| s.toggle()),
                )
                .child(
                    control("dock-next", "Bài tiếp theo", Icon::Next, false, t)
                        .on_press(|s: &mut State| s.next()),
                )
                // The way into relax mode (`title="Chế độ thư giãn (T)"`).
                .child(relax_button(t)),
        )
        .child(progress(s, t));
    el().key("dock-wrap")
        .pin(Some(12.0), None, Some(12.0), Some(16.0))
        .h(HEIGHT)
        .center()
        // Transform only, as on the web: fading would cut the glass off from its backdrop.
        .transition(rune::Transition::offset(0.0, 120.0).fade_last(0.01))
        .transition_motion(motion::rise(), motion::rise())
        .child(capsule)
}

/// `size-10 rounded-full`: a quiet control, or the filled one in the middle.
fn control(key: &'static str, label: &'static str, which: Icon, primary: bool, t: &Theme) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .fill(if primary { t.text } else { Color::TRANSPARENT })
        .hover_fill(if primary { t.text } else { t.press })
        .press_scale(0.9)
        .press_motion(motion::snappy(), motion::snappy())
        .child(icon(
            which,
            20.0,
            if primary { t.on_accent } else { t.text },
        ))
}

/// The way into relax mode, quiet beside the transport (`text-ink-2`).
fn relax_button(t: &Theme) -> El {
    el().key("dock-relax")
        .role("button")
        .label("Chế độ thư giãn")
        .help("Chế độ thư giãn (T)")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .hover_fill(t.press)
        .press_scale(0.9)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(|s: &mut State| {
            let origin = s.relax.origin();
            crate::relax::enter(s, origin);
        })
        .child(super::controls::symbol(
            super::controls::Sym::Sofa,
            20.0,
            t.text2,
        ))
}

/// The thin line along the bottom (`inset-x-9 bottom-1.5 h-0.5`).
fn progress(s: &State, t: &Theme) -> El {
    let d = s.playback.duration();
    let frac = if d > 0.0 {
        (s.playback.time() / d).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    el().pin(Some(36.0), None, Some(36.0), Some(6.0))
        .h(2.0)
        .radius(1.0)
        .clip_rounded(1.0)
        .fill(t.hover)
        .a11y_hidden()
        .child(
            el().h_full()
                .w_frac(frac)
                .radius(1.0)
                .fill(t.accent)
                .motion(rune::Spring::new(0.3, 0.0)),
        )
}
