//! How the window looks, made from what the listener chose (`settings`) and what the system
//! and the music say: the scheme (from the choice, and the OS for "follow the system"), the
//! colours of the page, the aurora's lights (the artwork's, or a pinned accent's), the accent
//! that takes their hue, the glass, whether motion is reduced, the wallpaper.
//!
//! The web does this with attributes on `<html>` that stylesheets key off
//! (`design/theme.ts`, `design/motion.ts`, `shell/AmbientPalette.tsx`); here `poll` makes the
//! tokens again whenever a choice, the system or the artwork changes, and hands the glass its
//! look.

use std::cell::Cell;

use rune::{Color, ColorScheme, Cx, Tx, Waker};

use crate::app::{Route, State};
use crate::art::Size;
use crate::aurora::{Breath, Field};
use crate::backdrop::Backdrop;
use crate::glass;
use crate::settings::Settings;
use crate::settings::motion::BackdropMotion;
use crate::settings::scheme::{self, AuroraLevel, Scheme, Tone};
use crate::theme::{Palette, RESTING_HUE, palette_from_rgba, resting_aurora};

/// The shape the aurora is drawn for; the view stretches it over the window as a cover does.
const AURORA_SHAPE: (f32, f32) = (1440.0, 900.0);

/// What the system says, as the last view saw it (`Cx` knows it, `poll` does not).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct System {
    pub dark: bool,
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
}

impl Default for System {
    fn default() -> Self {
        Self {
            dark: true,
            reduced_motion: false,
            reduced_transparency: false,
        }
    }
}

pub struct Appearance {
    system: Cell<System>,
    /// The window in points, as the last view saw it.
    window: Cell<(f32, f32)>,
    applied_system: System,
    /// The settings' revision the look was made from.
    applied: Option<u64>,
    /// The scheme on screen: the choice, with "follow the system" resolved.
    pub scheme: Scheme,
    /// Whether motion is reduced: the listener's setting, or the system's.
    pub reduced: bool,
    /// The cover's own palette, whatever the accent (`--art-*`).
    art: Option<Palette>,
    art_for: Option<String>,
    tone: Option<Tone>,
    pub backdrop: Backdrop,
    /// The nav's settings popover is open.
    pub menu: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            system: Cell::new(System::default()),
            window: Cell::new((0.0, 0.0)),
            applied_system: System::default(),
            applied: None,
            scheme: Scheme::Dark,
            reduced: false,
            art: None,
            art_for: None,
            tone: None,
            backdrop: Backdrop::default(),
            menu: false,
        }
    }
}

impl Appearance {
    /// What the view learned of the window and the system. Reduced motion is the app's: the
    /// listener's setting stands over the system's, for Rune's own animations too.
    pub fn see(&self, cx: &mut Cx<State>) {
        self.window.set(cx.window_size());
        self.system.set(System {
            dark: cx.system_dark(),
            reduced_motion: cx.system_reduced_motion(),
            reduced_transparency: cx.system_reduced_transparency(),
        });
        cx.reduced_motion(self.reduced);
    }

    /// The tier of the glass: the listener's settings, and the system's "reduce transparency"
    /// where they say to follow it.
    pub fn glass_mode(&self, settings: &Settings) -> glass::Mode {
        settings.glass.mode(self.system.get().reduced_transparency)
    }

    /// The artwork's four lights (`--art-1` to `--art-4`), or the resting ones.
    pub fn art_lights(&self) -> [Color; 4] {
        self.art.map_or_else(resting_aurora, |p| p.lights)
    }

    /// The artwork's own hue (`--art-hue`).
    pub fn art_hue(&self) -> f32 {
        self.art.map_or(RESTING_HUE, |p| p.hue)
    }

    /// The window's size in points as the last view saw it.
    pub fn window(&self) -> (f32, f32) {
        self.window.get()
    }
}

/// At launch: what was kept, and the first frame's colours, so a listener who chose light does
/// not see the dark page first.
pub fn setup(s: &mut State, waker: Waker) {
    s.settings = Settings::load();
    let prefs = s.settings.player.load();
    s.playback.adopt_prefs(prefs);
    let dir = crate::library::disk::Disk::open()
        .dir()
        .map(std::path::Path::to_path_buf);
    s.appearance.backdrop.setup(waker, dir.as_deref());
    let scheme = s.settings.theme.mode.resolve(true);
    s.appearance.scheme = scheme;
    s.appearance.reduced = s.settings.motion.reduced(false);
    s.theme = scheme::theme_for(scheme, s.theme.accent);
    s.aurora.set_field(field(&s.settings, scheme, &s.theme));
    glass::set_look(glass_look(s));
}

fn field(settings: &Settings, scheme: Scheme, theme: &crate::theme::Theme) -> Field {
    Field::of(scheme, settings.theme.aurora, theme.bg)
}

fn glass_look(s: &State) -> glass::Look {
    glass::Look {
        scheme: s.appearance.scheme,
        clarity: s.settings.glass.clarity,
        mode: s.appearance.glass_mode(&s.settings),
        accent: s.theme.accent,
    }
}

