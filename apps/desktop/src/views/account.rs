//! Tài khoản (`apps/web/src/features/account/`: `AccountPage.tsx`, `Security.tsx`,
//! `Listening.tsx`, `ForgotPassword.tsx`, `ui.tsx`). Who you are on one side (sign in or
//! register when signed out; the picture, name, sync, password, devices and leaving when signed
//! in), what this device has heard on the other. Also the "Xóa tài khoản?" dialog, which goes
//! over the whole window.

use rune::{
    Align, Color, Cursor, El, LineCap, Shape, SurfaceFit, TextEdit, TextStyle, Tx, canvas, col, el,
    row, text, text_input,
};

use super::{PAGE_PAD, glass_panel_with};
use crate::account::{self, Device, Mode, listening, model};
use crate::app::{Load, State};
use crate::art::Size;
use crate::glass::{Optics, Variant, mark};
use crate::sync::Status;
use crate::theme::{Theme, font, motion};
use crate::ui;

/// Where the web's breakpoints fall: the window is the viewport here.
const LG: f32 = 1024.0;
const XL: f32 = 1280.0;
/// `minmax(0,24rem)`: the column of who you are.
const SIDE: f32 = 384.0;
/// `gap-x-16`
const COLUMN_GAP: f32 = 64.0;

// ---------------------------------------------------------------- type

fn base() -> TextStyle {
    TextStyle::new(16.0, 400.0).lh(24.0)
}
fn base_medium() -> TextStyle {
    TextStyle::new(16.0, 500.0).lh(24.0)
}
fn base_semibold() -> TextStyle {
    TextStyle::new(16.0, 600.0).lh(24.0)
}
fn sm() -> TextStyle {
    TextStyle::new(14.0, 400.0).lh(20.0)
}
fn sm_medium() -> TextStyle {
    TextStyle::new(14.0, 500.0).lh(20.0)
}
fn sm_semibold() -> TextStyle {
    TextStyle::new(14.0, 600.0).lh(20.0)
}
fn xs() -> TextStyle {
    TextStyle::new(12.0, 400.0).lh(16.0)
}
/// `font-display` at `size`, bold.
fn display(size: f32, line: f32) -> TextStyle {
    font::display_face(size, 700.0).lh(line)
}
/// Figures (`font-display tabular font-bold`).
fn figures(size: f32, line: f32) -> TextStyle {
    display(size, line).features("'tnum' 1")
}

// ---------------------------------------------------------------- icons

/// Lucide's outlines for what only this page draws.
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    ImageUp,
    Trash,
    LogOut,
    Pencil,
    Check,
    Close,
    Key,
    Devices,
    CloudOff,
    UserRound,
    ChevronRight,
}

pub(super) fn glyph(which: Glyph, size: f32, color: Color) -> El {
    let d = match which {
        Glyph::ImageUp => {
            "M10.3 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v10l-3.1-3.1a2 2 0 0 0-2.814.014L6 21M14 19.5l3-3 3 3M17 22v-5.5M9 7a2 2 0 1 0 0 4a2 2 0 1 0 0-4"
        }
        Glyph::Trash => {
            "M3 6h18M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2M10 11v6M14 11v6"
        }
        Glyph::LogOut => "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9",
        Glyph::Pencil => {
            "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497zM15 5l4 4"
        }
        Glyph::Check => "M20 6L9 17l-5-5",
        Glyph::Close => "M18 6L6 18M6 6l12 12",
        Glyph::Key => {
            "M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4zM16.5 7a.5.5 0 1 0 0 1a.5.5 0 1 0 0-1"
        }
        Glyph::Devices => {
            "M18 8V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h8M10 19v-4M7 19h5M18 12h2a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-2a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2Z"
        }
        Glyph::CloudOff => {
            "M2 2l20 20M5.782 5.782A7 7 0 0 0 9 19h8.5a4.5 4.5 0 0 0 1.307-.193M21.532 16.5A4.5 4.5 0 0 0 17.5 10h-1.79A7.008 7.008 0 0 0 10 5.07"
        }
        Glyph::UserRound => "M12 13a5 5 0 1 0 0-10a5 5 0 1 0 0 10M20 21a8 8 0 0 0-16 0",
        Glyph::ChevronRight => "M9 18l6-6-6-6",
    };
    let width = (size / 12.0).max(1.4);
    canvas(
        Shape::new()
            .view_box(24.0, 24.0)
            .stroke_svg(d, width, LineCap::Round, color),
    )
    .size(size, size)
    .a11y_hidden()
}

// ---------------------------------------------------------------- pieces (`ui.tsx`)

/// `FIELD`: `rounded-2xl bg-wash px-4 py-3`, a little stronger while it has focus.
fn input(t: &Theme, edit: &TextEdit, key: &str, label: &str) -> El {
    text_input(edit, base())
        .single_line()
        .align_y(Align::Center)
        .key(key.to_owned())
        .label(label.to_owned())
        .color(t.text)
        .w_full()
        .h(48.0)
        .px(16.0)
        .radius(16.0)
        .fill(t.hover)
        .focus_fill(t.press)
}

/// `Field`: the label over the input, and a hint under it.
fn field(t: &Theme, label: &str, input: El, hint: Option<(&str, String)>) -> El {
    // Keyed by its label (unique within a form), so a problem appearing above the button never
    // hands one field's identity to another.
    let mut out = col()
        .key(format!("field-{label}"))
        .w_full()
        .child(text(label.to_owned()).font(sm_medium()).color(t.text2));
    let input = input.mt(6.0);
    match hint {
        Some((key, hint)) => {
            out = out.child(input.described_by(key.to_owned())).child(
                text(hint)
                    .key(key.to_owned())
                    .font(xs())
                    .color(t.text3)
                    .wrap()
                    .mt(4.0),
            )
        }
        None => out = out.child(input),
    }
    out
}

