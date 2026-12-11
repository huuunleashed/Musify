//! The settings button at the end of the nav capsule and the popover it opens
//! (`apps/web/src/features/settings/GlassSettings.tsx`): the way to the account, how the glass
//! looks, and the way to every setting. It sits over the window, not inside the capsule, so
//! its glass sees the page behind it and not only the capsule's own.

use rune::{Color, Cursor, El, HasPopup, Transition, Tx, col, el, row, text};

use super::controls::{Span, Sym, percent, range, segmented, sm_medium, symbol, xs};
use super::glass_panel;
use crate::app::{Route, State};
use crate::glass::{Mode, Variant, mark};
use crate::settings::glass::Transparency;
use crate::theme::{Theme, motion};

/// `w-[min(20rem,calc(100vw-1.5rem))]`, and `md:top-20`.
const WIDTH: f32 = 320.0;
const TOP: f32 = 80.0;

/// `size-10 rounded-full text-ink-2`, ink while its panel is open.
pub(super) fn button(s: &State) -> El {
    let t = &s.theme;
    let open = s.appearance.menu;
    el().key("settings-button")
        .role("button")
        .label("Cài đặt")
        .help("Cài đặt")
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
        .on_press(|s: &mut State| {
            s.appearance.menu = !s.appearance.menu;
            s.account_menu = false;
        })
        .child(symbol(
            Sym::SlidersHorizontal,
            18.0,
            if open { t.text } else { t.text2 },
        ))
}

/// The panel, when the button has opened it.
pub(super) fn menu(s: &State, window: (f32, f32)) -> Option<El> {
    if !s.appearance.menu {
        return None;
    }
    let t = &s.theme;
    let name = match &s.account.user {
        Some(user) => crate::account::model::display_name(user),
        None => "Đăng nhập hoặc đăng ký".to_owned(),
    };
    let (transparency, clarity, lens, note) = glass_controls(s, "menu");
    let panel = glass_panel(mark::SETTINGS_MENU, 28.0, Variant::Panel)
        .key("settings-menu")
        .role("dialog")
        .label("Hiệu ứng kính")
        .w((window.0 - 24.0).min(WIDTH))
        .modal(true, |s: &mut State| s.appearance.menu = false)
        // The web's popovers appear and go at once; a fading pane would lose its backdrop.
        .transition(Transition::none())
        .child(
            col()
                .w_full()
                .padding(20.0)
                .gap(16.0)
                .child(link(
                    t,
                    "settings-menu-account",
                    &name,
                    Sym::UserRound,
                    |s: &mut State, tx: &mut Tx| {
                        s.appearance.menu = false;
                        s.go(Route::Account, tx);
                    },
                ))
                // `GlassSettings`: the page of notices (the web shows it where the bell is hidden;
                // the client's window always has the bell, but the page is reached from here),
                // then "Quản trị" for admins.
                .children(super::notices::menu_link(s))
                .children(super::admin::menu_link(s))
                .child(relax_row(t))
                .child(transparency)
                .child(clarity)
                .child(lens)
                .child(note)
                .child(link(
                    t,
                    "settings-menu-all",
                    "Tất cả cài đặt",
                    Sym::SlidersHorizontal,
                    |s: &mut State, tx: &mut Tx| {
                        s.appearance.menu = false;
                        s.go(Route::Settings, tx);
                    },
                )),
        );
    Some(
        crate::glass::host(row())
            .key("settings-menu-layer")
            .pin(Some(0.0), Some(TOP), Some(0.0), None)
            .justify_center()
            .child(panel),
    )
}

/// "Chế độ thư giãn": the screen of widgets, which opens as a circle from this row. The key that
/// does the same is shown at its end.
fn relax_row(t: &Theme) -> El {
    row()
        .key("settings-menu-relax")
        .role("button")
        .label("Chế độ thư giãn")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(16.0)
        .fill(t.hover)
        .hover_fill(t.press)
        .on_press(|s: &mut State| {
            s.appearance.menu = false;
            let origin = s.relax.origin();
            crate::relax::enter(s, origin);
        })
        .child(symbol(Sym::Sofa, 16.0, t.text2))
        .child(
            text("Chế độ thư giãn")
                .font(sm_medium())
                .color(t.text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        // `kbd`: `rounded-md bg-wash px-1.5 text-xs text-ink-3`.
        .child(
            el().px(6.0)
                .radius(6.0)
                .fill(t.hover)
                .a11y_hidden()
                .child(text("T").font(xs()).color(t.text3)),
        )
}

/// `flex min-h-11 items-center gap-3 rounded-2xl bg-wash px-3 text-sm font-medium`.
fn link(
    t: &Theme,
    key: &str,
    label: &str,
    which: Sym,
    go: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    row()
        .key(key.to_owned())
        .role("link")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(16.0)
        .fill(t.hover)
        .hover_fill(t.press)
        .on_press(go)
        .child(symbol(which, 16.0, t.text2))
        .child(
            text(label.to_owned())
                .font(sm_medium())
                .color(t.text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(symbol(Sym::ChevronRight, 16.0, t.text3))
}

/// What the glass setting says in each tier (`GLASS_NOTE`). Without the lens the web says the
/// browser cannot refract; the client can, so it says the lens is off.
pub fn glass_note(mode: Mode) -> &'static str {
    match mode {
        Mode::Refract => "Đang khúc xạ hình nền qua viền kính.",
        Mode::Frost => "Kính hiển thị dạng mờ, không khúc xạ.",
        Mode::Solid => "Hiệu ứng trong suốt đang tắt.",
    }
}

fn set_transparency(s: &mut State, v: Transparency) {
    s.settings.set_transparency(v);
}

fn set_clarity(s: &mut State, v: f32) {
    s.settings.set_clarity(v);
}

fn set_lens(s: &mut State, on: bool) {
    s.settings.set_refraction(on);
}

/// The three glass controls and the note under them, as the popover and the settings page both
/// have them. `prefix` keeps the keys of one place apart from the other's.
pub(super) fn glass_controls(s: &State, prefix: &str) -> (El, El, El, El) {
    let t = &s.theme;
    let g = &s.settings.glass;
    let mode = s.appearance.glass_mode(&s.settings);
    let transparency = segmented(
        t,
        &format!("{prefix}-glass-transparency"),
        "Độ trong suốt",
        g.transparency,
        &[
            (Transparency::System, "system", "Theo hệ thống"),
            (Transparency::On, "on", "Bật"),
            (Transparency::Off, "off", "Tắt"),
        ],
        set_transparency,
    );
    let clarity = range(
        t,
        &format!("{prefix}-glass-clarity"),
        "Độ trong của kính",
        ("Đục", "Trong"),
        g.clarity,
        Span::UNIT,
        percent(g.clarity),
        mode != Mode::Solid,
        set_clarity,
    );
    let lens = segmented(
        t,
        &format!("{prefix}-glass-lens"),
        "Thấu kính",
        g.refraction,
        &[(true, "on", "Khúc xạ"), (false, "off", "Kính mờ")],
        set_lens,
    );
    let note = text(glass_note(mode))
        .key(format!("{prefix}-glass-note"))
        .font(xs())
        .color(t.text3)
        .wrap()
        .w_full();
    (transparency, clarity, lens, note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tier_of_the_glass_has_its_note() {
        assert_eq!(
            glass_note(Mode::Refract),
            "Đang khúc xạ hình nền qua viền kính."
        );
        assert_eq!(glass_note(Mode::Solid), "Hiệu ứng trong suốt đang tắt.");
        assert_ne!(glass_note(Mode::Frost), glass_note(Mode::Refract));
    }
}
