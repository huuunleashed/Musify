//! Người dùng (`apps/web/src/features/admin/Users.tsx`): every account, a search over them,
//! and a menu on each row to edit it, set its password or delete it. The dialogs those open
//! are `dialogs.rs`; the menu is `select.rs`.

use rune::{Align, El, GridTrack, LiveRegion, Tx, col, el, row, text, text_input};

use super::ui::{
    Glyph, base, glyph, icon_button, person, placeholder, primary, role_badge, sm, status_badge,
    tabular,
};
use crate::account::model::{format_count, format_when};
use crate::admin::model::{self, ManagedUser};
use crate::admin::{self, Tab};
use crate::app::State;
use crate::ui::{Icon, icon};

pub fn users(s: &State, _width: f32) -> El {
    let t = &s.theme;
    let query = &s.admin.users;
    if let Some(error) = &query.error {
        return crate::ui::error_notice(
            "admin-users-error",
            "Không tải được danh sách",
            error,
            t,
            |s: &mut State| admin::retry(s, Tab::Users),
        );
    }
    let Some(all) = &query.data else {
        return placeholder(t, 192.0, 24.0);
    };
    let typed = s.admin.forms.search.text.trim().to_owned();
    let shown: Vec<&ManagedUser> = all
        .iter()
        .filter(|u| model::matches_search(u, &typed))
        .collect();
    let counted = if typed.is_empty() {
        format!("{} tài khoản", format_count(all.len() as u64))
    } else {
        format!(
            "{} / {} tài khoản",
            format_count(shown.len() as u64),
            format_count(all.len() as u64)
        )
    };

    let search = el()
        .key("admin-user-search-box")
        .grow(1.0)
        .shrink()
        .min_w(256.0)
        .h(44.0)
        .child(
            text_input(&s.admin.forms.search, base())
                .single_line()
                .align_y(Align::Center)
                .key("admin-user-search")
                .label("Tìm theo tên hoặc e-mail")
                .placeholder("Tìm theo tên hoặc e-mail", t.text3)
                .color(t.text)
                .w_full()
                .h(44.0)
                .pl(44.0)
                .pr(16.0)
                .radius(22.0)
                .fill(t.hover)
                .focus_fill(t.press)
                .on_edit(|s: &mut State| &mut s.admin.forms.search),
        )
        .child(el().pin(Some(16.0), Some(14.0), None, None).child(glyph(
            Glyph::Search,
            16.0,
            t.text3,
        )));
    let mut out = col()
        .key("admin-users")
        .w_full()
        .child(
            row()
                .w_full()
                .gap(12.0)
                .flex_wrap()
                .center_y()
                .child(search)
                .child(primary(
                    t,
                    "admin-user-add",
                    "Thêm tài khoản",
                    Some(Glyph::UserPlus),
                    true,
                    |s: &mut State, tx: &mut Tx| admin::open_create(s, tx),
                )),
        )
        .child(
            text(counted)
                .key("admin-user-count")
                .role("status")
                .live_region(LiveRegion::Polite)
                .font(sm())
                .color(t.text3)
                .mt(12.0),
        );
    if shown.is_empty() {
        let (title, hint) = if all.is_empty() {
            (
                "Chưa có tài khoản nào",
                "Thêm một tài khoản, hoặc chờ người đăng ký từ trang Tài khoản.",
            )
        } else {
            ("Không ai khớp", "Thử một phần của tên hoặc e-mail.")
        };
        return out.child(crate::ui::empty_state("admin-users-empty", title, hint, t));
    }
    let mut list = col().key("admin-user-list").role("list").w_full().mt(16.0);
    for (i, user) in shown.into_iter().enumerate() {
        if i > 0 {
            list = list.child(super::ui::rule(t));
        }
        list = list.child(account(s, user));
    }
    out = out.child(list);
    out
}

/// One account's row: who, how they stand, what they heard, and the menu.
fn account(s: &State, user: &ManagedUser) -> El {
    let t = &s.theme;
    let name = model::name_of(user);
    let open = s.admin.forms.menu.as_deref() == Some(user.id.as_str());
    let id = user.id.clone();
    let mut badges = row()
        .gap(8.0)
        .flex_wrap()
        .center_y()
        .child(status_badge(t, user.status));
    if let Some(badge) = role_badge(t, user.role) {
        badges = badges.child(badge);
    }
    let menu = icon_button(
        t,
        &format!("admin-user-menu-{}", user.id),
        &format!("Thao tác với {name}"),
        icon(Icon::More, 20.0, if open { t.text } else { t.text2 }),
        move |s: &mut State, _: &mut Tx| admin::toggle_menu(s, &id),
    )
    .expanded(open)
    .has_popup(rune::HasPopup::Menu)
    .fill(if open {
        t.press
    } else {
        rune::Color::TRANSPARENT
    });
    el().key(format!("admin-user-{}", user.id))
        .role("listitem")
        .w_full()
        .grid_columns(&[
            GridTrack::new(0.0, 2.0),
            GridTrack::new(0.0, 1.0),
            GridTrack::new(0.0, 1.0),
            GridTrack::fixed(40.0),
        ])
        .gaps(8.0, 16.0)
        .py(12.0)
        .child(
            row()
                .center_y()
                .min_w(0.0)
                .child(person(s, user).shrink().min_w(0.0)),
        )
        .child(row().center_y().min_w(0.0).child(badges))
        .child(
            row().center_y().min_w(0.0).child(
                text(format!(
                    "{} lượt nghe · đăng nhập {}",
                    format_count(user.total_plays),
                    format_when(user.last_sign_in_at)
                ))
                .font(tabular(sm()))
                .color(t.text2)
                .wrap()
                .shrink()
                .min_w(0.0),
            ),
        )
        .child(row().center_y().child(menu))
}