/// `Problem`: what went wrong, in the warning colour.
fn problem(t: &Theme, key: &str, message: &Option<String>) -> Option<El> {
    message.as_ref().map(|m| {
        text(m.clone())
            .key(key.to_owned())
            .role("alert")
            .font(sm())
            .color(t.warn)
            .wrap()
    })
}

/// `ACTION`: the quiet capsule with an icon (`rounded-full bg-wash px-5 py-2.5 text-sm
/// font-semibold`).
fn action(
    t: &Theme,
    key: &str,
    label: &str,
    icon: Option<Glyph>,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    capsule(
        t,
        key,
        label,
        icon,
        enabled,
        (t.hover, t.press, t.text),
        on_press,
    )
}

/// `DANGER_ACTION`: the same in the danger colour.
fn danger_action(
    t: &Theme,
    key: &str,
    label: &str,
    icon: Option<Glyph>,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let wash = |a: f32| Color { a, ..t.danger };
    capsule(
        t,
        key,
        label,
        icon,
        enabled,
        (wash(0.15), wash(0.25), t.danger),
        on_press,
    )
}

fn capsule(
    _t: &Theme,
    key: &str,
    label: &str,
    icon: Option<Glyph>,
    enabled: bool,
    (fill, hover, ink): (Color, Color, Color),
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return()
        .self_start()
        .h(40.0)
        .px(20.0)
        .gap(8.0)
        .center_y()
        .radius(20.0)
        .fill(fill);
    if let Some(icon) = icon {
        button = button.child(glyph(icon, 16.0, ink));
    }
    button = button.child(text(label.to_owned()).font(sm_semibold()).color(ink));
    if enabled {
        button
            .cursor(Cursor::Pointer)
            .hover_fill(hover)
            .press_scale(0.96)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(on_press)
    } else {
        button.opacity(0.5)
    }
}

/// `PRIMARY`: the form's one primary button, full width on tinted glass (bezel 12,
/// refraction 16).
fn primary(
    t: &Theme,
    key: &str,
    label: &str,
    busy: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let button = glass_panel_with(
        mark::ACCOUNT_PRIMARY,
        24.0,
        Variant::Tinted,
        Optics::with(12.0, 16.0),
    )
    .key(key.to_owned())
    .role("button")
    .label(label.to_owned())
    .busy(busy)
    .disabled(busy)
    .focusable(!busy)
    .press_on_return()
    .w_full()
    .h(48.0)
    .child(
        row()
            .w_full()
            .h_full()
            .center()
            .radius(24.0)
            .hover_brightness(1.08)
            .child(
                text(label.to_owned())
                    .font(base_semibold())
                    .color(t.on_accent),
            ),
    );
    if busy {
        button.opacity(0.6)
    } else {
        button
            .cursor(Cursor::Pointer)
            .press_scale(0.95)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(on_press)
    }
}

/// `LINK`: `text-sm font-medium text-ink-2`, ink and underlined on hover.
fn link(t: &Theme, key: &str, label: &str, go: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    el().key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .self_start()
        .hover_group()
        .on_press(go)
        .child(
            text(label.to_owned())
                .font(sm_medium())
                .color(t.text2)
                .group_color(t.text),
        )
}

/// `Section`: a titled block (`mt-12`, `font-display text-xl font-bold`, `mt-4`).
fn section(t: &Theme, key: &str, title: &str, body: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .mt(48.0)
        .gap(16.0)
        .child(
            text(title.to_owned())
                .font(display(20.0, 28.0))
                .color(t.text)
                .role("heading")
                .level(2),
        )
        .child(body)
}

/// A placeholder while the account or its devices load (`h-24 animate-pulse rounded-3xl
/// bg-wash`).
fn placeholder(t: &Theme) -> El {
    ui::pulse(
        el().w_full()
            .h(96.0)
            .radius(24.0)
            .fill(t.hover)
            .a11y_hidden(),
    )
}

/// A person's picture, or their initials while there is none (`Avatar`). Decorative: the
/// name is always beside it. The picture is fetched once it shows, as covers are.
pub(super) fn avatar(s: &State, name: &str, size: f32, initials_font: TextStyle) -> El {
    let url = s.account_page.avatar.as_deref();
    avatar_of(s, url, Size::Tile, name, size, initials_font)
}

/// [`avatar`] of any account's picture (the admin lists show everyone's), kept at `which`.
pub(super) fn avatar_of(
    s: &State,
    url: Option<&str>,
    which: Size,
    name: &str,
    size: f32,
    initials_font: TextStyle,
) -> El {
    let t = &s.theme;
    let frame = el()
        .size(size, size)
        .radius(size / 2.0)
        .clip_rounded(size / 2.0)
        .fill(t.press)
        .center()
        .a11y_hidden();
    if let Some(pixels) = s.art.get(url, which) {
        return frame.child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill));
    }
    let frame = match url {
        Some(url) => {
            let url = url.to_owned();
            frame.on_intersection(
                rune::IntersectionSpec::new().threshold(0.0),
                move |s: &mut State, e: rune::IntersectionEntry, _: &mut Tx| {
                    if e.is_intersecting {
                        s.art.see(&url, which);
                    }
                },
            )
        }
        None => frame,
    };
    frame.child(
        text(model::initials(name))
            .font(initials_font)
            .color(t.text),
    )
}

// ---------------------------------------------------------------- the page

