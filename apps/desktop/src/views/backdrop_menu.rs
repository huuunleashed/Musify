//! The Now Playing sheet's two settings buttons and what the settings page shares with them: the
//! backdrop's style, tempo and strength ("Hiệu ứng nền", `apps/web/src/player/
//! BackdropControls.tsx`) and the typeface lyrics are set in (`LyricFontControls.tsx`).

use rune::{Color, Cursor, El, HasPopup, Transition, col, el, row, text};

use super::controls::{Span, Sym, range, sm_medium, symbol, xs, xs_medium};
use super::glass_panel;
use crate::app::State;
use crate::glass::{Variant, mark};
use crate::settings::lyric_font::{FACES, LyricFont};
use crate::settings::motion::{PlayerBackdrop, SPEED_RANGE, STRENGTH_RANGE};
use crate::theme::{Theme, font, motion};

/// `sm:w-[23rem]`: a wide popover.
const WIDTH: f32 = 368.0;

/// The styles this client draws, in the web's order, with what each says
/// (`STYLES`). "Theo nhịp" follows the music's spectrum, which the client does not analyse yet,
/// so it is not offered.
const STYLES: [(PlayerBackdrop, &str, &str); 3] = [
    (
        PlayerBackdrop::Aurora,
        "Hào quang",
        "Các mảng màu trôi và thở chậm.",
    ),
    (
        PlayerBackdrop::Flow,
        "Lưu chuyển",
        "Một vòng màu xoay chậm phía sau.",
    ),
    (
        PlayerBackdrop::Still,
        "Tĩnh",
        "Màu của ảnh bìa, không chuyển động.",
    ),
];

/// What a choice the client cannot draw stands for on the buttons: "Theo nhịp", synced from the
/// web, shows "Hào quang", which is what is drawn.
fn shown_style(style: PlayerBackdrop) -> PlayerBackdrop {
    match style {
        PlayerBackdrop::Pulse => PlayerBackdrop::Aurora,
        other => other,
    }
}

/// `1,5×`.
fn speed_label(value: f32) -> String {
    format!("{value:.1}×").replace('.', ",")
}

fn set_style(s: &mut State, v: PlayerBackdrop) {
    s.settings.set_player_backdrop(v);
}

fn set_speed(s: &mut State, v: f32) {
    s.settings.set_speed(v);
}

fn set_strength(s: &mut State, v: f32) {
    s.settings.set_strength(v);
}

/// Style, tempo and strength of the player's backdrop (`PlayerBackdropControls`).
pub(super) fn player_backdrop_controls(s: &State, prefix: &str, width: f32) -> El {
    let t = &s.theme;
    let m = &s.settings.motion;
    let reduced = s.appearance.reduced;
    let chosen = shown_style(m.player);
    // `grid-cols-2 gap-1.5`.
    let half = ((width - 6.0) / 2.0).floor();
    let mut grid = row().w_full().flex_wrap().gap(6.0).mt(6.0);
    for (style, label, _) in STYLES {
        let on = chosen == style;
        grid = grid.child(
            el().key(format!("{prefix}-style-{}", style.key()))
                .role("button")
                .label(label)
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w(half)
                .h(40.0)
                .px(12.0)
                .radius(16.0)
                .center()
                .fill(if on { t.text } else { t.hover })
                .hover_fill(if on { t.text } else { t.press })
                .on_press(move |s: &mut State| set_style(s, style))
                .child(
                    text(label)
                        .font(sm_medium())
                        .color(if on { t.on_accent } else { t.text }),
                ),
        );
    }
    let hint = if reduced {
        "Đang giảm chuyển động, nên nền đứng yên. Đổi trong Cài đặt › Chuyển động."
    } else {
        STYLES
            .iter()
            .find(|(style, _, _)| *style == chosen)
            .map_or("", |(_, _, hint)| hint)
    };
    col()
        .key(format!("{prefix}-backdrop"))
        .w_full()
        .gap(16.0)
        .child(
            col()
                .role("group")
                .label("Kiểu nền trình phát")
                .w_full()
                .child(text("Kiểu nền trình phát").font(xs()).color(t.text2))
                .child(grid)
                .child(
                    text(hint)
                        .key(format!("{prefix}-style-hint"))
                        .font(xs())
                        .color(t.text2)
                        .wrap()
                        .w_full()
                        .mt(8.0),
                ),
        )
        .child(range(
            t,
            &format!("{prefix}-speed"),
            "Tốc độ",
            ("Chậm", "Nhanh"),
            m.speed,
            Span {
                min: SPEED_RANGE.0,
                max: SPEED_RANGE.1,
                step: 0.1,
            },
            speed_label(m.speed),
            chosen != PlayerBackdrop::Still && !reduced,
            set_speed,
        ))
        .child(range(
            t,
            &format!("{prefix}-strength"),
            "Độ đậm màu",
            ("Nhạt", "Đậm"),
            m.strength,
            Span {
                min: STRENGTH_RANGE.0,
                max: STRENGTH_RANGE.1,
                step: 0.05,
            },
            super::controls::percent(m.strength),
            true,
            set_strength,
        ))
}

