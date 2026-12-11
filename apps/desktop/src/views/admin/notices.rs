//! Thông báo (`apps/web/src/features/admin/Announcements.tsx`): the form that writes an
//! announcement to everyone or one person, and what has been sent. Editing and deleting are
//! dialogs (`dialogs.rs`).

use rune::{El, GridTrack, Tx, col, el, row, text};

use super::ui::{
    Glyph, area_input, base_semibold, field, glyph, icon_button, input, level_badge,
    maintenance_badge, placeholder, primary, problem, section, segmented, select_field, sm, switch,
    tabular, text_area,
};
use super::{XL, XXL};
use crate::account::model::{format_count, format_when};
use crate::admin::model::{self, Announcement, Level};
use crate::admin::{self, Pick};
use crate::app::State;
use crate::theme::Theme;

pub fn notices(s: &State, width: f32) -> El {
    let t = &s.theme;
    let composer = section(t, "admin-composer-section", "Soạn thông báo", composer(s));
    let sent = section(t, "admin-sent-section", "Đã gửi", sent(s, width));
    // `xl:grid-cols-[minmax(0,28rem)_minmax(0,1fr)]`, one column below it.
    let columns = if width >= XL {
        vec![GridTrack::fixed(448.0), GridTrack::new(0.0, 1.0)]
    } else {
        vec![GridTrack::new(0.0, 1.0)]
    };
    el().key("admin-notices")
        .w_full()
        .grid_columns(&columns)
        .gaps(48.0, 48.0)
        .child(composer)
        .child(sent)
}

/// `Composer`: the form on a card.
fn composer(s: &State) -> El {
    let t = &s.theme;
    let c = &s.admin.forms.composer;
    let everyone = c.target == "all";
    let target_label = admin::select_options(s, Pick::NoticeTarget)
        .into_iter()
        .find(|(value, _)| *value == c.target)
        .map(|(_, label)| label)
        .unwrap_or_default();
    let title = input(t, &c.title, "admin-notice-title", "Tiêu đề")
        .max_len(140)
        .on_edit(|s: &mut State| &mut s.admin.forms.composer.title)
        .on_submit(|s: &mut State, _: &mut Tx| admin::send_notice(s));
    let message = text_area(
        t,
        "admin-notice-message",
        area_input(t, &c.message, "admin-notice-message", "Nội dung")
            .max_len(2000)
            .on_edit(|s: &mut State| &mut s.admin.forms.composer.message),
    );
    let mut form = col()
        .key("admin-composer")
        .w_full()
        .padding(24.0)
        .gap(16.0)
        .radius(24.0)
        .fill(t.hover)
        .child(field(t, "admin-notice-title", "Tiêu đề", title, None))
        .child(field(t, "admin-notice-message", "Nội dung", message, None))
        .child(
            col()
                .w_full()
                .gap(16.0)
                .child(level_picker(t, "admin-notice-level", c.level))
                .child(select_field(
                    t,
                    Pick::NoticeTarget,
                    &target_label,
                    s.admin.forms.select == Some(Pick::NoticeTarget),
                    true,
                )),
        );
    if everyone {
        form = form.child(switch(
            t,
            "admin-notice-maintenance",
            "Thông báo bảo trì",
            Some(
                "Hiện thêm một dải báo ở đầu ứng dụng cho mọi người, kể cả người chưa đăng nhập, \
                 cho tới khi bạn tắt thông báo này.",
            ),
            c.maintenance,
            move |s: &mut State| admin::set_maintenance(s, !s.admin.forms.composer.maintenance),
        ));
    }
    if let Some(p) = problem(t, "admin-composer-problem", c.error.as_deref()) {
        form = form.child(p);
    }
    form.child(row().w_full().justify_end().child(primary(
        t,
        "admin-notice-send",
        if c.busy {
            "Đang gửi…"
        } else {
            "Gửi thông báo"
        },
        Some(Glyph::Send),
        !c.busy && c.ready(),
        |s: &mut State, _: &mut Tx| admin::send_notice(s),
    )))
}

/// "Mức độ": the four levels as one row of choices.
pub fn level_picker(t: &Theme, key: &str, current: Level) -> El {
    let options: Vec<(Level, &'static str, &'static str)> = Level::ALL
        .iter()
        .map(|l| (*l, l.wire(), l.label()))
        .collect();
    segmented(
        t,
        key,
        "Mức độ",
        current,
        &options,
        |s: &mut State, level| admin::set_level(s, level),
    )
}

