//! The window, laid out as the web app's shell (`apps/web/src/shell/AppShell.tsx`): content
//! fills the window and scrolls under floating glass chrome, so the glass always has something
//! to bend. The nav capsule floats at the top, inside the titlebar the app draws itself; the
//! dock floats at the bottom; dialogs go over everything.

mod account;
mod admin;
mod artist;
mod back;
mod backdrop_menu;
mod charts;
mod collection;
mod conclude;
mod controls;
mod dock;
mod downloads;
mod equalizer;
mod home;
mod import;
mod library;
mod lucide;
mod mini_app;
mod mix;
mod nav;
mod notices;
mod now_playing;
mod relax;
mod rooms;
mod search;
mod settings;
mod settings_menu;
mod sign_in;
mod toast;

use rune::{Beat, Cx, El, KeyEvent, PointerButton, Sequence, SurfaceFit, Tx, col, el};

use crate::app::{Route, State};
use crate::glass::{self, Optics, Variant};
use crate::settings::motion::BackdropMotion;

/// The titlebar band the nav capsule sits in. Rune draws the caption buttons at its height.
pub const TITLEBAR: f32 = 72.0;
/// Room the dock takes at the bottom of every page (`pb` under the 64 pt capsule).
pub const DOCK_ROOM: f32 = 112.0;
/// Page side padding (`px-6 lg:px-10`).
pub const PAGE_PAD: f32 = 40.0;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    s.appearance.see(cx);
    // The page, relax mode's screen, or both while the circle that opens and closes it runs:
    // one over the other, the upper with a hole growing in it (`design/reveal.ts`).
    let stack = el().key("stack").w_full().h_full().on_pointer_move_local(
        |s: &mut State, p: rune::PointerEvent, tx: &mut Tx| {
            s.relax.pointer = Some((p.window_x, p.window_y));
            // Moving wakes the toolbar; nothing on the screen needs building for it.
            tx.live_only();
            if s.relax.is_on() {
                s.relax.touch();
                tx.request_poll();
            }
        },
    );
    match s.relax.scene() {
        crate::relax::Scene::App => stack.child(whole_window(app(s, (w, h)))),
        crate::relax::Scene::Relax => stack.child(whole_window(relax_scene(s, (w, h)))),
        crate::relax::Scene::Reveal(r) => {
            let radius = r.progress * crate::relax::covering_radius(r.origin, (w, h));
            let hole = [r.origin.0, r.origin.1];
            let (page, screen) = (app(s, (w, h)), relax_scene(s, (w, h)));
            if r.entering {
                // The page goes at once when the circle has covered it, not in a fade of its own.
                stack
                    .child(whole_window(screen))
                    .child(whole_window(glass::host(page)).cutout_circle(hole, radius, radius))
            } else {
                // The page was not drawn while relax mode was on, so it mounts again here: whole,
                // or it would fade in from black under the circle (`glass::host_whole`).
                stack
                    .child(whole_window(glass::host_whole(page)))
                    .child(whole_window(screen).cutout_circle(hole, radius, radius))
            }
        }
    }
}