/// The lyric faces side by side, each written in itself (`LyricFontPicker`).
pub(super) fn lyric_font_picker(s: &State, prefix: &str, width: f32) -> El {
    let t = &s.theme;
    let chosen = s.settings.lyric_font;
    // `repeat(auto-fill, minmax(6.5rem, 1fr))` with a 6 pt gap.
    let columns = (((width + 6.0) / (104.0 + 6.0)).floor() as usize).max(1);
    let each = (width - 6.0 * (columns as f32 - 1.0)) / columns as f32;
    let mut grid = row().w_full().flex_wrap().gap(6.0).mt(6.0);
    for face in FACES.iter() {
        let on = chosen == face.value;
        let value = face.value;
        grid = grid.child(
            col()
                .key(format!("{prefix}-font-{}", face.key))
                .role("button")
                .label(face.label)
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w(each.floor())
                .min_h(64.0)
                .px(12.0)
                .py(8.0)
                .justify_center()
                .radius(16.0)
                .fill(if on { t.text } else { t.hover })
                .hover_fill(if on { t.text } else { t.press })
                .on_press(move |s: &mut State| s.settings.set_lyric_font(value))
                .child(
                    text("Aa")
                        .font(face.sample())
                        .color(if on { t.on_accent } else { t.text })
                        .a11y_hidden(),
                )
                .child(
                    text(face.label)
                        .font(xs_medium())
                        .color(if on { t.on_accent } else { t.text })
                        .mt(4.0),
                ),
        );
    }
    col()
        .key(format!("{prefix}-fonts"))
        .role("group")
        .label("Phông chữ lời bài hát")
        .w_full()
        .child(text("Phông chữ lời bài hát").font(xs()).color(t.text2))
        .child(grid)
}

// ---------------------------------------------------------------- the sheet's buttons

/// `grid size-10 place-items-center rounded-full text-ink-3`, with a glass popover under it
/// (`BackdropButton`, `LyricFontButton`).
#[allow(clippy::too_many_arguments)]
fn button(
    t: &Theme,
    key: &str,
    label: &str,
    which: Sym,
    open: bool,
    tone: Color,
    toggle: fn(&mut State),
    popover: Option<El>,
) -> El {
    let mut wrap = el().key(format!("{key}-wrap")).child(
        el().key(key.to_owned())
            .role("button")
            .label(label.to_owned())
            .help(label.to_owned())
            .has_popup(HasPopup::Dialog)
            .expanded(open)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .size(40.0, 40.0)
            .radius(20.0)
            .center()
            .fill(if open { t.press } else { Color::TRANSPARENT })
            .hover_fill(t.press)
            .press_scale(0.92)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(toggle)
            .child(symbol(which, 20.0, tone)),
    );
    if let Some(popover) = popover {
        wrap = wrap.child(popover);
    }
    wrap
}

