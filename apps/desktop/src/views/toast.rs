//! The toast layer (`Toasts` in `design/toast.tsx`): the current toast, centred under the nav,
//! announced to screen readers without taking focus.

use rune::{El, LiveRegion, Shadow, Spring, SpringPair, Transition, oklcha, row, text};

use crate::app::State;
use crate::theme::font;

/// `toast-in 260ms var(--ease-spring)`: it drops 12 pt into place and grows from 94 %, with a
/// little overshoot. It leaves at once, as the web's does.
fn entrance() -> Transition {
    const SPRING: Spring = Spring::new(0.3, 0.2);
    Transition::asymmetric(
        Transition::offset(0.0, -12.0)
            .combined(Transition::scale(0.94))
            .combined(Transition::opacity())
            .springs(SpringPair::new(SPRING, SPRING)),
        Transition::none(),
    )
}

pub fn toast(s: &State) -> Option<El> {
    let t = &s.theme;
    let toast = s.toast.current()?;
    Some(
        row()
            .key("toast-layer")
            .pin(Some(0.0), Some(80.0), Some(0.0), None)
            .px(16.0)
            .justify_center()
            .role("status")
            .live_region(LiveRegion::Polite)
            .child(
                // `rounded-full bg-ink px-4 py-2 text-sm font-medium text-on-ink`.
                text(toast.text.clone())
                    .key(format!("toast-{}", toast.seq))
                    .font(font::medium())
                    .color(t.on_accent)
                    .px(16.0)
                    .py(8.0)
                    .radius(20.0)
                    .fill(t.text)
                    .box_shadow(Shadow {
                        y: 10.0,
                        blur: 30.0,
                        spread: -10.0,
                        color: oklcha(0.0, 0.0, 0.0, 0.7),
                        ..Default::default()
                    })
                    .transition(entrance()),
            ),
    )
}
