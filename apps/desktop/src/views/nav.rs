//! The floating navigation capsule (`apps/web/src/shell/NavBar.tsx`): the name, the pages
//! that exist, and the account. On the desktop it sits in the titlebar band.

use rune::{Color, Cursor, El, Tx, col, el, row, text};

use super::account::{Glyph, avatar, glyph};
use super::glass_panel;
use crate::app::{Route, State};
use crate::glass::{Variant, mark};
use crate::theme::{font, motion};
use crate::ui::{Icon, icon, text_button};

/// Only destinations that exist; new areas join as they are built.
const ITEMS: [(Route, &str, Icon, &str); 4] = [
    (Route::Home, "Trang chủ", Icon::Home, "nav-home"),
    (Route::Search, "Tìm kiếm", Icon::Search, "nav-search"),
    (Route::Charts, "Xếp hạng", Icon::Chart, "nav-charts"),
    (Route::Library, "Thư viện", Icon::Library, "nav-library"),
];

pub fn nav(s: &State) -> El {
    let t = &s.theme;
    let mut items = row().gap(4.0).center_y();
    for (route, label, which, key) in ITEMS {
        let stays_lit = route == Route::Charts;
        items = items.child(item(s, route, label, move |c| icon(which, 16.0, c), key));
        // Between the charts and the library, as the web lists it.
        if stays_lit {
            items = items.child(item(
                s,
                Route::Rooms,
                "Nghe chung",
                |c| super::rooms::radio_icon(16.0, c),
                "nav-rooms",
            ));
        }
    }
    let mut capsule = glass_panel(mark::NAV, 26.0, Variant::Regular)
        .key("nav")
        .role("navigation")
        .label("Điều hướng chính")
        .h(52.0)
        .child(
            row()
                .h_full()
                .padding(6.0)
                .gap(4.0)
                .center_y()
                .child(
                    text("Musify")
                        .font(font::brand())
                        .color(t.text)
                        .pl(16.0)
                        .pr(12.0)
                        .a11y_hidden(),
                )
                .child(items)
                // The web's bell, between the pages and the account, once signed in.
                .children(super::notices::bell(s))
                .child(super::settings_menu::button(s))
                .child(account_button(s)),
        );
    if s.account_menu && s.account.user.is_some() {
        capsule = capsule.child(account_menu(s));
    }
    capsule
}

fn item(
    s: &State,
    route: Route,
    label: &'static str,
    glyph: impl Fn(Color) -> El,
    key: &'static str,
) -> El {
    let t = &s.theme;
    // Pages opened from an item keep it lit (`end: false`): a room's own address too.
    let is_rooms = route == Route::Rooms;
    let on = s.route == route || (is_rooms && matches!(s.route, Route::Room(_)));
    let mut it = row()
        .key(key)
        .role("link")
        .label(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(40.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .radius(20.0)
        .on_press(move |s: &mut State, tx: &mut Tx| s.go(route.clone(), tx));
    if on {
        // One highlight that flies between items, as the web app's `layoutId="nav-active"`.
        // First, so it sits behind the icon and the label.
        it = it.child(
            el().key("nav-active")
                .matched("nav-active")
                .matched_motion(motion::snappy())
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(20.0)
                .fill(t.press),
        );
    }
    it = it.child(glyph(if on { t.text } else { t.text2 })).child(
        text(label)
            .font(font::medium())
            .color(if on { t.text } else { t.text2 }),
    );
    // A dot while in a room, whichever page is open.
    if is_rooms {
        it = it.children(super::rooms::badge(s));
    }
    it
}

/// The account, at the end of the capsule where the web app keeps its settings button. Signed
/// out it opens the account page, as the web's "Đăng nhập hoặc đăng ký" does; signed in, a
/// menu, and it shows the account's picture when there is one.
fn account_button(s: &State) -> El {
    let t = &s.theme;
    let signed_in = s.account.user.is_some();
    let face = match &s.account.user {
        Some(user) if s.account_page.avatar.is_some() => avatar(
            s,
            &crate::account::model::display_name(user),
            28.0,
            crate::theme::font::tiny(),
        ),
        _ => icon(Icon::User, 18.0, if signed_in { t.text } else { t.text2 }),
    };
    let label = if signed_in {
        "Tài khoản"
    } else {
        "Đăng nhập"
    };
    el().key("account-button")
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .fill(if s.account_menu {
            t.press
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(t.hover)
        .press_scale(0.92)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(|s: &mut State, tx: &mut Tx| {
            if s.account.user.is_some() {
                s.account_menu = !s.account_menu;
            } else {
                s.go(Route::Account, tx);
                // Here to sign in: the address field takes the keys, as the search page's does.
                tx.focus_when_shown("account-sign-in-id", false);
            }
        })
        .child(face)
}

fn account_menu(s: &State) -> El {
    let t = &s.theme;
    let name = s
        .account
        .user
        .as_ref()
        .map(crate::account::model::display_name)
        .unwrap_or_default();
    glass_panel(mark::MENU, 20.0, Variant::Panel)
        .key("account-menu")
        .role("dialog")
        .label("Tài khoản")
        .pin(None, Some(60.0), Some(0.0), None)
        .w(240.0)
        .modal(true, |s: &mut State| s.account_menu = false)
        .transition(rune::Transition::opacity())
        .child(
            col()
                .w_full()
                .padding(16.0)
                .gap(12.0)
                .child(
                    // The web's link to `/account`: who is signed in, and the way to the page,
                    // named under the name where this menu said "Đã đăng nhập".
                    row()
                        .key("account-menu-page")
                        .role("link")
                        .label(format!("Tài khoản: {name}"))
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .w_full()
                        .min_h(44.0)
                        .px(12.0)
                        .py(8.0)
                        .gap(12.0)
                        .center_y()
                        .radius(16.0)
                        .fill(t.hover)
                        .hover_fill(t.press)
                        .on_press(|s: &mut State, tx: &mut Tx| {
                            // Already on the page, `go` changes nothing: the menu closes here.
                            s.account_menu = false;
                            s.go(Route::Account, tx);
                        })
                        .child(glyph(Glyph::UserRound, 16.0, t.text2))
                        .child(
                            col()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .child(text(name).font(font::medium()).color(t.text).truncate())
                                .child(text("Tài khoản").font(font::small()).color(t.text3)),
                        )
                        .child(glyph(Glyph::ChevronRight, 16.0, t.text3)),
                )
                .child(text_button("sign-out", "Đăng xuất", false, t).on_press(
                    |s: &mut State, tx: &mut Tx| {
                        s.account_menu = false;
                        crate::account::sign_out(s, tx);
                    },
                )),
        )
}