/// Runs every frame, after what plays has moved: follows the choices, the system and the
/// artwork. Returns whether anything shown changed.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let system = s.appearance.system.get();
    let revision = s.settings.revision();
    let restyled = s.appearance.applied != Some(revision) || system != s.appearance.applied_system;
    if restyled {
        s.appearance.applied = Some(revision);
        s.appearance.applied_system = system;
        s.appearance.scheme = s.settings.theme.mode.resolve(system.dark);
        s.appearance.reduced = s.settings.motion.reduced(system.reduced_motion);
        changed = true;
    }
    let scheme = s.appearance.scheme;
    let tone = scheme.tone();
    if s.appearance.tone != Some(tone) {
        s.appearance.tone = Some(tone);
        // The title bar's caption buttons follow the page.
        tx.set_color_scheme(match tone {
            Tone::Dark => ColorScheme::Dark,
            Tone::Light => ColorScheme::Light,
        });
    }

    // The cover that lights the page: what plays, else what the page shows.
    let cover = s
        .playback
        .current()
        .and_then(|t| t.thumbnail.clone())
        .or_else(|| s.catalog.page_art(&s.route))
        .or_else(|| crate::browse::page_art(s));
    let mut art_changed = false;
    if cover.is_some()
        && cover != s.appearance.art_for
        && let Some(pixels) = s.art.get(cover.as_deref(), Size::Cover)
        && let Some((w, h, rgba)) = pixels.to_rgba()
    {
        // A grey cover lights nothing of its own: the field rests, as the web's does.
        s.appearance.art = palette_from_rgba(w, h, &rgba);
        s.appearance.art_for = cover;
        art_changed = true;
    } else if cover.is_none() && s.appearance.art_for.is_some() {
        s.appearance.art = None;
        s.appearance.art_for = None;
        art_changed = true;
    }
    // A pinned accent lights the field in its family; otherwise it follows the artwork.
    if restyled || art_changed {
        let (lights, hue) = match s.settings.theme.accent.palette() {
            Some(p) => (p.lights, p.hue),
            None => (s.appearance.art_lights(), s.appearance.art_hue()),
        };
        s.aurora.set(lights, hue, now);
        changed = true;
    }

    // The field's scheme and strength.
    if restyled {
        let canvas = scheme::theme_for(scheme, s.theme.accent).bg;
        s.aurora
            .set_field(Field::of(scheme, s.settings.theme.aurora, canvas));
    }
    let shown = s.appearance.backdrop.shown().is_some();
    // The lights breathe while someone can see them: they hold while the window is in the
    // background or the sheet, opaque, or relax mode's own backdrop covers them, and rest while
    // motion is reduced.
    let motion = s.settings.motion.app_backdrop(s.appearance.reduced);
    let breath = if s.settings.theme.aurora == AuroraLevel::Off
        || motion == BackdropMotion::Still
        || shown
    {
        Breath::Rest
    } else if s.settings.theme.aurora == AuroraLevel::Subtle
        || s.now_playing.open
        || s.relax.covers_field()
        || !s.window_active
    {
        Breath::Hold
    } else if motion == BackdropMotion::Flow {
        Breath::Flow
    } else {
        Breath::Run
    };
    // A new picture wakes the window and is drawn without building the view again: `changed`
    // here would rebuild the whole page ten times a second while the lights breathe.
    let (_, next) = s.aurora.step(now, AURORA_SHAPE, breath);
    if let Some(after) = next {
        tx.wake_after(std::time::Duration::from_secs_f64(after));
    }

    // The accent takes the field's hue (`--accent-h: var(--aurora-hue)`), fading with it, at
    // the lightness the tone reads on.
    let accent = scheme::accent_color(tone, s.settings.theme.accent, s.aurora.hue());
    if restyled || s.theme.accent != accent {
        s.theme = scheme::theme_for(scheme, accent);
        glass::set_look(glass_look(s));
        changed = true;
    }

    changed |= wallpaper(s, tx);
    if s.route == Route::Settings {
        let custom = s.settings.custom.is_some();
        s.appearance.backdrop.want_previews(custom);
        let api = s.api.clone();
        for url in preview_art(s) {
            s.art.want(&api, Some(&url), Size::Thumb);
        }
    }

    if let Some(after) = s.settings.keep() {
        tx.wake_after(after);
    }
    let prefs = s.playback.prefs();
    s.settings.player.keep(prefs);
    changed
}

/// The covers the settings page's miniatures show: what plays, then what was played, five at
/// most (`usePreviewArt`).
pub fn preview_art(s: &State) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    let playing = s.playback.current().and_then(|t| t.thumbnail.clone());
    let history = s
        .library
        .synced()
        .history
        .iter()
        .filter_map(|h| h.track.thumbnail.clone());
    for url in playing.into_iter().chain(history) {
        if !urls.contains(&url) {
            urls.push(url);
        }
        if urls.len() == 5 {
            break;
        }
    }
    urls
}

/// The wallpaper: asks for the chosen picture at the window's size, and takes what is ready.
fn wallpaper(s: &mut State, tx: &mut Tx) -> bool {
    let window = s.appearance.window();
    if window.0 > 1.0 && window.1 > 1.0 {
        let w = &s.settings.wallpaper;
        let (id, blur) = (w.id.clone(), w.blur);
        s.appearance.backdrop.want(&id, blur, window, tx.scale());
    }
    let event = s.appearance.backdrop.poll();
    if let Some(light) = event.added {
        s.settings.set_custom(light);
        s.toast.show("Đã đặt ảnh của bạn làm ảnh nền");
    }
    if let Some(message) = event.toast {
        s.toast.show(message);
    }
    if event.unreadable && s.settings.wallpaper.id == crate::settings::wallpaper::CUSTOM {
        // The picture is gone (the file was removed): back to the aurora.
        s.settings.forget_custom();
    }
    event.changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_defaults_to_a_dark_page_with_motion() {
        let s = System::default();
        assert!(s.dark && !s.reduced_motion && !s.reduced_transparency);
    }

    #[test]
    fn a_fresh_look_has_no_artwork_and_rests_on_the_resting_colours() {
        let a = Appearance::default();
        assert_eq!(a.art_lights(), resting_aurora());
        assert_eq!(a.art_hue(), RESTING_HUE);
    }
}
