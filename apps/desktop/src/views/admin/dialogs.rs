//! The admin page's dialogs (the web's `Dialog` over `Users.tsx`, `Announcements.tsx` and
//! `ConcludeAdmin.tsx`): over the whole window, the page dimmed behind, the panel moving in.

use rune::{Color, Cursor, El, GridTrack, Transition, Tx, col, el, row, text};

use super::mark;
use super::notices::level_picker;
use super::ui::{
    Glyph, area_input, button, danger, field, glyph, input, primary, problem, select_field, sm,
    text_area, xs,
};
use crate::admin::model;
use crate::admin::{
    self, ConfirmConclude, CreateUser, DeleteNotice, DeleteUser, Dialog, EditNotice, EditUser,
    Field, Pick, SetPassword,
};
use crate::app::State;
use crate::glass::Variant;
use crate::theme::{Theme, font, motion};
use crate::views::glass_panel;

/// `w-[min(100%-1.5rem,28rem)]`, and `44rem` for the wide ones.
const NARROW: f32 = 448.0;
const WIDE: f32 = 704.0;

/// The dialog that is open, if any.
pub fn dialog(s: &State, window: (f32, f32)) -> Option<El> {
    let t = &s.theme;
    let open = s.admin.forms.dialog.as_ref()?;
    let (key, title, description, wide, body) = match open {
        Dialog::Create(d) => (
            "create",
            "Thêm tài khoản".to_owned(),
            Some("Tài khoản được duyệt sẵn và đăng nhập được ngay.".to_owned()),
            false,
            create(s, d),
        ),
        Dialog::Edit(d) => (
            "edit",
            format!("Sửa {}", model::name_of(&d.user)),
            None,
            false,
            edit(s, d),
        ),
        Dialog::Password(d) => (
            "password",
            "Đặt mật khẩu mới".to_owned(),
            Some(format!(
                "Cho {} · {}",
                model::name_of(&d.user),
                d.user.email
            )),
            false,
            password(t, d),
        ),
        Dialog::DeleteUser(d) => (
            "delete-user",
            format!("Xóa {}?", model::name_of(&d.user)),
            Some(
                "Tài khoản và lịch sử nghe máy chủ ghi nhận của họ sẽ mất, không khôi phục được."
                    .to_owned(),
            ),
            false,
            delete_user(t, d),
        ),
        Dialog::EditNotice(d) => (
            "edit-notice",
            "Sửa thông báo".to_owned(),
            None,
            true,
            edit_notice(t, d),
        ),
        Dialog::DeleteNotice(d) => (
            "delete-notice",
            "Xóa thông báo này?".to_owned(),
            Some(format!(
                "“{}” biến mất khỏi hộp thư của những ai chưa đọc.",
                model::notice_title(&d.item.title, &d.item.message)
            )),
            false,
            delete_notice(t, d),
        ),
        Dialog::Conclude(d) => (
            "conclude",
            format!(
                "Gửi Musify Conclude tới {} người?",
                crate::account::model::format_count(admin::conclude_count(s) as u64)
            ),
            Some(format!(
                "Năm {}. Mỗi người nhận một thông báo, không thu hồi hàng loạt được.",
                s.admin.forms.conclude.year
            )),
            false,
            conclude(t, d),
        ),
    };
    Some(frame(
        t,
        window,
        key,
        &title,
        description.as_deref(),
        wide,
        !open.busy(),
        body,
    ))
}

