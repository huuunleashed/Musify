//! The back control. The web app has none of its own because the browser's is there; a window
//! has no browser chrome, so a glass button at the titlebar's left end takes that place, shown
//! once there is a page to go back to. The mouse's back button and Alt+Left do the same.

use rune::{Cursor, El, el};

use super::glass_panel;
use crate::app::State;
use crate::glass::{Variant, mark};
use crate::theme::motion;
use crate::ui::{Icon, icon};

/// The nav capsule's height, so the two sit on one line.
const SIZE: f32 = 52.0;

pub fn back(s: &State) -> El {
    if !s.can_go_back() {
        return el().key("nav-back-none");
    }
    let t = &s.theme;
    el().key("nav-back-wrap")
        .pin(Some(16.0), Some((super::TITLEBAR - SIZE) / 2.0), None, None)
        .size(SIZE, SIZE)
        .child(
            glass_panel(mark::BACK, SIZE / 2.0, Variant::Regular)
                .key("nav-back")
                .role("button")
                .label("Quay lại")
                .help("Quay lại (Alt+←)")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(SIZE, SIZE)
                .center()
                .press_scale(0.92)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(|s: &mut State| {
                    s.back();
                })
                .child(
                    el().size(SIZE, SIZE)
                        .radius(SIZE / 2.0)
                        .center()
                        .hover_fill(t.hover)
                        .child(icon(Icon::Back, 20.0, t.text)),
                ),
        )
}