pub fn account(s: &State, width: f32) -> El {
    let t = &s.theme;
    let avail = (width - 2.0 * PAGE_PAD).max(320.0);
    let two = width >= LG;
    let (side_w, main_w) = if two {
        (SIDE, avail - SIDE - COLUMN_GAP)
    } else {
        (avail, avail)
    };
    let who = if s.account.restoring {
        placeholder(t)
    } else if s.account.user.is_some() {
        signed_in(s, side_w)
    } else if s.account.offline {
        offline(t)
    } else {
        signed_out(s)
    };
    let who = col().key("account-who").w(side_w).child(who);
    let heard = col()
        .key("account-listening")
        .w(main_w)
        .child(listening_section(s, main_w, width));
    let body = if two {
        row()
            .w_full()
            .gap(COLUMN_GAP)
            .items_start()
            .child(who)
            .child(heard)
    } else {
        col().w_full().gap(48.0).child(who).child(heard)
    };
    col()
        .w_full()
        .gap(32.0)
        .child(page_title(t, width))
        .child(body)
}

/// `PageTitle`.
fn page_title(t: &Theme, width: f32) -> El {
    text("Tài khoản")
        .font(font::page_title(width))
        .color(t.text)
        .role("heading")
        .level(1)
}

/// Signed in on this device, but the server cannot be reached to show the account (`Offline`).
fn offline(t: &Theme) -> El {
    col()
        .key("account-offline")
        .w_full()
        .gap(8.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(glyph(Glyph::CloudOff, 20.0, t.text))
                .child(
                    text("Đang ngoại tuyến")
                        .font(display(20.0, 28.0))
                        .color(t.text),
                ),
        )
        .child(
            text(
                "Bạn vẫn đăng nhập trên thiết bị này. Khi có mạng lại, Musify tự kết nối lại tài \
                 khoản; trong lúc này nhạc đã tải về vẫn phát được.",
            )
            .font(base())
            .color(t.text2)
            .wrap(),
        )
}

// ---------------------------------------------------------------- signed out

fn signed_out(s: &State) -> El {
    let t = &s.theme;
    let page = &s.account_page;
    let form = match page.mode {
        Mode::SignIn => sign_in_form(s),
        Mode::Reset => reset_form(s),
        Mode::Register => match &page.register.sent {
            Some(sent) => text(sent.clone())
                .key("account-register-sent")
                .role("status")
                .font(base())
                .color(t.text)
                .wrap()
                .w_full()
                .padding(20.0)
                .radius(24.0)
                .fill(t.hover),
            None => register_form(s),
        },
    };
    col()
        .key("account-signed-out")
        .w_full()
        .child(
            text(
                "Thư viện của bạn đang được lưu trên thiết bị này và dùng được ngay. Đăng nhập để \
                 dùng các tính năng cần tài khoản.",
            )
            .font(base())
            .color(t.text2)
            .wrap(),
        )
        .child(row().mt(24.0).child(mode_switch(s)))
        .child(col().w_full().mt(24.0).child(form))
}

/// "Đăng nhập" | "Đăng ký": `rounded-full bg-wash p-1`, the chosen one in ink.
fn mode_switch(s: &State) -> El {
    let t = &s.theme;
    let mut group = row()
        .key("account-mode")
        .role("group")
        .label("Hình thức")
        .gap(4.0)
        .padding(4.0)
        .radius(22.0)
        .fill(t.hover);
    for (mode, label, key) in [
        (Mode::SignIn, "Đăng nhập", "account-mode-sign-in"),
        (Mode::Register, "Đăng ký", "account-mode-register"),
    ] {
        // The reset form belongs to signing in.
        let on = s.account_page.mode == mode
            || (mode == Mode::SignIn && s.account_page.mode == Mode::Reset);
        group = group.child(
            el().key(key)
                .role("button")
                .label(label)
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(16.0)
                .radius(18.0)
                .center()
                .fill(if on { t.text } else { Color::TRANSPARENT })
                .hover_group()
                .on_press(move |s: &mut State| account::show_mode(s, mode))
                .child(
                    text(label)
                        .font(sm_medium())
                        .color(if on { t.on_accent } else { t.text2 })
                        .group_color(if on { t.on_accent } else { t.text }),
                ),
        );
    }
    group
}

fn sign_in_form(s: &State) -> El {
    let t = &s.theme;
    let form = &s.account_page.sign_in;
    let id = input(
        t,
        &form.id,
        "account-sign-in-id",
        "E-mail hoặc tên tài khoản",
    )
    .on_edit(|s: &mut State| &mut s.account_page.sign_in.id)
    .on_submit(|_: &mut State, tx: &mut Tx| tx.focus("account-sign-in-password", true));
    let password = input(t, &form.password, "account-sign-in-password", "Mật khẩu")
        .secure()
        .on_edit(|s: &mut State| &mut s.account_page.sign_in.password)
        .on_submit(|s: &mut State, _: &mut Tx| account::submit_sign_in(s));
    let mut out = col()
        .key("account-sign-in")
        .w_full()
        .gap(16.0)
        .child(field(t, "E-mail hoặc tên tài khoản", id, None))
        .child(field(t, "Mật khẩu", password, None));
    if let Some(p) = problem(t, "account-sign-in-error", &form.error) {
        out = out.child(p);
    }
    out = out.child(primary(
        t,
        "account-sign-in-submit",
        if form.busy {
            "Đang đăng nhập…"
        } else {
            "Đăng nhập"
        },
        form.busy,
        |s: &mut State, _: &mut Tx| account::submit_sign_in(s),
    ));
    // Offered only when the server can send the codes.
    if s.account.options.password_reset {
        out = out.child(link(
            t,
            "account-forgot",
            "Quên mật khẩu?",
            |s: &mut State, tx: &mut Tx| {
                account::show_mode(s, Mode::Reset);
                tx.focus_when_shown("account-reset-email", true);
            },
        ));
    }
    out
}