/// The panel: the title, the description, a close button while nothing is being saved, and the
/// body. A long one scrolls inside the glass, not the glass itself.
#[allow(clippy::too_many_arguments)]
fn frame(
    t: &Theme,
    window: (f32, f32),
    key: &str,
    title: &str,
    description: Option<&str>,
    wide: bool,
    dismissable: bool,
    body: El,
) -> El {
    let width = (if wide { WIDE } else { NARROW }).min(window.0 - 24.0);
    let title_key = format!("admin-dialog-{key}-title");
    let description_key = format!("admin-dialog-{key}-description");
    let mut words = col().grow(1.0).shrink().min_w(0.0).child(
        text(title.to_owned())
            .key(title_key.clone())
            .font(font::title().lh(32.0))
            .color(t.text)
            .role("heading")
            .level(2)
            .wrap(),
    );
    if let Some(description) = description {
        words = words.child(
            text(description.to_owned())
                .key(description_key.clone())
                .font(sm())
                .color(t.text2)
                .wrap()
                .mt(4.0),
        );
    }
    let mut head = row().w_full().gap(16.0).items_start().child(words);
    if dismissable {
        head = head.child(
            el().key("admin-dialog-close")
                .role("button")
                .label("Đóng")
                .help("Đóng")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .mr(-8.0)
                .mt(-4.0)
                .size(40.0, 40.0)
                .radius(20.0)
                .center()
                .hover_fill(t.press)
                .press_scale(0.92)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(|s: &mut State| admin::close_dialog(s))
                .child(glyph(Glyph::Close, 20.0, t.text2)),
        );
    }
    let scrolled = col()
        .key("admin-dialog-body")
        .w_full()
        .max_h(window.1 - 32.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .child(
            col()
                .w_full()
                .padding(28.0)
                .child(head)
                .child(el().w_full().mt(20.0).child(body)),
        );
    let mut panel = glass_panel(mark::DIALOG, 28.0, Variant::Panel)
        .key(format!("admin-dialog-{key}"))
        .role("dialog")
        .labelled_by(title_key)
        .w(width)
        .clip_rounded(28.0)
        .modal(true, |s: &mut State| admin::close_dialog(s))
        // Movement only: fading the dialog would fade the glass panel inside it.
        .transition(Transition::offset(0.0, 24.0).combined(Transition::scale(0.94)))
        .child(scrolled);
    if description.is_some() {
        panel = panel.described_by(description_key);
    }
    crate::glass::host(el())
        .key("admin-dialog-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .child(
            el().key("admin-dialog-backdrop")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.45,
                })
                .a11y_hidden()
                .transition(Transition::opacity()),
        )
        .child(panel)
}

/// A field of the open dialog, bound to it.
fn bound(t: &Theme, edit: &rune::TextEdit, key: &str, label: &str, which: Field) -> El {
    input(t, edit, key, label).on_edit_opt(move |s: &mut State| {
        s.admin
            .forms
            .dialog
            .as_mut()
            .and_then(|dialog| dialog.edit(which))
    })
}

/// The buttons at the foot: the way out, and the one that goes on.
fn foot(cancel: El, go: El) -> El {
    row()
        .w_full()
        .pt(8.0)
        .gap(8.0)
        .flex_wrap()
        .justify_end()
        .child(cancel)
        .child(go)
}

fn cancel(t: &Theme, key: &str, label: &str, busy: bool) -> El {
    button(t, key, label, None, !busy, |s: &mut State, _: &mut Tx| {
        admin::close_dialog(s)
    })
}

fn create(s: &State, d: &CreateUser) -> El {
    let t = &s.theme;
    let enter = |s: &mut State, _: &mut Tx| admin::submit_create(s);
    let mut form = col().w_full().gap(16.0);
    form = form
        .child(field(
            t,
            "admin-create-name",
            "Tên hiển thị",
            bound(t, &d.name, "admin-create-name", "Tên hiển thị", Field::Name).on_submit(enter),
            None,
        ))
        .child(field(
            t,
            "admin-create-email",
            "E-mail",
            bound(t, &d.email, "admin-create-email", "E-mail", Field::Email).on_submit(enter),
            None,
        ))
        .child(field(
            t,
            "admin-create-password",
            "Mật khẩu",
            bound(
                t,
                &d.password,
                "admin-create-password",
                "Mật khẩu",
                Field::Password,
            )
            .secure()
            .on_submit(enter),
            Some(&format!(
                "Ít nhất {} ký tự. Hãy gửi cho người dùng qua kênh riêng.",
                crate::account::model::MIN_PASSWORD_LENGTH
            )),
        ))
        .child(select_field(
            t,
            Pick::CreateRole,
            d.role.label(),
            s.admin.forms.select == Some(Pick::CreateRole),
            !d.busy,
        ));
    if let Some(p) = problem(t, "admin-create-problem", d.error.as_deref()) {
        form = form.child(p);
    }
    form.child(foot(
        cancel(t, "admin-create-cancel", "Huỷ", d.busy),
        primary(
            t,
            "admin-create-submit",
            if d.busy {
                "Đang tạo…"
            } else {
                "Tạo tài khoản"
            },
            None,
            !d.busy,
            |s: &mut State, _: &mut Tx| admin::submit_create(s),
        ),
    ))
}

