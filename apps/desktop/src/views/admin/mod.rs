//! Quản trị (`apps/web/src/features/admin/AdminPage.tsx`): the admin area's frame, a strip of
//! its sections, and the section on show. Each section is one file here, as on the web:
//! `overview` (Overview.tsx), `requests` (Requests.tsx), `users` (Users.tsx), `notices`
//! (Announcements.tsx), `conclude` (ConcludeAdmin.tsx), `server` (Server.tsx). The dialogs and
//! the lists that drop down go over the whole window (`overlays`). The data and what the forms do
//! are `crate::admin`.

mod conclude;
mod dialogs;
mod notices;
mod overview;
mod requests;
mod select;
mod server;
pub(in crate::views) mod ui;
mod users;

use rune::{Cursor, El, Tx, col, el, row, text};

use super::PAGE_PAD;
use crate::admin::{self, Tab};
use crate::app::{Route, State};
use crate::theme::{font, motion};
use ui::{Glyph, glyph};

/// The glass marks this page uses, in the block it was given: only one of a kind shows at once.
pub(super) mod mark {
    /// A dialog.
    pub const DIALOG: u32 = 80;
    /// A list that drops down: an account's menu, or a select's choices.
    pub const POPOVER: u32 = 81;
}

/// Where the web's breakpoints fall: the window is the viewport here.
pub(super) const LG: f32 = 1024.0;
pub(super) const XL: f32 = 1280.0;
pub(super) const XXL: f32 = 1536.0;

/// The width a section has: the window less the page's padding.
pub(super) fn avail(width: f32) -> f32 {
    (width - 2.0 * PAGE_PAD).max(320.0)
}

/// A tab's icon (`TABS`).
fn tab_glyph(tab: Tab) -> Glyph {
    match tab {
        Tab::Overview => Glyph::Chart,
        Tab::Requests => Glyph::UserCheck,
        Tab::Users => Glyph::Users,
        Tab::Notices => Glyph::Megaphone,
        Tab::Conclude => Glyph::Gift,
        Tab::Server => Glyph::Server,
    }
}

/// The nav's account menu entry that opens this page: the web's "Quản trị" link in its settings
/// popover, for admins only.
pub(super) fn menu_link(s: &State) -> Option<El> {
    if !admin::is_admin(s) {
        return None;
    }
    let t = &s.theme;
    Some(
        row()
            .key("account-menu-admin")
            .role("link")
            .label("Quản trị")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .w_full()
            .min_h(44.0)
            .px(12.0)
            .gap(12.0)
            .center_y()
            .radius(16.0)
            .fill(t.hover)
            .hover_fill(t.press)
            .on_press(|s: &mut State, tx: &mut Tx| {
                s.account_menu = false;
                s.go(Route::Admin(Tab::Overview), tx);
            })
            .child(glyph(Glyph::ShieldCheck, 16.0, t.text2))
            .child(
                text("Quản trị")
                    .font(font::medium())
                    .color(t.text)
                    .truncate()
                    .grow(1.0)
                    .shrink(),
            )
            .child(glyph(Glyph::ChevronRight, 16.0, t.text3)),
    )
}

/// The page: its title, the strip of sections, and the one on show.
pub fn admin(s: &State, tab: Tab, width: f32) -> El {
    let t = &s.theme;
    if s.account.restoring {
        return col()
            .key("admin")
            .w_full()
            .child(ui::placeholder(t, 160.0, 24.0));
    }
    if !admin::is_admin(s) {
        return not_an_admin(s, width);
    }
    let body = match tab {
        Tab::Overview => overview::overview(s, width),
        Tab::Requests => requests::requests(s, width),
        Tab::Users => users::users(s, width),
        Tab::Notices => notices::notices(s, width),
        Tab::Conclude => conclude::conclude(s, width),
        Tab::Server => server::server(s, width),
    };
    col()
        .key("admin")
        .w_full()
        .child(
            col()
                .child(text("Musify").font(ui::sm_medium()).color(t.text2))
                .child(
                    text("Quản trị")
                        .font(font::page_title(width))
                        .color(t.text)
                        .role("heading")
                        .level(1)
                        .mt(4.0),
                ),
        )
        .child(tabs(s, tab))
        .child(col().w_full().mt(40.0).child(body))
}

