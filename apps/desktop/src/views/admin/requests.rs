//! Duyệt đăng ký (`apps/web/src/features/admin/Requests.tsx`): the sign-ups an admin approves
//! or refuses, filtered by how they stand.

use rune::{Cursor, El, GridTrack, Tx, col, el, row, text};

use super::ui::{
    Glyph, button, card, danger, field, input, person, placeholder, primary, problem, sm,
    sm_medium, status_badge, tabular,
};
use super::{LG, XXL};
use crate::account::model::format_when;
use crate::admin::model::{Filter, ManagedUser, Status};
use crate::admin::{self, Card, Tab};
use crate::app::State;
use crate::theme::Theme;

pub fn requests(s: &State, width: f32) -> El {
    let t = &s.theme;
    let query = &s.admin.users;
    if let Some(error) = &query.error {
        return crate::ui::error_notice(
            "admin-requests-error",
            "Không tải được danh sách",
            error,
            t,
            |s: &mut State| admin::retry(s, Tab::Requests),
        );
    }
    let Some(all) = &query.data else {
        return placeholder(t, 192.0, 24.0);
    };
    let filter = s.admin.forms.filter;
    let shown: Vec<&ManagedUser> = all.iter().filter(|u| filter.admits(u.status)).collect();

    let mut out = col()
        .key("admin-requests")
        .w_full()
        .child(filters(t, filter, all));
    if shown.is_empty() {
        let title = if filter == Filter::Pending {
            "Không có yêu cầu nào đang chờ"
        } else {
            "Không có ai ở đây"
        };
        return out.child(crate::ui::empty_state(
            "admin-requests-empty",
            title,
            "Người đăng ký từ trang Tài khoản sẽ xuất hiện ở mục Chờ duyệt.",
            t,
        ));
    }
    // `grid gap-4 lg:grid-cols-2 2xl:grid-cols-3`.
    let cols = if width >= XXL {
        3
    } else if width >= LG {
        2
    } else {
        1
    };
    let mut grid = el()
        .key("admin-request-list")
        .role("list")
        .w_full()
        .mt(24.0)
        .grid_columns(&vec![GridTrack::new(0.0, 1.0); cols])
        .gaps(16.0, 16.0);
    for user in shown {
        grid = grid.child(request(s, user));
    }
    out = out.child(grid);
    out
}

/// `role="group"` of pills: "Chờ duyệt (n)", "Đã từ chối (n)", "Đã duyệt (n)", "Tất cả (n)".
fn filters(t: &Theme, current: Filter, all: &[ManagedUser]) -> El {
    let mut group = row()
        .key("admin-request-filters")
        .role("group")
        .label("Lọc theo trạng thái")
        .w_full()
        .gap(8.0)
        .flex_wrap();
    for filter in Filter::EVERY {
        let on = filter == current;
        let label = format!("{} ({})", filter.label(), filter.count(all));
        group = group.child(
            el().key(format!("admin-filter-{}", filter.key()))
                .role("button")
                .label(label.clone())
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(16.0)
                .center()
                .radius(18.0)
                .fill(if on { t.text } else { t.hover })
                .hover_fill(if on { t.text } else { t.press })
                .on_press(move |s: &mut State| admin::set_filter(s, filter))
                .child(text(label).font(tabular(sm_medium())).color(if on {
                    t.on_accent
                } else {
                    t.text2
                })),
        );
    }
    group
}

/// One request (`Request`): who, when, what they wrote, and what an admin can do with it.
fn request(s: &State, user: &ManagedUser) -> El {
    let t = &s.theme;
    let none = Card::default();
    let state = s.admin.forms.cards.get(&user.id).unwrap_or(&none);
    let busy = state.approving || state.refusing;
    let mut body = card(t)
        .key(format!("admin-request-{}", user.id))
        .role("listitem")
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_start()
                .justify_between()
                .child(person(s, user).shrink().min_w(0.0))
                .child(status_badge(t, user.status)),
        )
        .child(
            text(format!("Gửi lúc {}", format_when(user.created_at)))
                .font(sm())
                .color(t.text3)
                .mt(12.0),
        );
    if !user.note.is_empty() {
        // `border-l-2 border-line pl-3 text-sm italic text-ink-2`.
        body = body.child(
            row()
                .w_full()
                .mt(12.0)
                .gap(12.0)
                .child(el().w(2.0).fill(t.line).a11y_hidden())
                .child(
                    text(user.note.clone())
                        .font(sm().italic())
                        .color(t.text2)
                        .wrap()
                        .shrink()
                        .min_w(0.0),
                ),
        );
    }
    if user.status == Status::Rejected && !user.reject_reason.is_empty() {
        body = body.child(
            text(format!("Lý do từ chối: {}", user.reject_reason))
                .font(sm())
                .color(t.text2)
                .wrap()
                .mt(12.0),
        );
    }

    let id = user.id.clone();
    if let Some(reason) = &state.reason {
        let (edit_id, submit_id, cancel_id) = (id.clone(), user.clone(), id.clone());
        let reason_field = input(
            t,
            reason,
            &format!("admin-request-reason-{id}"),
            "Lý do (không bắt buộc, người đăng ký sẽ thấy)",
        )
        .max_len(300)
        .on_edit_opt(move |s: &mut State| {
            s.admin
                .forms
                .cards
                .get_mut(&edit_id)
                .and_then(|c| c.reason.as_mut())
        })
        .on_submit(move |s: &mut State, _: &mut Tx| admin::refuse(s, &submit_id));
        let refuse = user.clone();
        body = body.child(
            col()
                .w_full()
                .mt(16.0)
                .gap(12.0)
                .child(field(
                    t,
                    &format!("admin-request-reason-{id}"),
                    "Lý do (không bắt buộc, người đăng ký sẽ thấy)",
                    reason_field,
                    None,
                ))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .flex_wrap()
                        .child(danger(
                            t,
                            &format!("admin-refuse-confirm-{id}"),
                            if state.refusing {
                                "Đang từ chối…"
                            } else {
                                "Từ chối"
                            },
                            None,
                            !busy,
                            move |s: &mut State, _: &mut Tx| admin::refuse(s, &refuse),
                        ))
                        .child(button(
                            t,
                            &format!("admin-refuse-cancel-{id}"),
                            "Huỷ",
                            None,
                            true,
                            move |s: &mut State, _: &mut Tx| admin::cancel_refusal(s, &cancel_id),
                        )),
                ),
        );
    } else if !matches!(user.status, Status::Approved | Status::Suspended) {
        let (approve, start) = (user.clone(), id.clone());
        let mut actions = row().w_full().mt(16.0).gap(8.0).flex_wrap().child(primary(
            t,
            &format!("admin-approve-{id}"),
            if state.approving {
                "Đang duyệt…"
            } else {
                "Duyệt"
            },
            Some(Glyph::Check),
            !busy,
            move |s: &mut State, _: &mut Tx| admin::approve(s, &approve),
        ));
        if user.status == Status::Pending {
            actions = actions.child(button(
                t,
                &format!("admin-refuse-{id}"),
                "Từ chối",
                Some(Glyph::Close),
                !busy,
                move |s: &mut State, tx: &mut Tx| admin::start_refusal(s, &start, tx),
            ));
        }
        body = body.child(actions);
    }
    if let Some(p) = problem(
        t,
        &format!("admin-request-problem-{id}"),
        state.error.as_deref(),
    ) {
        body = body.child(p.mt(12.0));
    }
    body
}