fn edit(s: &State, d: &EditUser) -> El {
    let t = &s.theme;
    let enter = |s: &mut State, _: &mut Tx| admin::submit_edit(s);
    let mut form = col().w_full().gap(16.0).child(field(
        t,
        "admin-edit-name",
        "Tên hiển thị",
        bound(t, &d.name, "admin-edit-name", "Tên hiển thị", Field::Name).on_submit(enter),
        None,
    ));
    if !d.user.is_owner {
        form = form.child(field(
            t,
            "admin-edit-email",
            "E-mail",
            bound(t, &d.email, "admin-edit-email", "E-mail", Field::Email).on_submit(enter),
            None,
        ));
    }
    if d.fixed {
        form = form.child(
            text(if d.user.is_owner {
                "Đây là tài khoản chủ máy chủ (ADMIN_USERNAME): luôn là quản trị viên và luôn hoạt \
                 động."
            } else {
                "Bạn không tự đổi vai trò hay trạng thái của chính mình được."
            })
            .font(sm())
            .color(t.text2)
            .wrap(),
        );
    } else {
        form = form
            .child(
                el().w_full()
                    .grid_columns(&[GridTrack::new(0.0, 1.0), GridTrack::new(0.0, 1.0)])
                    .gaps(16.0, 16.0)
                    .child(select_field(
                        t,
                        Pick::EditRole,
                        d.role.label(),
                        s.admin.forms.select == Some(Pick::EditRole),
                        !d.busy,
                    ))
                    .child(select_field(
                        t,
                        Pick::EditStatus,
                        d.status.label(),
                        s.admin.forms.select == Some(Pick::EditStatus),
                        !d.busy,
                    )),
            )
            .child(
                text(
                    "Tài khoản bị tạm khóa không đăng nhập được cho tới khi mở lại, và bị đăng \
                     xuất khỏi mọi thiết bị ngay.",
                )
                .font(xs())
                .color(t.text3)
                .wrap(),
            );
    }
    if let Some(p) = problem(t, "admin-edit-problem", d.error.as_deref()) {
        form = form.child(p);
    }
    form.child(foot(
        cancel(t, "admin-edit-cancel", "Huỷ", d.busy),
        primary(
            t,
            "admin-edit-submit",
            if d.busy { "Đang lưu…" } else { "Lưu" },
            None,
            !d.busy,
            |s: &mut State, _: &mut Tx| admin::submit_edit(s),
        ),
    ))
}

fn password(t: &Theme, d: &SetPassword) -> El {
    let enter = |s: &mut State, _: &mut Tx| admin::submit_password(s);
    let mut form = col()
        .w_full()
        .gap(16.0)
        .child(field(
            t,
            "admin-password-new",
            "Mật khẩu mới",
            bound(
                t,
                &d.password,
                "admin-password-new",
                "Mật khẩu mới",
                Field::Password,
            )
            .secure()
            .on_submit(enter),
            None,
        ))
        .child(field(
            t,
            "admin-password-again",
            "Nhập lại",
            bound(
                t,
                &d.again,
                "admin-password-again",
                "Nhập lại",
                Field::Again,
            )
            .secure()
            .on_submit(enter),
            None,
        ));
    if let Some(p) = problem(t, "admin-password-problem", d.error.as_deref()) {
        form = form.child(p);
    }
    form.child(foot(
        cancel(t, "admin-password-cancel", "Huỷ", d.busy),
        primary(
            t,
            "admin-password-submit",
            if d.busy {
                "Đang lưu…"
            } else {
                "Đặt mật khẩu"
            },
            None,
            !d.busy,
            |s: &mut State, _: &mut Tx| admin::submit_password(s),
        ),
    ))
}

