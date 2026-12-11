//! The window, laid out as the web app's shell (`apps/web/src/shell/AppShell.tsx`): content
//! fills the window and scrolls under floating glass chrome, so the glass always has something
//! to bend. The nav capsule floats at the top, inside the titlebar the app draws itself; the
//! dock floats at the bottom; dialogs go over everything.

mod account;
mod admin;
mod artist;
mod back;
mod charts;
mod collection;
mod conclude;
mod dock;
mod equalizer;
mod home;
mod library;
mod lucide;
mod mix;
mod nav;
mod notices;
mod now_playing;
mod search;
mod sign_in;
mod toast;

use rune::{Cx, El, KeyEvent, PointerButton, SurfaceFit, Tx, col, el};

use crate::app::{Route, State};
use crate::glass::{self, Optics, Variant};

/// The titlebar band the nav capsule sits in. Rune draws the caption buttons at its height.
pub const TITLEBAR: f32 = 72.0;
/// Room the dock takes at the bottom of every page (`pb` under the 64 pt capsule).
pub const DOCK_ROOM: f32 = 112.0;
/// Page side padding (`px-6 lg:px-10`).
pub const PAGE_PAD: f32 = 40.0;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    s.motion_reduced.set(cx.is_reduced_motion());
    let mut root = el()
        .key("root")
        .w_full()
        .h_full()
        .fill(s.theme.bg)
        .child(aurora(s))
        .child(if matches!(s.route, Route::Conclude(_)) {
            // The deck takes the whole window, not the padded column the other pages scroll in.
            conclude::stage(s, (w, h))
        } else {
            page(s, w)
        })
        .child(titlebar(s))
        .child(dock::dock(s, w))
        .child(now_playing::now_playing(s, (w, h)))
        // Back as in a browser: the mouse's back button, and (before focus moves on arrows)
        // Alt+Left and the Back key; `on_key` takes them when nothing has focus.
        .on_button(|s: &mut State, b: PointerButton, _: &mut Tx| {
            b == PointerButton::Back && s.back()
        })
        .on_key_preview(|s: &mut State, ev: &KeyEvent, _: &mut Tx| {
            is_back_key(ev) && {
                s.back();
                true
            }
        })
        .on_window_focus(|s: &mut State, focused, _: &mut Tx| {
            if focused {
                crate::sync::returned(s);
            }
        });
    if let Some(menu) = library::track_menu(s) {
        root = root.child(menu);
    }
    if let Some(form) = &s.sign_in {
        root = root.child(sign_in::sign_in(s, form));
    }
    if let Some(dialog) = account::delete_dialog(s) {
        root = root.child(dialog);
    }
    for layer in admin::overlays(s, (w, h)) {
        root = root.child(layer);
    }
    for layer in notices::overlays(s, (w, h)) {
        root = root.child(layer);
    }
    if let Some(toast) = toast::toast(s) {
        root = root.child(toast);
    }
    root
}

/// The field behind everything: the aurora picture stretched over the window, and grain.
fn aurora(s: &State) -> El {
    el().key("aurora")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden()
        .child(
            el().w_full()
                .h_full()
                .pixels_fit(&s.aurora.pixels, SurfaceFit::Fill),
        )
        .child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .pixels_tile(
                    &s.aurora.grain,
                    [crate::aurora::GRAIN as f32, crate::aurora::GRAIN as f32],
                )
                .opacity(0.035),
        )
}

/// The band at the top: moves the window wherever nothing else takes the press, and holds
/// the nav capsule, centred as on the web. The caption buttons sit over its right end.
fn titlebar(s: &State) -> El {
    el().key("titlebar")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(TITLEBAR)
        .window_drag()
        .center()
        .child(back::back(s))
        .child(nav::nav(s))
}