/// A scene over the whole window. `stack` is a row: unpinned, two scenes would sit side by side,
/// and the one that stays would slide over as the other came or went.
fn whole_window(scene: El) -> El {
    scene.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// Relax mode's screen, with what can open over it: the player's sheet and its equalizer, the
/// sign-in, the toast.
fn relax_scene(s: &State, (w, h): (f32, f32)) -> El {
    let mut root = relax::screen(s, (w, h)).child(now_playing::now_playing(s, (w, h)));
    if let Some(dialog) = equalizer::dialog(s, (w, h)) {
        root = root.child(dialog);
    }
    if let Some(form) = &s.sign_in {
        root = root.child(sign_in::sign_in(s, form));
    }
    // Over the sheet the toast is the sheet's own, as on the page.
    if !(s.now_playing.open && s.playback.current().is_some())
        && let Some(toast) = toast::toast(s)
    {
        root = root.child(toast);
    }
    root
}

/// The page, with the chrome over it and every dialog.
fn app(s: &State, cx: (f32, f32)) -> El {
    let (w, h) = cx;
    let mut root = el()
        .key("root")
        .w_full()
        .h_full()
        .fill(s.theme.bg)
        .child(aurora(s, false))
        .child(if matches!(s.route, Route::Conclude(_)) {
            // The deck takes the whole window, not the padded column the other pages scroll in.
            conclude::stage(s, (w, h))
        } else {
            page(s, w, h)
        })
        .child(titlebar(s, w))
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
    if let Some(menu) = settings_menu::menu(s, (w, h)) {
        root = root.child(menu);
    }
    // Over the sheet and the pages alike: the equalizer opens from the sheet and from settings.
    if let Some(dialog) = equalizer::dialog(s, (w, h)) {
        root = root.child(dialog);
    }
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
    // Over the Now Playing sheet the toast is the sheet's own: a sheet paints above the rest of the
    // window, so a toast drawn with the window would not be seen.
    if !(s.now_playing.open && s.playback.current().is_some())
        && let Some(toast) = toast::toast(s)
    {
        root = root.child(toast);
    }
    root
}

/// `wallpaper-drift 46s ease-in-out infinite alternate`: scale 1 to 1.07 (and `translate: -1.5%
/// -1%`, which is that scale about the point `centre + shift / (1 - scale)` of the picture).
const DRIFT: &[Beat] = &[
    Beat::new(0.0).scale(1.0),
    Beat::new(46.0).scale(1.07),
    Beat::new(92.0).scale(1.0),
];
const DRIFT_ORIGIN: (f32, f32) = (0.5 + 0.015 / 0.07, 0.5 + 0.01 / 0.07);

/// The field behind everything: the aurora picture stretched over the window, and grain; or
/// the listener's wallpaper under a scrim of the canvas colour (`AuroraField`).
/// `lighter`: relax mode's wallpaper, whose scrim is nearly gone, with no page text to keep
/// readable.
fn aurora(s: &State, lighter: bool) -> El {
    let field = el()
        .key("aurora")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden();
    if let Some(id) = s.appearance.backdrop.shown() {
        // A new picture is a new element, so it fades in rather than snapping.
        let dim = s.settings.dim(s.theme.tone);
        let dim = if lighter { dim.min(0.15) } else { dim };
        let picture = el()
            .key(format!("wallpaper-{id}"))
            .w_full()
            .h_full()
            .pixels_fit(&s.appearance.backdrop.pixels, SurfaceFit::Fill)
            .transition(rune::Transition::opacity());
        // It drifts too, slowly enough to be felt rather than seen (`wallpaper-drift`: 46 s
        // each way, scale 1.07 and a shift of 1.5 % and 1 %). One scale about a point to the
        // lower right of the middle is that scale and shift together. It stops with the
        // backdrop's motion, while the sheet covers it and while the window is behind.
        let drifts = s.settings.motion.app_backdrop(s.appearance.reduced) != BackdropMotion::Still
            && !s.now_playing.open
            && s.window_active;
        let picture = if drifts {
            picture
                .origin(DRIFT_ORIGIN.0, DRIFT_ORIGIN.1)
                .sequence(Sequence::new(DRIFT).repeating().fps(5.0))
        } else {
            picture
        };
        return field.child(picture).child(
            el().key("wallpaper-scrim")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(s.theme.bg.alpha(dim)),
        );
    }
    let field = field.child(
        el().w_full()
            .h_full()
            .pixels_fit(&s.aurora.pixels, SurfaceFit::Fill),
    );
    let grain = s.aurora.field().grain();
    if grain <= 0.0 {
        return field;
    }
    field.child(
        el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .pixels_tile(
                &s.aurora.grain,
                [crate::aurora::GRAIN as f32, crate::aurora::GRAIN as f32],
            )
            .opacity(grain),
    )
}

/// The band at the top: moves the window wherever nothing else takes the press, and holds
/// the nav capsule, centred as on the web. The caption buttons sit over its right end.
fn titlebar(s: &State, width: f32) -> El {
    el().key("titlebar")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(TITLEBAR)
        .window_drag()
        .center()
        .child(back::back(s))
        .child(nav::nav(s, width))
}

fn page(s: &State, width: f32, height: f32) -> El {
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
        Route::Settings => settings::settings(s, width),
        Route::Notices => notices::page(s, width),
        Route::Rooms | Route::Room(_) => rooms::page(s, width, height),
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
        Route::Settings => "page-settings".to_owned(),
        Route::Notices => "page-notices".to_owned(),
        Route::Rooms => "page-rooms".to_owned(),
        Route::Room(code) => format!("page-room-{code}"),
        Route::Conclude(_) => "page-conclude".to_owned(),
    };
    // Where it is scrolled, for relax mode to give back (the web hides the page and keeps it).
    let scrolled = s.relax.page_scroll.clone();
    let scroll_key = key.clone();
    // Lands whole: a page that faded in hid its glass behind black (`glass::host_whole`).
    glass::host_whole(col())
        .key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .on_scroll_offset(move |at: rune::ScrollPos| {
            if let Ok(mut saved) = scrolled.lock() {
                *saved = (scroll_key.clone(), at.offset[1]);
            }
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
    // T opens relax mode and Escape leaves it.
    if crate::relax::on_key(s, ev, tx) {
        return true;
    }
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
    // The shadows follow the scheme: lighter on a light page, warm on paper.
    let scheme = glass::current().scheme;
    let panel = glass::lens(el(), mark, variant, optics)
        .radius(radius)
        .shadow_outside();
    let mut panel = if variant == Variant::Sunken {
        panel
    } else {
        let [near, far] = glass::shadows(scheme);
        panel.box_shadow(near).box_shadow(far)
    };
    if variant == Variant::Sunken {
        // `inset 0 1px 3px` black at 40 % (2 px at 12 % on a light page), drawn over the lens.
        panel = panel.child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(radius)
                .box_shadow(glass::sunken_shade(scheme))
                .a11y_hidden(),
        );
    }
    panel
}