fn delete_user(t: &Theme, d: &DeleteUser) -> El {
    let mut body = col().w_full().gap(12.0);
    if let Some(p) = problem(t, "admin-delete-user-problem", d.error.as_deref()) {
        body = body.child(p);
    }
    body.child(foot(
        cancel(t, "admin-delete-user-keep", "Giữ lại", d.busy),
        danger(
            t,
            "admin-delete-user-confirm",
            if d.busy {
                "Đang xóa…"
            } else {
                "Xóa tài khoản"
            },
            None,
            !d.busy,
            |s: &mut State, _: &mut Tx| admin::confirm_delete_user(s),
        ),
    ))
}

fn edit_notice(t: &Theme, d: &EditNotice) -> El {
    let enter = |s: &mut State, _: &mut Tx| admin::submit_edit_notice(s);
    let message = text_area(
        t,
        "admin-notice-edit-message",
        area_input(t, &d.message, "admin-notice-edit-message", "Nội dung")
            .max_len(2000)
            .on_edit_opt(|s: &mut State| {
                s.admin
                    .forms
                    .dialog
                    .as_mut()
                    .and_then(|dialog| dialog.edit(Field::Message))
            }),
    );
    let mut form = col()
        .w_full()
        .gap(16.0)
        .child(field(
            t,
            "admin-notice-edit-title",
            "Tiêu đề",
            bound(
                t,
                &d.title,
                "admin-notice-edit-title",
                "Tiêu đề",
                Field::Title,
            )
            .max_len(140)
            .on_submit(enter),
            None,
        ))
        .child(field(
            t,
            "admin-notice-edit-message",
            "Nội dung",
            message,
            None,
        ))
        .child(level_picker(t, "admin-notice-edit-level", d.level))
        .child(
            text("Ai đã đọc sẽ không thấy lại. Muốn mọi người đọc lại, hãy gửi một thông báo mới.")
                .font(xs())
                .color(t.text3)
                .wrap(),
        );
    if let Some(p) = problem(t, "admin-notice-edit-problem", d.error.as_deref()) {
        form = form.child(p);
    }
    form.child(foot(
        cancel(t, "admin-notice-edit-cancel", "Huỷ", d.busy),
        primary(
            t,
            "admin-notice-edit-submit",
            if d.busy { "Đang lưu…" } else { "Lưu" },
            None,
            !d.busy,
            |s: &mut State, _: &mut Tx| admin::submit_edit_notice(s),
        ),
    ))
}

fn delete_notice(t: &Theme, d: &DeleteNotice) -> El {
    let mut body = col().w_full().gap(12.0);
    if let Some(p) = problem(t, "admin-delete-notice-problem", d.error.as_deref()) {
        body = body.child(p);
    }
    body.child(foot(
        cancel(t, "admin-delete-notice-keep", "Giữ lại", d.busy),
        danger(
            t,
            "admin-delete-notice-confirm",
            if d.busy { "Đang xóa…" } else { "Xóa" },
            None,
            !d.busy,
            |s: &mut State, _: &mut Tx| admin::confirm_delete_notice(s),
        ),
    ))
}

fn conclude(t: &Theme, d: &ConfirmConclude) -> El {
    let mut body = col().w_full().gap(12.0);
    if let Some(p) = problem(t, "admin-conclude-problem", d.error.as_deref()) {
        body = body.child(p);
    }
    body.child(foot(
        cancel(t, "admin-conclude-cancel", "Huỷ", d.busy),
        primary(
            t,
            "admin-conclude-confirm",
            if d.busy {
                "Đang gửi…"
            } else {
                "Gửi ngay"
            },
            None,
            !d.busy,
            |s: &mut State, _: &mut Tx| admin::send_conclude(s),
        ),
    ))
}