/// "Đã gửi": the announcements, newest first.
fn sent(s: &State, width: f32) -> El {
    let t = &s.theme;
    let query = &s.admin.announcements;
    if let Some(error) = &query.error {
        return crate::ui::error_notice(
            "admin-notices-error",
            "Không tải được thông báo",
            error,
            t,
            |s: &mut State| admin::retry(s, admin::Tab::Notices),
        );
    }
    let Some(list) = &query.data else {
        return placeholder(t, 192.0, 24.0);
    };
    if list.is_empty() {
        return crate::ui::empty_state(
            "admin-notices-empty",
            "Chưa gửi thông báo nào",
            "Người nghe thấy thông báo khi mở ứng dụng, và trong chuông thông báo.",
            t,
        );
    }
    // `grid gap-4 2xl:grid-cols-2`.
    let cols = if width >= XXL { 2 } else { 1 };
    let mut grid = el()
        .key("admin-notice-list")
        .role("list")
        .w_full()
        .grid_columns(&vec![GridTrack::new(0.0, 1.0); cols])
        .gaps(16.0, 16.0);
    for item in list {
        grid = grid.child(notice(s, item));
    }
    grid
}

/// One sent announcement (`Item`): its level and recipient, its words, who read it, and the
/// switch, pencil and bin.
fn notice(s: &State, item: &Announcement) -> El {
    let t = &s.theme;
    let id = item.id.clone();
    let target = item
        .target_user_id
        .as_ref()
        .and_then(|id| s.admin.users().iter().find(|u| u.id == *id))
        .map(model::name_of);
    let who = model::recipient_label(item, target.as_deref());
    let mut head = row().w_full().gaps(8.0, 8.0).flex_wrap().center_y();
    head = head.child(level_badge(t, item.level));
    if model::is_maintenance(&item.title, &item.message) {
        head = head.child(maintenance_badge(t));
    }
    head = head.child(
        text(format!("{who} · {}", format_when(item.created_at)))
            .font(sm())
            .color(t.text3)
            .wrap(),
    );
    let mut read = format_count_line(item.read_count);
    if !item.created_by.is_empty() {
        read.push_str(&format!(" · {}", item.created_by));
    }
    let (toggle_id, edit, delete) = (id.clone(), item.clone(), item.clone());
    let active = item.is_active;
    let busy = s.admin.forms.toggling.contains(&id);
    let mut out = col()
        .key(format!("admin-notice-{id}"))
        .role("listitem")
        .w_full()
        .padding(20.0)
        .radius(24.0)
        .fill(t.hover)
        .opacity(if active { 1.0 } else { 0.6 })
        .child(head)
        .child(
            text(model::notice_title(&item.title, &item.message))
                .font(base_semibold())
                .color(t.text)
                .wrap()
                .mt(12.0),
        )
        .child(
            text(item.message.clone())
                .font(sm())
                .color(t.text2)
                .wrap()
                .max_lines(4)
                .mt(4.0),
        )
        .child(
            row()
                .w_full()
                .mt(16.0)
                .gaps(12.0, 12.0)
                .flex_wrap()
                .center_y()
                .justify_between()
                .child(text(read).font(tabular(sm())).color(t.text3).wrap())
                .child(
                    row()
                        .gap(4.0)
                        .center_y()
                        .child(el().w(176.0).child(switch(
                            t,
                            &format!("admin-notice-active-{id}"),
                            if active { "Đang hiện" } else { "Đã tắt" },
                            None,
                            active,
                            move |s: &mut State| {
                                if !busy {
                                    admin::toggle_notice(s, &toggle_id, !active)
                                }
                            },
                        )))
                        .child(icon_button(
                            t,
                            &format!("admin-notice-edit-{id}"),
                            "Sửa thông báo",
                            glyph(Glyph::Pencil, 16.0, t.text2),
                            move |s: &mut State, tx: &mut Tx| admin::open_edit_notice(s, &edit, tx),
                        ))
                        .child(icon_button(
                            t,
                            &format!("admin-notice-delete-{id}"),
                            "Xóa thông báo",
                            glyph(Glyph::Trash, 16.0, t.text2),
                            move |s: &mut State, _: &mut Tx| admin::open_delete_notice(s, &delete),
                        )),
                ),
        );
    if let Some(p) = problem(
        t,
        &format!("admin-notice-problem-{id}"),
        s.admin.forms.notice_errors.get(&id).map(String::as_str),
    ) {
        out = out.child(p.mt(8.0));
    }
    out
}

fn format_count_line(readers: u64) -> String {
    format!("{} người đã đọc", format_count(readers))
}