fn page(s: &State, width: f32) -> El {
    let body = match &s.route {
        Route::Home => home::home(s, width),
        Route::Search => search::search(s, width),
        Route::Charts => charts::charts(s, width),
        Route::Artist(id) => artist::artist(s, id, width),
        Route::ArtistNamed(name) => artist::artist_named(s, name),
        Route::Collection(kind, id) => collection::collection(s, *kind, id, width),
        Route::Genre(id) => collection::genre(s, id, width),
        Route::Library => library::library(s, width),
        Route::Mix(id) => mix::mix(s, id, width),
        Route::Account => account::account(s, width),
        Route::Admin(tab) => admin::admin(s, *tab, width),
        Route::Notices => notices::page(s, width),
        // Drawn over the whole window by `view`.
        Route::Conclude(_) => el(),
    };
    // A page of its own per address, so each opens at the top as the web's `ScrollToTop` does.
    let key = match &s.route {
        Route::Home => "page-home".to_owned(),
        Route::Search => "page-search".to_owned(),
        Route::Charts => "page-charts".to_owned(),
        Route::Artist(id) => format!("page-artist-{id}"),
        Route::ArtistNamed(name) => format!("page-artist-named-{name}"),
        Route::Collection(kind, id) => format!("page-{}-{id}", kind.path()),
        Route::Genre(id) => format!("page-genre-{id}"),
        Route::Library => "page-library".to_owned(),
        Route::Mix(id) => format!("page-mix-{id}"),
        Route::Account => "page-account".to_owned(),
        Route::Admin(tab) => format!("page-admin-{}", tab.key()),
        Route::Notices => "page-notices".to_owned(),
        Route::Conclude(_) => "page-conclude".to_owned(),
    };
    col()
        .key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .w_full()
                .pt(TITLEBAR + 20.0)
                .pb(DOCK_ROOM)
                .px(PAGE_PAD)
                .gap(28.0)
                // A maintenance notice for everyone, above whatever page it is.
                .children(notices::banner(s))
                .child(body),
        )
}

/// The Back key some keyboards and mice send, and Alt+Left, as in a browser.
fn is_back_key(ev: &KeyEvent) -> bool {
    use rune::Key;
    matches!(ev.key, Key::BrowserBack) || (matches!(ev.key, Key::Left) && ev.mods.alt)
}

/// Keys that work anywhere a text field is not taking them (`player/useShortcuts.ts`).
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use rune::{Key, MediaKey};
    if now_playing::on_key(s, ev, tx) {
        return true;
    }
    // Musify Conclude turns its pages with the arrows, which would otherwise seek.
    if crate::conclude::on_key(s, ev, tx) {
        return true;
    }
    let typing = tx.text_focused();
    match &ev.key {
        _ if is_back_key(ev) => {
            s.back();
        }
        Key::Media(MediaKey::PlayPause) => s.toggle(),
        Key::Media(MediaKey::Next) => s.next(),
        Key::Media(MediaKey::Previous) => s.previous(),
        Key::Text(k) if k == " " && !typing => s.toggle(),
        Key::Text(k)
            if (k == "f" && ev.mods.ctrl)
                || ((k == "/" || k == "k" && ev.mods.ctrl) && !typing) =>
        {
            s.go(Route::Search, tx)
        }
        Key::Right if !typing && ev.mods.shift => s.next(),
        Key::Left if !typing && ev.mods.shift => s.previous(),
        Key::Right if !typing => s.playback.seek(s.playback.time() + 5.0),
        Key::Left if !typing => s.playback.seek(s.playback.time() - 5.0),
        Key::Escape if s.sign_in.is_some() => s.close_sign_in(),
        _ => return false,
    }
    true
}

/// A glass surface: the lens first, then the content over it, with the web glass's shadow
/// (`.lg`: `0 1px 1px` black at 25 %, `0 14px 44px -14px` black at 60 %; a sunken well has only
/// its inner shade). The shadow stays outside the box as CSS keeps it, or the lens would copy
/// it from under the glass and darken the surface. The panel is the lens itself
/// (`glass::lens`), so a `transition` on it fades the glass with the content.
pub fn glass_panel(mark: u32, radius: f32, variant: Variant) -> El {
    glass_panel_with(mark, radius, variant, Optics::DEFAULT)
}

/// [`glass_panel`] with a surface's own optics, where the web passes `optics={{ … }}`.
pub fn glass_panel_with(mark: u32, radius: f32, variant: Variant, optics: Optics) -> El {
    let black = |a: f32| rune::oklcha(0.0, 0.0, 0.0, a);
    let panel = glass::lens(el(), mark, variant, optics)
        .radius(radius)
        .shadow_outside();
    let panel = if variant == Variant::Sunken {
        panel
    } else {
        panel
            .box_shadow(rune::Shadow {
                y: 1.0,
                blur: 1.0,
                color: black(0.25),
                ..Default::default()
            })
            .box_shadow(rune::Shadow {
                y: 14.0,
                blur: 44.0,
                spread: -14.0,
                color: black(0.6),
                ..Default::default()
            })
    };
    let mut panel = panel;
    if variant == Variant::Sunken {
        // `inset 0 1px 3px` black at 40 %, drawn over the lens.
        panel = panel.child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(radius)
                .box_shadow(rune::Shadow {
                    y: 1.0,
                    blur: 3.0,
                    color: black(0.4),
                    inset: true,
                    ..Default::default()
                })
                .a11y_hidden(),
        );
    }
    panel
}