fn register_form(s: &State) -> El {
    let t = &s.theme;
    let form = &s.account_page.register;
    let submit = |s: &mut State, _: &mut Tx| account::submit_register(s);
    let name = input(t, &form.full_name, "account-register-name", "Tên hiển thị")
        .on_edit(|s: &mut State| &mut s.account_page.register.full_name)
        .on_submit(submit);
    let email = input(t, &form.email, "account-register-email", "E-mail")
        .on_edit(|s: &mut State| &mut s.account_page.register.email)
        .on_submit(submit);
    let password = input(t, &form.password, "account-register-password", "Mật khẩu")
        .secure()
        .on_edit(|s: &mut State| &mut s.account_page.register.password)
        .on_submit(submit);
    let note = input(
        t,
        &form.note,
        "account-register-note",
        "Lời nhắn cho quản trị viên (không bắt buộc)",
    )
    .max_len(200)
    .on_edit(|s: &mut State| &mut s.account_page.register.note)
    .on_submit(submit);
    let mut out = col()
        .key("account-register")
        .w_full()
        .gap(16.0)
        .child(field(t, "Tên hiển thị", name, None))
        .child(field(t, "E-mail", email, None))
        .child(field(
            t,
            "Mật khẩu",
            password,
            Some((
                "account-register-password-hint",
                format!("Ít nhất {} ký tự.", model::MIN_PASSWORD_LENGTH),
            )),
        ))
        .child(field(
            t,
            "Lời nhắn cho quản trị viên (không bắt buộc)",
            note,
            None,
        ));
    if let Some(p) = problem(t, "account-register-error", &form.error) {
        out = out.child(p);
    }
    out.child(primary(
        t,
        "account-register-submit",
        if form.busy {
            "Đang gửi…"
        } else {
            "Gửi yêu cầu đăng ký"
        },
        form.busy,
        submit,
    ))
}

/// "Quên mật khẩu?": an address to send a code to, then the code and a new password
/// (`ForgotPassword`).
fn reset_form(s: &State) -> El {
    let t = &s.theme;
    let form = &s.account_page.reset;
    let mut out = col().key("account-reset").w_full().gap(16.0);
    match &form.sent {
        None => {
            let email = input(t, &form.email, "account-reset-email", "E-mail")
                .on_edit(|s: &mut State| &mut s.account_page.reset.email)
                .on_submit(|s: &mut State, _: &mut Tx| account::ask_reset_code(s));
            out = out
                .child(
                    text(
                        "Nhập e-mail của tài khoản. Musify sẽ gửi tới đó một mã 6 chữ số để đặt \
                         mật khẩu mới.",
                    )
                    .key("account-reset-intro")
                    .font(sm())
                    .color(t.text2)
                    .wrap(),
                )
                .child(field(t, "E-mail", email, None));
            if let Some(p) = problem(t, "account-reset-error", &form.error) {
                out = out.child(p);
            }
            out = out.child(primary(
                t,
                "account-reset-ask",
                if form.busy {
                    "Đang gửi…"
                } else {
                    "Gửi mã xác nhận"
                },
                form.busy,
                |s: &mut State, _: &mut Tx| account::ask_reset_code(s),
            ));
        }
        Some(sent) => {
            let submit = |s: &mut State, _: &mut Tx| account::confirm_reset(s);
            let code = input(t, &form.code, "account-reset-code", "Mã xác nhận")
                .on_edit(|s: &mut State| &mut s.account_page.reset.code)
                .on_input_change(|s: &mut State, _: &mut Tx| account::filter_code(s))
                .on_submit(submit);
            let password = input(t, &form.password, "account-reset-password", "Mật khẩu mới")
                .secure()
                .on_edit(|s: &mut State| &mut s.account_page.reset.password)
                .on_submit(submit);
            let again = input(
                t,
                &form.again,
                "account-reset-again",
                "Nhập lại mật khẩu mới",
            )
            .secure()
            .on_edit(|s: &mut State| &mut s.account_page.reset.again)
            .on_submit(submit);
            out = out
                .child(
                    text(sent.clone())
                        .key("account-reset-sent")
                        .role("status")
                        .font(sm())
                        .color(t.text)
                        .wrap()
                        .w_full()
                        .padding(16.0)
                        .radius(24.0)
                        .fill(t.hover),
                )
                .child(field(
                    t,
                    "Mã xác nhận",
                    code,
                    Some((
                        "account-reset-code-hint",
                        "Mã có hiệu lực trong 10 phút.".to_owned(),
                    )),
                ))
                .child(field(
                    t,
                    "Mật khẩu mới",
                    password,
                    Some((
                        "account-reset-password-hint",
                        format!("Ít nhất {} ký tự.", model::MIN_PASSWORD_LENGTH),
                    )),
                ))
                .child(field(t, "Nhập lại mật khẩu mới", again, None));
            if let Some(p) = problem(t, "account-reset-error", &form.error) {
                out = out.child(p);
            }
            out = out
                .child(primary(
                    t,
                    "account-reset-confirm",
                    if form.busy {
                        "Đang lưu…"
                    } else {
                        "Đặt mật khẩu mới"
                    },
                    form.busy,
                    submit,
                ))
                .child(link(
                    t,
                    "account-reset-again-link",
                    "Gửi lại mã hoặc dùng e-mail khác",
                    |s: &mut State, _: &mut Tx| account::reset_again(s),
                ));
        }
    }
    out.child(link(
        t,
        "account-reset-back",
        "Quay lại đăng nhập",
        |s: &mut State, _: &mut Tx| account::show_mode(s, Mode::SignIn),
    ))
}

// ---------------------------------------------------------------- signed in

