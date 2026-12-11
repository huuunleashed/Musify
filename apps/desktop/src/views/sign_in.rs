//! Đăng nhập: a glass dialog over a dimmed window.

use rune::{Color, El, col, el, row, spacer, text, text_input};

use super::glass_panel;
use crate::app::{SignInForm, State};
use crate::glass::{Variant, mark};
use crate::theme::font;
use crate::ui::{Icon, icon_button, text_button};

pub fn sign_in(s: &State, form: &SignInForm) -> El {
    let t = &s.theme;
    let field = |edit: &rune::TextEdit,
                 key: &'static str,
                 label: &'static str,
                 placeholder: &'static str| {
        text_input(edit, font::body())
            .single_line()
            .align_y(rune::Align::Center)
            .key(key)
            .label(label)
            .placeholder(placeholder, t.text3)
            .color(t.text)
            .w_full()
            .h(44.0)
            .px(14.0)
            .radius(12.0)
            .fill(t.field)
            .border(1.0, t.line)
            .focus_border(t.accent)
    };
    let id = field(
        &form.id,
        "sign-in-id",
        "Email",
        "Email (hoặc tên chủ máy chủ)",
    )
    .autofocus()
    .on_edit(|s: &mut State| &mut s.sign_in.get_or_insert_with(SignInForm::default).id)
    .on_submit(|_: &mut State, tx| tx.focus("sign-in-password", true));
    let password = field(&form.password, "sign-in-password", "Mật khẩu", "Mật khẩu")
        .secure()
        .on_edit(|s: &mut State| &mut s.sign_in.get_or_insert_with(SignInForm::default).password)
        .on_submit(|s: &mut State, _| s.submit_sign_in());
    let mut body = col()
        .w_full()
        .padding(26.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text("Đăng nhập")
                        .font(font::title())
                        .color(t.text)
                        .role("heading")
                        .level(2)
                        .key("sign-in-title"),
                )
                .child(spacer())
                .child(
                    icon_button("sign-in-close", "Đóng", Icon::Close, 34.0, t)
                        .on_press(|s: &mut State| s.close_sign_in()),
                ),
        )
        .child(
            text("Máy chủ Musify cần một tài khoản để phát nhạc.")
                .font(font::body())
                .color(t.text2)
                .wrap(),
        )
        .child(id)
        .child(password);
    if let Some(err) = &form.error {
        body = body.child(
            text(err.clone())
                .font(font::small())
                .color(t.danger)
                .wrap()
                .role("alert")
                .key("sign-in-error"),
        );
    }
    body = body.child(
        row().w_full().gap(10.0).justify_end().child(
            text_button(
                "sign-in-submit",
                if form.busy {
                    "Đang đăng nhập…"
                } else {
                    "Đăng nhập"
                },
                true,
                t,
            )
            .default_button()
            .on_press(|s: &mut State| s.submit_sign_in()),
        ),
    );
    let dialog = glass_panel(mark::DIALOG, 26.0, Variant::Panel)
        .key("sign-in")
        .role("dialog")
        .labelled_by("sign-in-title")
        .w(420.0)
        .modal(true, |s: &mut State| s.close_sign_in())
        .shadow(18.0, 48.0, t.shadow)
        .child(body);
    // The scrim fades on its own beside the dialog: a fading scrim holding the dialog hid its
    // glass behind black (`glass::host`).
    crate::glass::host(el())
        .key("sign-in-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .child(
            el().key("sign-in-backdrop")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.42,
                })
                .transition(rune::Transition::opacity()),
        )
        .child(dialog)
}