/// A popover hung under its button, right edges level (`Popover`, `wide`).
fn popover(mark: u32, key: &str, label: &str, close: fn(&mut State), body: El) -> El {
    glass_panel(mark, 24.0, Variant::Panel)
        .key(key.to_owned())
        .role("dialog")
        .label(label.to_owned())
        .pin(None, Some(48.0), Some(0.0), None)
        .w(WIDTH)
        .raise()
        .modal(true, move |s: &mut State| close(s))
        // The web's popovers appear and go at once; a fading pane would lose its backdrop.
        .transition(Transition::none())
        // `p-2` around a `p-3` body.
        .child(col().w_full().padding(20.0).child(body))
}

fn toggle_backdrop(s: &mut State) {
    let np = &mut s.now_playing;
    np.backdrop_open = !np.backdrop_open;
    np.font_open = false;
    np.sleep_open = false;
}

fn close_backdrop(s: &mut State) {
    s.now_playing.backdrop_open = false;
}

fn toggle_font(s: &mut State) {
    let np = &mut s.now_playing;
    np.font_open = !np.font_open;
    np.backdrop_open = false;
    np.sleep_open = false;
}

fn close_font(s: &mut State) {
    s.now_playing.font_open = false;
}

/// "Hiệu ứng nền": the first of the sheet's icon buttons.
pub(super) fn backdrop_button(s: &State) -> El {
    let t = &s.theme;
    let open = s.now_playing.backdrop_open;
    let body = open.then(|| {
        popover(
            mark::BACKDROP_MENU,
            "np-effects-menu",
            "Hiệu ứng nền",
            close_backdrop,
            col()
                .w_full()
                .child(
                    text("Hiệu ứng nền")
                        .font(font::display_face(18.0, 700.0).lh(28.0))
                        .color(t.text)
                        .role("heading")
                        .level(2),
                )
                .child(player_backdrop_controls(s, "np", WIDTH - 40.0).mt(12.0)),
        )
    });
    button(
        t,
        "np-effects",
        "Hiệu ứng nền",
        Sym::Sparkles,
        open,
        t.text3,
        toggle_backdrop,
        body,
    )
}

/// The lyric typeface, beside the tabs while the lyrics show.
pub(super) fn font_button(s: &State) -> El {
    let t = &s.theme;
    let open = s.now_playing.font_open;
    let body = open.then(|| {
        popover(
            mark::LYRIC_FONT_MENU,
            "np-font-menu",
            "Phông chữ lời bài hát",
            close_font,
            lyric_font_picker(s, "np", WIDTH - 40.0),
        )
    });
    button(
        t,
        "np-font",
        "Phông chữ lời bài hát",
        Sym::Type,
        open,
        t.text2,
        toggle_font,
        body,
    )
}

/// Its face, for the lyrics to be set in.
pub fn face(s: &State) -> &'static crate::settings::lyric_font::Face {
    LyricFont::face(s.settings.lyric_font)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_reads_with_a_comma_and_a_cross() {
        assert_eq!(speed_label(1.0), "1,0×");
        assert_eq!(speed_label(0.5), "0,5×");
        assert_eq!(speed_label(2.0), "2,0×");
        assert_eq!(speed_label(1.3), "1,3×");
    }

    #[test]
    fn a_style_the_client_cannot_draw_shows_as_the_default() {
        assert_eq!(shown_style(PlayerBackdrop::Pulse), PlayerBackdrop::Aurora);
        assert_eq!(shown_style(PlayerBackdrop::Flow), PlayerBackdrop::Flow);
        // Every style offered has a word and a hint.
        for (style, label, hint) in STYLES {
            assert!(!label.is_empty() && !hint.is_empty(), "{style:?}");
        }
    }
}
