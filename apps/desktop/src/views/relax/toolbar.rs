//! The toolbar over relax mode (`Toolbar` in `RelaxMode.tsx`): "Sắp xếp", the backdrop's
//! switch, the player and "Thoát"; while arranging, "Thêm tiện ích", "Bố cục mẫu" and "Xong".
//! It slides away when nothing has moved for a while. On the web it sits at the right; here the
//! window's caption buttons are there, so it takes the nav capsule's place at the top middle,
//! inside the titlebar band that still moves the window.

use rune::{Color, El, HasPopup, Transition, Tx, el, row, text};

use super::icons::{Glyph, glyph};
use super::{TOOLBAR_MARK, pointer};
use crate::app::State;
use crate::glass::Variant;
use crate::relax::{self, Menu};
use crate::theme::{font, motion};
use crate::views::{TITLEBAR, glass_panel};

/// How far up the toolbar goes to be out of sight (`y: -96`).
const AWAY: f32 = -96.0;
/// The hint's room: it shows from the web's `lg` up.
const LG: f32 = 1024.0;

/// A button on the toolbar (`h-10 rounded-full px-3.5 text-sm font-semibold hover:bg-wash`).
fn button(
    s: &State,
    key: &str,
    label: &str,
    which: Option<Glyph>,
    shown: Option<&str>,
    colour: Color,
) -> El {
    let t = &s.theme;
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(pointer(s))
        .h(40.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .radius(20.0)
        .hover_fill(t.hover)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy());
    if let Some(which) = which {
        b = b.child(glyph(which, 16.0, colour));
    }
    if let Some(words) = shown {
        b = b.child(text(words.to_owned()).font(font::strong()).color(t.text));
    }
    b
}

/// The ink-filled button that ends it: "Thoát", "Xong".
fn finish(s: &State, key: &str, label: &str, which: Glyph) -> El {
    let t = &s.theme;
    row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(pointer(s))
        .h(40.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .radius(20.0)
        .fill(t.text)
        .hover_brightness(0.92)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .child(glyph(which, 16.0, t.on_accent))
        .child(
            text(label.to_owned())
                .font(font::strong())
                .color(t.on_accent),
        )
}

/// The band along the top with the toolbar in it.
pub fn band(s: &State, window_w: f32) -> El {
    let r = &s.relax;
    let t = &s.theme;
    let hidden = r.idle && !s.now_playing.open;
    let mut items = row().gap(2.0).center_y();
    if r.editing {
        items = items
            .child(
                button(
                    s,
                    "rx-add",
                    "Thêm tiện ích",
                    Some(Glyph::Plus),
                    Some("Thêm tiện ích"),
                    t.text,
                )
                .has_popup(HasPopup::Menu)
                .expanded(r.menu == Menu::Add)
                .on_press(|s: &mut State| toggle(s, Menu::Add)),
            )
            .child(
                button(
                    s,
                    "rx-presets",
                    "Bố cục mẫu",
                    Some(Glyph::LayoutTemplate),
                    Some("Bố cục mẫu"),
                    t.text,
                )
                .has_popup(HasPopup::Menu)
                .expanded(r.menu == Menu::Presets)
                .on_press(|s: &mut State| toggle(s, Menu::Presets)),
            );
        if window_w >= LG {
            items = items.child(
                text("Kéo để di chuyển · kéo góc để đổi cỡ")
                    .font(crate::theme::font::small())
                    .color(t.text2)
                    .px(8.0)
                    .a11y_hidden(),
            );
        }
        items = items.child(finish(s, "rx-done", "Xong", Glyph::Check).on_press(
            |s: &mut State| {
                s.relax.editing = false;
                s.relax.menu = Menu::Closed;
                s.relax.touch();
            },
        ));
    } else {
        let player = r.store.backdrop == relax::store::Backdrop::Player;
        items = items
            .child(
                button(
                    s,
                    "rx-arrange",
                    "Sắp xếp tiện ích",
                    Some(Glyph::LayoutDashboard),
                    Some("Sắp xếp"),
                    t.text,
                )
                .on_press(|s: &mut State| {
                    s.relax.editing = true;
                    s.relax.touch();
                }),
            )
            .child(
                button(
                    s,
                    "rx-backdrop-switch",
                    "Nền đổi màu theo bài hát",
                    Some(Glyph::Palette),
                    None,
                    if player { t.accent } else { t.text },
                )
                .checked(player)
                .help(if player {
                    "Nền theo bài hát"
                } else {
                    "Nền ứng dụng"
                })
                .on_press(|s: &mut State| {
                    let next = s.relax.store.backdrop.toggled();
                    s.relax.store.set_backdrop(next);
                }),
            );
        if s.playback.current().is_some() {
            items = items.child(
                button(
                    s,
                    "rx-open-player",
                    "Mở trình phát",
                    Some(Glyph::Maximize2),
                    None,
                    t.text,
                )
                .on_press(|s: &mut State, tx: &mut Tx| crate::now_playing::open(s, tx)),
            );
        }
        items = items.child(
            finish(s, "rx-leave", "Thoát", Glyph::X)
                .on_press(|s: &mut State| relax::leave(s, s.relax.origin())),
        );
    }
    let capsule = glass_panel(TOOLBAR_MARK, 24.0, Variant::Regular)
        .key("rx-toolbar")
        .role("toolbar")
        .label("Chế độ thư giãn")
        .padding(4.0)
        .child(items);
    // Moved, never faded: it is glass.
    let capsule = capsule
        .offset(0.0, if hidden { AWAY } else { 0.0 })
        .offset_motion(motion::rise())
        .transition(Transition::offset(0.0, AWAY).fade_last(0.01))
        .transition_motion(motion::rise(), motion::rise());
    el().key("rx-titlebar")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(TITLEBAR)
        .window_drag()
        .center()
        .child(capsule)
}

fn toggle(s: &mut State, menu: Menu) {
    s.relax.menu = if s.relax.menu == menu {
        Menu::Closed
    } else {
        menu
    };
}