fn signed_in(s: &State, width: f32) -> El {
    let t = &s.theme;
    let Some(user) = &s.account.user else {
        return el();
    };
    let name = model::display_name(user);
    let mut who = user
        .email
        .clone()
        .or_else(|| user.user_name.clone())
        .unwrap_or_default();
    if user.role.as_deref() == Some("admin") {
        who.push_str(" · Quản trị viên");
    }
    let lib = s.library.synced();
    col()
        .key("account-signed-in")
        .w_full()
        .child(picture(s, &name))
        .child(name_line(s, &name))
        .child(
            text(who)
                .key("account-email")
                .font(base())
                .color(t.text2)
                .wrap(),
        )
        .child(figures_row(
            t,
            width,
            &[
                ("Yêu thích", lib.favorites.len()),
                ("Playlist", lib.playlists.len()),
                ("Đã tải", s.downloads.count()),
            ],
        ))
        .child(sync_line(s))
        .child(row().mt(32.0).child(action(
            t,
            "account-sign-out",
            "Đăng xuất",
            Some(Glyph::LogOut),
            true,
            account::sign_out,
        )))
        .child(security(s))
}

/// The picture, and the two things to do with it (`Picture`).
fn picture(s: &State, name: &str) -> El {
    let t = &s.theme;
    let page = &s.account_page;
    let busy = page.avatar_busy;
    let has = page.avatar.is_some();
    let mut buttons = row().gap(8.0).flex_wrap().child(action(
        t,
        "account-picture-choose",
        if has {
            "Đổi ảnh"
        } else {
            "Đặt ảnh đại diện"
        },
        Some(Glyph::ImageUp),
        !busy,
        account::choose_picture,
    ));
    if has {
        buttons = buttons.child(action(
            t,
            "account-picture-remove",
            "Xóa ảnh",
            Some(Glyph::Trash),
            !busy,
            |s: &mut State, _: &mut Tx| account::remove_picture(s),
        ));
    }
    let face = avatar(s, name, 96.0, display(30.0, 36.0));
    row()
        .key("account-picture")
        .w_full()
        .gap(20.0)
        .center_y()
        .busy(busy)
        // `animate-pulse` while the picture is being sent.
        .child(if busy { ui::pulse(face) } else { face })
        .child(buttons.grow(1.0).shrink().min_w(0.0))
}

/// The name, with a way to change it in place (`Name`).
fn name_line(s: &State, name: &str) -> El {
    let t = &s.theme;
    let Some(edit) = &s.account_page.name else {
        return row()
            .key("account-name")
            .w_full()
            .mt(20.0)
            .gap(8.0)
            .items_start()
            .child(
                text(name.to_owned())
                    .font(display(30.0, 36.0))
                    .color(t.text)
                    .wrap()
                    .shrink()
                    .min_w(0.0),
            )
            .child(
                el().key("account-name-edit")
                    .role("button")
                    .label("Đổi tên hiển thị")
                    .help("Đổi tên hiển thị")
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .mt(4.0)
                    .size(32.0, 32.0)
                    .radius(16.0)
                    .center()
                    .hover_fill(t.hover)
                    .on_press(account::start_rename)
                    .child(glyph(Glyph::Pencil, 16.0, t.text2)),
            );
    };
    let field = input(t, &edit.edit, "account-name-field", "Tên hiển thị")
        .max_len(120)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        // The editor may close in the same turn an edit arrives (Escape, "Lưu tên").
        .on_edit_opt(|s: &mut State| s.account_page.name.as_mut().map(|n| &mut n.edit))
        .on_submit(|s: &mut State, _: &mut Tx| account::save_name(s));
    let square = |key: &str, label: &str, which: Glyph, ink: Color| {
        el().key(key.to_owned())
            .role("button")
            .label(label.to_owned())
            .help(label.to_owned())
            .focusable(!edit.busy)
            .disabled(edit.busy)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .size(44.0, 44.0)
            .radius(22.0)
            .center()
            .hover_fill(t.hover)
            .child(glyph(which, 20.0, ink))
    };
    row()
        .key("account-name")
        .w_full()
        .mt(20.0)
        .gap(8.0)
        .center_y()
        .child(field)
        .child(
            square("account-name-save", "Lưu tên", Glyph::Check, t.text)
                .on_press(|s: &mut State| account::save_name(s)),
        )
        .child(
            square("account-name-cancel", "Huỷ đổi tên", Glyph::Close, t.text2)
                .on_press(|s: &mut State| account::cancel_rename(s)),
        )
}

/// Counts in a grid of three (`grid-cols-3 gap-4`), each a large figure over its label.
fn figures_row(t: &Theme, width: f32, items: &[(&str, usize)]) -> El {
    let cell = (width - 2.0 * 16.0) / 3.0;
    let mut out = row().key("account-counts").w_full().mt(32.0).gap(16.0);
    for (label, count) in items {
        out = out.child(
            col()
                .w(cell)
                .role("group")
                .label(format!("{label}: {count}"))
                .child(
                    text(model::format_count(*count as u64))
                        .font(figures(36.0, 40.0))
                        .color(t.text),
                )
                .child(text((*label).to_owned()).font(sm()).color(t.text2)),
        );
    }
    out
}

/// Where the library and the settings live now that there is an account (`SyncLine`).
/// The status is the library's: the settings' round runs beside it.
fn sync_line(s: &State) -> El {
    let t = &s.theme;
    let (line, failed) = match s.sync.status() {
        Status::Syncing => ("Đang đồng bộ thư viện và cài đặt…".to_owned(), false),
        Status::Offline => (
            "Ngoại tuyến: thư viện sẽ đồng bộ khi có mạng.".to_owned(),
            false,
        ),
        Status::Error(problem) if !problem.is_empty() => {
            (format!("Chưa đồng bộ được: {problem}"), true)
        }
        Status::Error(_) => ("Chưa đồng bộ được.".to_owned(), true),
        Status::Synced(Some(at)) => (
            format!(
                "Thư viện và cài đặt đồng bộ với tài khoản · lúc {}",
                model::format_clock(at as i64)
            ),
            false,
        ),
        Status::Synced(None) | Status::Off => (
            "Thư viện và cài đặt đồng bộ với tài khoản.".to_owned(),
            false,
        ),
    };
    text(line)
        .key("account-sync")
        .live_region(rune::LiveRegion::Polite)
        .font(xs())
        .color(if failed { t.warn } else { t.text3 })
        .wrap()
        .mt(8.0)
}

