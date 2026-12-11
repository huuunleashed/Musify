//! The lists that drop down over the page: an account's menu (`RowMenu` in `Users.tsx`, on the
//! web's `Popover`) and the choices of a select (the browser's own list there). Both are glass
//! panels hung under the element that opened them, closed by a press anywhere else.

use rune::{Align, Cursor, El, Side, Tx, col, row, text};

use super::ui::{Glyph, base, glyph};
use super::{XL, avail, mark};
use crate::admin::model::{self, ManagedUser};
use crate::admin::{self, Pick};
use crate::app::State;
use crate::glass::Variant;
use crate::theme::{Theme, font};
use crate::views::glass_panel;

/// The list's room: a column that scrolls past this, so a long one stays inside the window.
const MOST: f32 = 320.0;

/// `MenuItem`: `min-h-11 rounded-2xl px-3 gap-3 text-sm font-medium`, an icon in a 20 pt slot.
fn menu_item(
    t: &Theme,
    key: String,
    label: &str,
    icon: Glyph,
    danger: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .role("menuitem")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .gap(12.0)
        .radius(16.0)
        .center_y()
        .hover_fill(t.press)
        .on_press(on_press)
        .child(
            rune::el()
                .size(20.0, 20.0)
                .center()
                .child(glyph(icon, 16.0, t.text2)),
        )
        .child(
            text(label.to_owned())
                .font(font::medium())
                .color(if danger { t.danger } else { t.text })
                .truncate(),
        )
}

/// An account's menu, under the button on its row.
pub fn row_menu(s: &State) -> Option<El> {
    let t = &s.theme;
    let id = s.admin.forms.menu.as_deref()?;
    let user: &ManagedUser = s.admin.users().iter().find(|u| u.id == id)?;
    let name = model::name_of(user);
    let me = s.account.user.as_ref().map(|u| u.id.as_str());
    let mut items = col().w_full().child(menu_item(
        t,
        "admin-menu-edit".to_owned(),
        "Sửa thông tin",
        Glyph::Pencil,
        false,
        {
            let user = user.clone();
            move |s: &mut State, tx: &mut Tx| admin::open_edit(s, &user, tx)
        },
    ));
    if !user.is_owner {
        let user = user.clone();
        items = items.child(menu_item(
            t,
            "admin-menu-password".to_owned(),
            "Đặt mật khẩu mới",
            Glyph::Key,
            false,
            move |s: &mut State, tx: &mut Tx| admin::open_password(s, &user, tx),
        ));
    }
    if me != Some(user.id.as_str()) && !user.is_owner {
        let user = user.clone();
        items = items.child(menu_item(
            t,
            "admin-menu-delete".to_owned(),
            "Xóa tài khoản",
            Glyph::Trash,
            true,
            move |s: &mut State, _: &mut Tx| admin::open_delete_user(s, &user),
        ));
    }
    Some(
        glass_panel(mark::POPOVER, 24.0, Variant::Panel)
            .key("admin-user-menu-panel")
            .role("menu")
            .label(format!("Thao tác với {name}"))
            .w(256.0)
            .anchored_fit(
                format!("admin-user-menu-{}", user.id),
                Side::Bottom,
                Align::End,
                8.0,
            )
            .modal(true, |s: &mut State| admin::close_menu(s))
            .transition(rune::Transition::opacity())
            .child(col().w_full().min_h(0.0).padding(8.0).child(items)),
    )
}

/// How wide a select's list is: the field it drops from. The dialogs are 28 rem wide with
/// 28 pt of padding, the cards 24 pt of padding in a 28 rem column from `xl` up.
fn width_of(pick: Pick, window_w: f32) -> f32 {
    let inner = 448.0 - 2.0 * 28.0;
    let card = if window_w >= XL {
        448.0
    } else {
        avail(window_w)
    } - 2.0 * 24.0;
    match pick {
        Pick::CreateRole => inner,
        Pick::EditRole | Pick::EditStatus => (inner - 16.0) / 2.0,
        Pick::NoticeTarget | Pick::ConcludeYear | Pick::ConcludeTarget => card,
    }
}

/// The choices of the select that is open, under it.
pub fn choices(s: &State, window_w: f32) -> Option<El> {
    let t = &s.theme;
    let pick = s.admin.forms.select?;
    let current = admin::select_value(s, pick);
    let mut list = col()
        .key("admin-choices-list")
        .w_full()
        .max_h(MOST)
        .min_h(0.0)
        .shrink()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    for (i, (value, label)) in admin::select_options(s, pick).into_iter().enumerate() {
        let on = value == current;
        let chosen = value.clone();
        list = list.child(
            row()
                .key(format!("admin-choice-{i}"))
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
                .on_press(move |s: &mut State| admin::pick_value(s, pick, &chosen))
                .child(
                    text(label)
                        .font(base())
                        .color(t.text)
                        .wrap_anywhere()
                        .grow(1.0)
                        .shrink(),
                )
                .child(if on {
                    glyph(Glyph::Check, 16.0, t.text2)
                } else {
                    rune::el().size(16.0, 16.0)
                }),
        );
    }
    Some(
        glass_panel(mark::POPOVER, 20.0, Variant::Panel)
            .key("admin-choices")
            .role("listbox")
            .label(pick.label())
            .w(width_of(pick, window_w).max(160.0))
            // The browser's list is opaque: over a dialog this one would show its buttons
            // through, so the canvas is laid over the glass.
            .fill(rune::Color { a: 0.7, ..t.bg })
            .anchored_fit(pick.key(), Side::Bottom, Align::Start, 6.0)
            .modal(true, |s: &mut State| admin::close_select(s))
            .transition(rune::Transition::opacity())
            .child(col().w_full().min_h(0.0).padding(6.0).child(list)),
    )
}
