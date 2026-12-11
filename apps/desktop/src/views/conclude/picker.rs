//! The choice of what to look back on (`Picker` in `ConcludePage.tsx`): a glass capsule with a
//! switch between a month and a year, and the list of months or years to pick from. An admin's
//! preview has no choice: its capsule says whose year it is.

use rune::{Align, Cursor, El, ScrollSpec, Side, TextStyle, Transition, Tx, col, el, row, text};

use super::mark;
use crate::app::{Route, State};
use crate::conclude::periods::{self, Level, Period, Zone};
use crate::conclude::{Story, current_period};
use crate::glass::Variant;
use crate::theme::{font, motion};
use crate::views::admin::ui::{Glyph, glyph};
use crate::views::glass_panel;

/// The key the list hangs from.
const FIELD: &str = "conclude-period";

/// Switching level keeps the year: a month's year, or a year's last finished month.
fn switch(s: &mut State, to: Level) {
    let now = crate::browse::now_ms();
    let period = current_period(s);
    if Level::of(period) == to {
        return;
    }
    let year = periods::year_of(period);
    let next = match to {
        Level::Year => Period::Year(year),
        Level::Month => periods::month_for_year(year, now, Zone::Local),
    };
    crate::conclude::pick(s, next);
}

/// "Tháng | Năm" and the choice under it.
pub(super) fn picker(s: &State, _: &Story) -> El {
    let t = &s.theme;
    let period = current_period(s);
    let level = Level::of(period);
    let open = s.conclude.choices_open;
    let toggle = |key: &'static str, label: &'static str, which: Level| {
        let on = level == which;
        el().key(key)
            .role("button")
            .label(label)
            .checked(on)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .h(36.0)
            .px(14.0)
            .radius(18.0)
            .center()
            .fill(if on { t.text } else { rune::Color::TRANSPARENT })
            .hover_fill(if on { t.text } else { t.hover })
            .press_scale(0.96)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(move |s: &mut State| switch(s, which))
            .child(
                text(label)
                    .font(font::strong())
                    .color(if on { t.on_accent } else { t.text2 }),
            )
    };
    let field = row()
        .key(FIELD)
        .role("combobox")
        .label(format!(
            "Chọn {}",
            if level == Level::Year {
                "năm"
            } else {
                "tháng"
            }
        ))
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(36.0)
        .px(12.0)
        .gap(6.0)
        .center_y()
        .radius(18.0)
        .fill(if open {
            t.hover
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(t.hover)
        .on_press(|s: &mut State| s.conclude.choices_open = !s.conclude.choices_open)
        .child(
            text(periods::label(period))
                .font(font::strong())
                .color(t.text),
        )
        .child(glyph(Glyph::ChevronDown, 14.0, t.text2));
    glass_panel(mark::PICKER, 24.0, Variant::Regular)
        .key("conclude-picker")
        .h(44.0)
        .child(
            row()
                .h_full()
                .padding(4.0)
                .gap(4.0)
                .center_y()
                .child(
                    row()
                        .role("group")
                        .label("Cấp tổng kết")
                        .gap(2.0)
                        .child(toggle("conclude-level-month", "Tháng", Level::Month))
                        .child(toggle("conclude-level-year", "Năm", Level::Year)),
                )
                .child(field),
        )
}

/// What an admin's preview says where the choice would be: whose it is, and the way back.
pub(super) fn preview_pill(s: &State, story: &Story) -> El {
    let t = &s.theme;
    let words = format!(
        " · Xem trước {}",
        periods::label(story.report.period).to_lowercase()
    );
    glass_panel(mark::PICKER, 22.0, Variant::Regular)
        .key("conclude-preview")
        .h(44.0)
        .child(
            row()
                .h_full()
                .px(16.0)
                .center_y()
                .child(
                    text("Quản trị")
                        .key("conclude-to-admin")
                        .role("link")
                        .label("Quản trị")
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .font(font::strong())
                        .color(t.text)
                        .text_decoration(rune::TextDecoration::underline(0.."Quản trị".len()))
                        .on_press(|s: &mut State, tx: &mut Tx| {
                            s.go(Route::Admin(crate::admin::Tab::Conclude), tx)
                        }),
                )
                .child(text(words).font(font::strong()).color(t.text)),
        )
}

/// The list under the capsule: every choice of the level, the one on show marked.
pub(super) fn choices(s: &State) -> Option<El> {
    if !s.conclude.choices_open || s.conclude.story().is_none_or(|st| st.owner.is_some()) {
        return None;
    }
    let t = &s.theme;
    let now = crate::browse::now_ms();
    let period = current_period(s);
    let mut list = col().w_full();
    for choice in periods::choices(Level::of(period), now, Zone::Local) {
        let on = choice == period;
        let label = periods::label(choice);
        list = list.child(
            row()
                .key(format!("conclude-choice-{}", periods::key(choice)))
                .role("option")
                .label(label.clone())
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .min_h(40.0)
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .radius(12.0)
                .center_y()
                .fill(if on {
                    t.hover
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover_fill(t.press)
                .on_press(move |s: &mut State| crate::conclude::pick(s, choice))
                .child(
                    text(label)
                        .font(TextStyle::new(16.0, 400.0))
                        .color(t.text)
                        .grow(1.0)
                        .shrink(),
                )
                .child(if on {
                    glyph(Glyph::Check, 16.0, t.text2)
                } else {
                    el().size(16.0, 16.0)
                }),
        );
    }
    Some(
        glass_panel(mark::CHOICES, 20.0, Variant::Panel)
            .key("conclude-choices")
            .role("listbox")
            .label("Chọn thời gian")
            .w(224.0)
            .anchored_fit(FIELD, Side::Bottom, Align::Start, 6.0)
            .modal(true, |s: &mut State| s.conclude.choices_open = false)
            .transition(Transition::opacity())
            .child(
                col()
                    .key("conclude-choices-list")
                    .w_full()
                    .max_h(320.0)
                    .min_h(0.0)
                    .padding(6.0)
                    .scroll(ScrollSpec::default())
                    .child(list),
            ),
    )
}