/// Password, devices, and leaving: what only the account's owner may do (`Security`).
fn security(s: &State) -> El {
    let t = &s.theme;
    let page = &s.account_page;
    let fixed = page.profile.ready().is_some_and(|p| p.password_fixed);
    let password = if fixed {
        text(
            "Mật khẩu của tài khoản chủ máy chủ được đặt bằng biến ADMIN_PASSWORD trên máy chủ; \
             đổi ở đó rồi khởi động lại máy chủ.",
        )
        .font(sm())
        .color(t.text2)
        .wrap()
    } else {
        password_form(s)
    };
    let mut out = col()
        .w_full()
        .child(section(t, "account-password", "Mật khẩu", password))
        .child(section(
            t,
            "account-devices",
            "Thiết bị đang đăng nhập",
            devices(s),
        ));
    if page.profile.ready().is_some_and(|p| !p.is_owner) {
        out = out.child(section(
            t,
            "account-delete",
            "Xóa tài khoản",
            col()
                .w_full()
                .child(
                    text(
                        "Xóa tài khoản xóa luôn ảnh đại diện, lịch sử nghe trên máy chủ và thư \
                         viện đã đồng bộ. Thư viện trên thiết bị này vẫn còn.",
                    )
                    .font(sm())
                    .color(t.text2)
                    .wrap(),
                )
                .child(row().mt(16.0).child(danger_action(
                    t,
                    "account-delete-open",
                    "Xóa tài khoản",
                    Some(Glyph::Trash),
                    true,
                    account::open_delete,
                ))),
        ));
    }
    out
}

fn password_form(s: &State) -> El {
    let t = &s.theme;
    let form = &s.account_page.password;
    let submit = |s: &mut State, _: &mut Tx| account::change_password(s);
    let current = input(
        t,
        &form.current,
        "account-password-current",
        "Mật khẩu hiện tại",
    )
    .secure()
    .on_edit(|s: &mut State| &mut s.account_page.password.current)
    .on_submit(submit);
    let next = input(t, &form.next, "account-password-next", "Mật khẩu mới")
        .secure()
        .on_edit(|s: &mut State| &mut s.account_page.password.next)
        .on_submit(submit);
    let again = input(
        t,
        &form.again,
        "account-password-again",
        "Nhập lại mật khẩu mới",
    )
    .secure()
    .on_edit(|s: &mut State| &mut s.account_page.password.again)
    .on_submit(submit);
    let mut out = col()
        .w_full()
        .gap(16.0)
        .child(field(t, "Mật khẩu hiện tại", current, None))
        .child(field(
            t,
            "Mật khẩu mới",
            next,
            Some((
                "account-password-next-hint",
                format!(
                    "Ít nhất {} ký tự. Các thiết bị khác sẽ được đăng xuất.",
                    model::MIN_PASSWORD_LENGTH
                ),
            )),
        ))
        .child(field(t, "Nhập lại mật khẩu mới", again, None));
    if let Some(p) = problem(t, "account-password-problem", &form.problem) {
        out = out.child(p);
    }
    out.child(action(
        t,
        "account-password-submit",
        if form.busy {
            "Đang đổi…"
        } else {
            "Đổi mật khẩu"
        },
        Some(Glyph::Key),
        !form.busy,
        submit,
    ))
}

/// The devices signed in to the account, and signing them out (`Devices`).
fn devices(s: &State) -> El {
    let t = &s.theme;
    let page = &s.account_page;
    let list = match &page.devices {
        Load::Idle | Load::Loading => return placeholder(t),
        Load::Failed(e) => {
            return problem(t, "account-devices-error", &Some(e.clone())).unwrap_or_else(el);
        }
        Load::Ready(list) => list,
    };
    let mut rows = col().key("account-device-list").role("list").w_full();
    for (i, device) in list.iter().enumerate() {
        if i > 0 {
            rows = rows.child(el().w_full().h(1.0).fill(t.line).a11y_hidden());
        }
        rows = rows.child(device_row(s, device));
    }
    let mut out = col().w_full().child(rows);
    if list.iter().any(|d| !d.current) {
        out = out.child(row().mt(12.0).child(action(
            t,
            "account-devices-end-others",
            "Đăng xuất mọi thiết bị khác",
            Some(Glyph::LogOut),
            !page.ending_others,
            |s: &mut State, _: &mut Tx| account::end_other_devices(s),
        )));
    }
    out
}

fn device_row(s: &State, device: &Device) -> El {
    let t = &s.theme;
    let mut title = row().gap(8.0).center_y().min_w(0.0).child(
        text(device.label.clone())
            .font(base_medium())
            .color(t.text)
            .truncate()
            .shrink(),
    );
    if device.current {
        title = title.child(
            text("Thiết bị này")
                .font(TextStyle::new(12.0, 600.0).lh(16.0))
                .color(t.text2)
                .px(8.0)
                .py(2.0)
                .radius(10.0)
                .fill(t.hover),
        );
    }
    let mut line = row()
        .key(format!("account-device-{}", device.id))
        .role("listitem")
        .w_full()
        .py(12.0)
        .gap(12.0)
        .center_y()
        .child(glyph(Glyph::Devices, 20.0, t.text3))
        .child(
            col().grow(1.0).shrink().min_w(0.0).child(title).child(
                text(format!(
                    "Dùng lần cuối {} · đăng nhập {}",
                    model::format_when(device.last_used_at),
                    model::format_when(device.created_at)
                ))
                .font(xs())
                .color(t.text3)
                .wrap(),
            ),
        );
    if !device.current {
        let id = device.id.clone();
        let enabled = !s.account_page.ending;
        let mut end = el()
            .key(format!("account-device-end-{}", device.id))
            .role("button")
            .label(format!("Đăng xuất {}", device.label))
            .focusable(enabled)
            .disabled(!enabled)
            .press_on_return()
            .h(32.0)
            .px(12.0)
            .radius(16.0)
            .center()
            .hover_group()
            .child(
                text("Đăng xuất")
                    .font(sm_medium())
                    .color(t.text2)
                    .group_color(t.text),
            );
        if enabled {
            end = end
                .cursor(Cursor::Pointer)
                .hover_fill(t.hover)
                .on_press(move |s: &mut State| account::end_device(s, id.clone()));
        } else {
            end = end.opacity(0.5);
        }
        line = line.child(end);
    }
    line
}

