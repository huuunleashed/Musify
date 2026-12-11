//! Tổng quan (`apps/web/src/features/admin/Overview.tsx`): the accounts and listening in four
//! figures, and who listened how much.

use rune::{Cursor, El, GridTrack, Tx, col, el, row, text};

use super::ui::{
    self, Glyph, Lead, base, button_with, detail, figure, meter, placeholder, section, sm,
    sm_semibold, status_badge, tabular, xs_semibold,
};
use super::{LG, avail};
use crate::account::model::{format_count, format_when};
use crate::admin::model::{self, Dashboard, ManagedUser};
use crate::admin::{self, Tab};
use crate::app::State;
use crate::theme::Theme;

pub fn overview(s: &State, width: f32) -> El {
    let t = &s.theme;
    let query = &s.admin.dashboard;
    if let Some(error) = &query.error {
        return crate::ui::error_notice(
            "admin-overview-error",
            "Không tải được số liệu",
            error,
            t,
            |s: &mut State| admin::retry(s, Tab::Overview),
        );
    }
    let Some(data) = &query.data else {
        return placeholder(t, 256.0, 24.0);
    };
    col()
        .key("admin-overview")
        .w_full()
        .gap(56.0)
        .child(
            col()
                .w_full()
                .child(totals(t, data, width))
                .child(refresh_line(s, data)),
        )
        .child(section(
            t,
            "admin-listeners",
            "Nghe nhạc theo người dùng",
            listeners(s, &data.listeners, width),
        ))
}

/// `Totals`: four figures, two to a row on a narrow window.
fn totals(t: &Theme, data: &Dashboard, width: f32) -> El {
    let summary = &data.summary;
    let waiting = if summary.pending_requests > 0 {
        text("Mở danh sách duyệt")
            .key("admin-open-requests")
            .role("link")
            .label("Mở danh sách duyệt")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .font(sm_semibold())
            .color(t.warn)
            .text_decoration(rune::TextDecoration::underline(
                0.."Mở danh sách duyệt".len(),
            ))
            .self_start()
            .on_press(|s: &mut State| admin::open_tab(s, Tab::Requests))
    } else {
        detail(t, "Không có yêu cầu mới")
    };
    let figures = [
        figure(
            t,
            "Người dùng",
            &format_count(summary.total_users),
            Some(detail(
                t,
                format!("{} đang hoạt động", format_count(summary.approved_users)),
            )),
        ),
        figure(
            t,
            "Chờ duyệt",
            &format_count(summary.pending_requests),
            Some(waiting),
        ),
        figure(
            t,
            "Lượt nghe",
            &format_count(summary.total_plays),
            Some(detail(
                t,
                format!("{} bài khác nhau", format_count(summary.distinct_songs)),
            )),
        ),
        figure(
            t,
            "Thời gian nghe",
            &model::format_hours(summary.total_hours),
            Some(detail(t, "Mọi tài khoản")),
        ),
    ];
    let cols = if width >= LG { 4 } else { 2 };
    el().key("admin-totals")
        .w_full()
        .grid_columns(&vec![GridTrack::new(0.0, 1.0); cols])
        .gaps(32.0, 32.0)
        .children(figures)
}

/// "Số liệu lúc …" and "Tải lại": the figures are read from the database on every request;
/// this asks again.
fn refresh_line(s: &State, data: &Dashboard) -> El {
    let t = &s.theme;
    let busy = s.admin.forms.refreshing;
    let again = button_with(
        t,
        "admin-refresh",
        if busy {
            "Đang tải lại…"
        } else {
            "Tải lại"
        },
        if busy {
            Lead::Turning(Glyph::Refresh)
        } else {
            Lead::Still(Glyph::Refresh)
        },
        !busy,
        |s: &mut State, _: &mut Tx| admin::refresh(s),
    );
    row()
        .w_full()
        .mt(32.0)
        .gaps(8.0, 16.0)
        .flex_wrap()
        .center_y()
        .child(
            text(format!("Số liệu lúc {}", format_when(data.synced_at)))
                .font(sm())
                .color(t.text2),
        )
        .child(again)
}

/// Per-person listening (`Listeners`): a table, as the web's wide layout.
fn listeners(s: &State, listeners: &[ManagedUser], width: f32) -> El {
    let t = &s.theme;
    if listeners.is_empty() {
        return text("Chưa có ai nghe nhạc khi đã đăng nhập.")
            .font(base())
            .color(t.text2)
            .wrap();
    }
    let most = listeners
        .iter()
        .map(|u| u.total_plays)
        .max()
        .unwrap_or(0)
        .max(1) as f64;
    let tracks = columns(avail(width));
    let head = |label: &str, right: bool| {
        let cell = text(label.to_uppercase())
            .font(xs_semibold().tracking(0.6))
            .color(t.text3);
        if right {
            row().w_full().justify_end().child(cell)
        } else {
            row().w_full().child(cell)
        }
    };
    let mut table = col()
        .key("admin-listeners-table")
        .role("table")
        .w_full()
        .child(
            el().w_full()
                .grid_columns(&tracks)
                .gaps(0.0, 12.0)
                .pb(12.0)
                .child(head("Người dùng", false))
                .child(head("Trạng thái", false))
                .child(el().a11y_hidden())
                .child(head("Lượt nghe", true))
                .child(head("Bài khác nhau", true))
                .child(head("Thời gian", true))
                .child(head("Nghe gần nhất", true)),
        );
    for user in listeners {
        let right = |words: String, bold: bool, soft: bool| {
            row().w_full().justify_end().center_y().child(
                text(words)
                    .font(tabular(if bold { sm_semibold() } else { sm() }))
                    .color(if soft { t.text2 } else { t.text }),
            )
        };
        table = table.child(ui::rule(t)).child(
            el().key(format!("admin-listener-{}", user.id))
                .role("row")
                .w_full()
                .grid_columns(&tracks)
                .gaps(0.0, 12.0)
                .py(12.0)
                .child(ui::person(s, user))
                .child(row().center_y().child(status_badge(t, user.status)))
                .child(row().w_full().center_y().px(0.0).child(meter(
                    t,
                    user.total_plays as f64 / most * 100.0,
                    t.accent,
                )))
                .child(right(format_count(user.total_plays), true, false))
                .child(right(format_count(user.distinct_songs), false, false))
                .child(right(model::format_hours(user.total_hours), false, false))
                .child(right(format_when(user.last_played_at), false, true)),
        );
    }
    table
}

/// The table's columns: who, how they stand, a bar of their plays (`w-[22%]`), then four
/// figures, right-aligned.
fn columns(avail: f32) -> [GridTrack; 7] {
    // The bar gives way before the name does, in a window narrower than the web's table.
    let bar = (avail - 882.0).clamp(56.0, (avail * 0.22 - 12.0).max(56.0));
    [
        GridTrack::new(0.0, 1.0),
        GridTrack::fixed(96.0),
        GridTrack::fixed(bar),
        GridTrack::fixed(80.0),
        GridTrack::fixed(108.0),
        GridTrack::fixed(76.0),
        GridTrack::fixed(130.0),
    ]
}