/// "Trang này dành cho quản trị viên": for anyone who is not one, or after signing out here.
fn not_an_admin(s: &State, width: f32) -> El {
    let t = &s.theme;
    col()
        .key("admin")
        .w_full()
        .child(
            text("Quản trị")
                .font(font::page_title(width))
                .color(t.text)
                .role("heading")
                .level(1),
        )
        .child(
            col()
                .key("admin-not-admin")
                .w_full()
                .mt(40.0)
                .gap(8.0)
                .child(
                    text("Trang này dành cho quản trị viên")
                        .font(font::title())
                        .color(t.text)
                        .wrap(),
                )
                .child(
                    text("Đăng nhập bằng tài khoản quản trị để xem.")
                        .font(ui::base())
                        .color(t.text2)
                        .wrap(),
                )
                .child(
                    text("Đến trang Tài khoản")
                        .key("admin-to-account")
                        .role("link")
                        .label("Đến trang Tài khoản")
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .font(ui::base_semibold())
                        .color(t.text)
                        .text_decoration(rune::TextDecoration::underline(
                            0.."Đến trang Tài khoản".len(),
                        ))
                        .self_start()
                        .mt(12.0)
                        .on_press(|s: &mut State, tx: &mut Tx| s.go(Route::Account, tx)),
                ),
        )
}

/// `Tabs`: a capsule of the sections, one filled in ink that slides to the next pressed.
fn tabs(s: &State, current: Tab) -> El {
    let t = &s.theme;
    let pending = s
        .admin
        .users
        .data
        .as_deref()
        .map_or(0, crate::admin::model::pending_count);
    let mut strip = row()
        .key("admin-tabs")
        .role("navigation")
        .label("Mục quản trị")
        .padding(4.0)
        .gap(4.0)
        .radius(24.0)
        .fill(t.hover);
    for tab in Tab::ALL {
        let on = tab == current;
        let ink = if on { t.on_accent } else { t.text2 };
        let mut item = row()
            .key(format!("admin-tab-{}", tab.key()))
            .role("link")
            .label(tab.label())
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .h(40.0)
            .px(16.0)
            .gap(8.0)
            .center_y()
            .radius(20.0)
            .on_press(move |s: &mut State| admin::open_tab(s, tab));
        if on {
            item = item.child(
                el().key("admin-tab-active")
                    .matched("admin-tab")
                    .matched_motion(motion::snappy())
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radius(20.0)
                    .fill(t.text),
            );
        } else {
            item = item.hover_fill(t.press);
        }
        item = item
            .child(glyph(tab_glyph(tab), 16.0, ink))
            .child(text(tab.label()).font(font::medium()).color(ink));
        if tab == Tab::Requests && pending > 0 {
            item = item.child(
                // `tabular rounded-full bg-warn px-1.5 text-xs font-bold text-canvas`.
                text(pending.to_string())
                    .key("admin-pending-count")
                    .font(ui::tabular(rune::TextStyle::new(12.0, 700.0).lh(16.0)))
                    .color(t.bg)
                    .px(6.0)
                    .radius(8.0)
                    .fill(t.warn)
                    .label(format!("{pending} chờ duyệt")),
            );
        }
        strip = strip.child(item);
    }
    // A row that scrolls sideways when the window is narrower than it, rather than wrapping;
    // the capsule is as wide as its tabs (`w-max`).
    el().key("admin-tabs-scroll")
        .w_full()
        .mt(32.0)
        .scroll_x()
        .child(row().child(strip))
}

/// What goes over the whole window: the open dialog, then a list that drops down (the web's
/// `<select>`s and the account menu are the browser's and the popover's).
pub fn overlays(s: &State, window: (f32, f32)) -> Vec<El> {
    if !matches!(s.route, Route::Admin(_)) || !admin::is_admin(s) {
        return Vec::new();
    }
    let mut layers = Vec::new();
    layers.extend(dialogs::dialog(s, window));
    layers.extend(select::row_menu(s));
    layers.extend(select::choices(s, window.0));
    layers
}