// ---------------------------------------------------------------- what this device has heard

/// "Thói quen nghe": totals, the tracks and the artists played most (`Listening`).
fn listening_section(s: &State, width: f32, window_w: f32) -> El {
    let t = &s.theme;
    let stats = &s.library.stats;
    let summary = listening::summarize(stats);
    // The title, and the way to the story of what was heard (`flex flex-wrap items-center
    // justify-between gap-3`).
    let mut out = col().w_full().child(
        row()
            .w_full()
            .gap(12.0)
            .flex_wrap()
            .center_y()
            .justify_between()
            .child(
                text("Thói quen nghe")
                    .key("account-listening-title")
                    .font(display(24.0, 32.0))
                    .color(t.text)
                    .role("heading")
                    .level(2),
            )
            .child(
                row()
                    .key("account-to-conclude")
                    .role("link")
                    .label("Xem Musify Conclude")
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .h(40.0)
                    .px(16.0)
                    .gap(8.0)
                    .center_y()
                    .radius(20.0)
                    .fill(t.hover)
                    .hover_fill(t.press)
                    .press_scale(0.96)
                    .press_motion(motion::snappy(), motion::snappy())
                    .on_press(|s: &mut State| {
                        crate::conclude::open(s, crate::conclude::At::own(None))
                    })
                    .child(super::admin::ui::glyph(
                        super::admin::ui::Glyph::Gift,
                        16.0,
                        t.text,
                    ))
                    .child(
                        text("Xem Musify Conclude")
                            .font(sm_semibold())
                            .color(t.text),
                    ),
            ),
    );
    if summary.plays == 0 {
        return out.child(
            text(
                "Chưa có gì để đếm. Một bài được tính là đã nghe khi bạn nghe khoảng nửa phút \
                 (hoặc nửa bài, với bài ngắn); bấm qua ngay thì không tính.",
            )
            .key("account-listening-empty")
            .font(base())
            .color(t.text2)
            .wrap()
            .mt(12.0),
        );
    }
    out = out.child(totals(t, &summary, width));

    let tracks = listening::top_tracks(stats, listening::TOP_COUNT);
    let artists = listening::top_artists(stats, listening::TOP_COUNT);
    let list: Vec<crate::api::Track> = tracks.iter().map(|st| st.track.to_track()).collect();
    let mut rows = col().w_full().mt(8.0).role("list");
    for (i, stat) in tracks.iter().enumerate() {
        rows = rows.child(ui::track_row_led(
            s,
            account::TOP_LIST,
            &list,
            i,
            Some(format!("{}×", stat.count)),
        ));
    }
    let two = window_w >= XL;
    let gap = 48.0;
    let (tracks_w, artists_w) = if two {
        ((width - gap) * 0.6, (width - gap) * 0.4)
    } else {
        (width, width)
    };
    let heading = |label: &str| {
        text(label.to_owned())
            .font(sm_semibold())
            .color(t.text2)
            .role("heading")
            .level(3)
    };
    let tracks_col = col()
        .key("account-top-tracks")
        .w(tracks_w)
        .child(heading("Nghe nhiều nhất"))
        .child(rows);
    let artists_col = col()
        .key("account-top-artists")
        .w(artists_w)
        .child(heading("Nghệ sĩ nghe nhiều nhất"))
        .child(top_artists(t, &artists, artists_w));
    let lists = if two {
        row()
            .w_full()
            .mt(40.0)
            .gap(gap)
            .items_start()
            .child(tracks_col)
            .child(artists_col)
    } else {
        col()
            .w_full()
            .mt(40.0)
            .gap(40.0)
            .child(tracks_col)
            .child(artists_col)
    };
    let mut note = match summary.since {
        Some(since) => format!(
            "Đếm trên thiết bị này từ {}.",
            model::format_day(since as i64)
        ),
        None => "Đếm trên thiết bị này.".to_owned(),
    };
    if s.account.user.is_some() {
        note.push_str(
            " Khi bạn đăng nhập, mỗi lượt nghe (tên bài, nghệ sĩ và độ dài) cũng được ghi trên \
             máy chủ để quản trị viên xem thống kê chung, và để Musify Conclude của bạn gộp được \
             mọi thiết bị.",
        );
    }
    let confirming = s.account_page.confirming_clear();
    let clear_label = if confirming {
        "Nhấn lần nữa để xóa số liệu"
    } else {
        "Xóa số liệu trên thiết bị này"
    };
    out.child(lists)
        .child(
            text(note)
                .key("account-listening-note")
                .font(sm())
                .color(t.text3)
                .wrap()
                .mt(32.0),
        )
        .child(
            row().mt(12.0).child(
                el().key("account-listening-clear")
                    .role("button")
                    .label(clear_label)
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .h(36.0)
                    .px(16.0)
                    .radius(18.0)
                    .center()
                    .fill(t.hover)
                    .hover_fill(t.press)
                    .press_scale(0.96)
                    .press_motion(motion::snappy(), motion::snappy())
                    .on_press(|s: &mut State| account::clear_stats(s))
                    .child(text(clear_label).font(sm_semibold()).color(t.text)),
            ),
        )
}

/// Four figures (`grid-cols-2 sm:grid-cols-4 gap-x-8 gap-y-6`); the window is always wider
/// than `sm`.
fn totals(t: &Theme, summary: &listening::Summary, width: f32) -> El {
    let figures_list = [
        ("Lượt nghe", model::format_count(summary.plays)),
        (
            "Thời gian nghe",
            crate::browse::format_listening(summary.seconds),
        ),
        ("Bài khác nhau", model::format_count(summary.tracks as u64)),
        ("Nghệ sĩ", model::format_count(summary.artists as u64)),
    ];
    let cell = (width - 3.0 * 32.0) / 4.0;
    let mut out = row()
        .key("account-totals")
        .w_full()
        .mt(24.0)
        .gap(32.0)
        .items_start();
    for (label, value) in figures_list {
        out = out.child(
            col()
                .w(cell)
                .role("group")
                .label(format!("{label}: {value}"))
                .child(text(value).font(figures(36.0, 45.0)).color(t.text).wrap())
                .child(text(label).font(sm()).color(t.text2)),
        );
    }
    out
}

/// Artists with their plays and a bar against the most played (`Listening`'s artist list).
/// The name opens the artist, looked up by name as the web's `/artist/name/…` does.
fn top_artists(t: &Theme, artists: &[listening::ArtistStat], width: f32) -> El {
    let most = artists.first().map_or(1, |a| a.plays.max(1)) as f32;
    let mut out = col().w_full().mt(12.0).gap(12.0).role("list");
    for (i, artist) in artists.iter().enumerate() {
        let name = artist.name.clone();
        out = out.child(
            col()
                .key(format!("account-artist-{i}"))
                .role("listitem")
                .w_full()
                .child(
                    row()
                        .w_full()
                        .gap(16.0)
                        .items_baseline()
                        .justify_between()
                        .child(
                            text(artist.name.clone())
                                .key(format!("account-artist-{i}-link"))
                                .role("link")
                                .label(artist.name.clone())
                                .focusable(true)
                                .press_on_return()
                                .cursor(Cursor::Pointer)
                                .font(base_medium())
                                .color(t.text)
                                .truncate()
                                .shrink()
                                .min_w(0.0)
                                .on_press(move |s: &mut State| s.open_artist_named(name.clone())),
                        )
                        .child(
                            text(format!("{} lượt", model::format_count(artist.plays)))
                                .font(sm().features("'tnum' 1"))
                                .color(t.text2),
                        ),
                )
                .child(
                    el().w_full()
                        .mt(6.0)
                        .h(4.0)
                        .radius(2.0)
                        .fill(t.hover)
                        .a11y_hidden()
                        .child(
                            el().w(width * artist.plays as f32 / most)
                                .h_full()
                                .radius(2.0)
                                .fill(t.text2),
                        ),
                ),
        );
    }
    out
}

// ---------------------------------------------------------------- over the window

/// "Xóa tài khoản?": the password confirms it (`DeleteAccount`'s `Dialog`).
pub fn delete_dialog(s: &State) -> Option<El> {
    let t = &s.theme;
    let dialog = s.account_page.delete.as_ref()?;
    let busy = dialog.busy;
    let password = input(t, &dialog.password, "account-delete-password", "Mật khẩu")
        .secure()
        .on_edit_opt(|s: &mut State| s.account_page.delete.as_mut().map(|d| &mut d.password))
        .on_submit(|s: &mut State, _: &mut Tx| account::confirm_delete(s));
    let mut head = row().w_full().gap(16.0).items_start().child(
        col()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .child(
                text("Xóa tài khoản?")
                    .key("account-delete-title")
                    .font(display(24.0, 32.0))
                    .color(t.text)
                    .role("heading")
                    .level(2),
            )
            .child(
                text("Không hoàn tác được. Nhập mật khẩu để xác nhận.")
                    .key("account-delete-description")
                    .font(sm())
                    .color(t.text2)
                    .wrap()
                    .mt(4.0),
            ),
    );
    if !busy {
        head = head.child(
            el().key("account-delete-close")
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
                .on_press(|s: &mut State| account::close_delete(s))
                .child(glyph(Glyph::Close, 20.0, t.text2)),
        );
    }
    let mut body = col()
        .w_full()
        .gap(16.0)
        .mt(20.0)
        .child(field(t, "Mật khẩu", password, None));
    if let Some(p) = problem(t, "account-delete-error", &dialog.error) {
        body = body.child(p);
    }
    body = body.child(
        row()
            .w_full()
            .pt(8.0)
            .gap(8.0)
            .justify_end()
            .child(action(
                t,
                "account-delete-cancel",
                "Huỷ",
                None,
                !busy,
                |s: &mut State, _: &mut Tx| account::close_delete(s),
            ))
            .child(danger_action(
                t,
                "account-delete-confirm",
                if busy {
                    "Đang xóa…"
                } else {
                    "Xóa vĩnh viễn"
                },
                None,
                !busy && !dialog.password.text.is_empty(),
                |s: &mut State, _: &mut Tx| account::confirm_delete(s),
            )),
    );
    let panel = glass_panel_with(mark::ACCOUNT_DIALOG, 28.0, Variant::Panel, Optics::DEFAULT)
        .key("account-delete-dialog")
        .role("dialog")
        .labelled_by("account-delete-title")
        .described_by("account-delete-description")
        .w(448.0)
        .modal(true, |s: &mut State| account::close_delete(s))
        .child(col().w_full().padding(28.0).child(head).child(body));
    Some(
        // The scrim fades beside the dialog, not around it (`glass::host`).
        crate::glass::host(el())
            .key("account-delete-layer")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .child(
                el().key("account-delete-backdrop")
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .fill(Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.42,
                    })
                    .transition(rune::Transition::opacity()),
            )
            .child(panel),
    )
}
