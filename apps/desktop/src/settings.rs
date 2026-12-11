//! What the listener chose for how Musify looks and moves: the colour scheme and accent, the
//! glass, how the backdrops move, the wallpaper and the lyric typeface
//! (`apps/web/src/features/settings`, `design/theme.ts`, `design/motion.ts`,
//! `design/wallpaperStore.ts`, `glass/mode.ts`, `player/lyricFont.ts`). Kept in
//! `%APPDATA%\Musify\settings.json` and, but for what belongs to this device, in step with the
//! account (`sync::Settings`, the web's `settings` document).
//!
//! The pure rules are in the modules below, tested on their own. This file is the choices
//! together: changing one, remembering it, reading and applying the account's copy.

pub mod glass;
pub mod looks;
pub mod lyric_font;
pub mod motion;
pub mod player_prefs;
pub mod scheme;
pub mod sync;
pub mod wallpaper;

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::library::disk::Disk;
use glass::{GlassSettings, Transparency};
use looks::Look;
use lyric_font::LyricFont;
use motion::{BackdropMotion, MotionSettings, PlayerBackdrop, ReduceMotion};
use scheme::{Accent, AuroraLevel, Mode, ThemeSettings, Tone};
use wallpaper::{ImageLight, WallpaperSettings};

/// `musify.theme.v1`, `musify.glass`, `musify.motion.v1`, `musify.wallpaper.v1` and
/// `musify.lyricFont.v1`, together.
const FILE: &str = "settings.json";
/// A slider changes a choice every frame; the file is written at most this often.
const KEEP_EVERY: Duration = Duration::from_millis(200);

/// A slider's value to two decimals, so what is sent to the account reads as the web's numbers
/// (0.95, not 0.949999988…).
fn two(value: f32) -> f64 {
    (f64::from(value) * 100.0).round() / 100.0
}

#[derive(Default)]
pub struct Settings {
    pub theme: ThemeSettings,
    pub glass: GlassSettings,
    pub motion: MotionSettings,
    pub wallpaper: WallpaperSettings,
    /// The listener's own picture, when this computer has one: how light it is.
    pub custom: Option<ImageLight>,
    pub lyric_font: LyricFont,
    /// The player's own choices, kept beside these: volume, mute, shuffle and repeat.
    pub player: player_prefs::Keeper,
    /// Counts every change, from the listener or from the account: what is kept and what the
    /// look is made from follow it.
    revision: u64,
    /// The revision last written, and when.
    saved: u64,
    last_write: Option<Instant>,
    /// Counts the listener's own changes: what the account's copy is sent for.
    edits: u64,
    disk: Disk,
}

impl Settings {
    /// What was kept, or the defaults.
    pub fn load() -> Self {
        let disk = Disk::open();
        let raw = disk.read(FILE).unwrap_or(Value::Null);
        let wallpaper = raw.get("wallpaper").unwrap_or(&Value::Null);
        Self {
            theme: ThemeSettings::parse(raw.get("theme").unwrap_or(&Value::Null)),
            glass: GlassSettings::parse(raw.get("glass").unwrap_or(&Value::Null)),
            motion: MotionSettings::parse(raw.get("motion").unwrap_or(&Value::Null)),
            wallpaper: WallpaperSettings::parse(wallpaper),
            custom: wallpaper.get("customLight").and_then(ImageLight::parse),
            lyric_font: raw
                .get("lyricFont")
                .and_then(Value::as_str)
                .map_or(LyricFont::default(), LyricFont::parse),
            player: player_prefs::Keeper::default(),
            revision: 0,
            saved: 0,
            last_write: None,
            edits: 0,
            disk,
        }
    }

    fn to_json(&self) -> Value {
        let mut wallpaper = self.wallpaper.to_json();
        if let (Some(light), Some(object)) = (self.custom, wallpaper.as_object_mut()) {
            object.insert("customLight".to_owned(), light.to_json());
        }
        json!({
            "theme": self.theme.to_json(),
            "glass": self.glass.to_json(),
            "motion": self.motion.to_json(),
            "wallpaper": wallpaper,
            "lyricFont": self.lyric_font.key(),
        })
    }

    /// Writes the choices if they changed since they were last written, at most five times a
    /// second (a slider moves them every frame). Returns when to ask again, if a change is
    /// waiting its turn.
    pub fn keep(&mut self) -> Option<Duration> {
        if self.saved == self.revision {
            return None;
        }
        let now = Instant::now();
        if let Some(at) = self.last_write {
            let waited = now.duration_since(at);
            if waited < KEEP_EVERY {
                return Some(KEEP_EVERY - waited);
            }
        }
        self.saved = self.revision;
        self.last_write = Some(now);
        self.disk.write(FILE, self.to_json().to_string());
        None
    }

    /// Changes whenever any choice does.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Changes whenever the listener makes a choice (not when the account's copy arrives).
    pub fn edits(&self) -> u64 {
        self.edits
    }

    fn edited(&mut self) {
        self.revision += 1;
        self.edits += 1;
    }

    /// How light the chosen picture is: a shipped one's, or the listener's own.
    pub fn wallpaper_light(&self) -> Option<ImageLight> {
        if self.wallpaper.id == wallpaper::CUSTOM {
            self.custom
        } else {
            wallpaper::preset(&self.wallpaper.id).map(|p| p.light)
        }
    }

    /// The cover drawn over the picture: the listener's, or the suggestion for this picture
    /// and tone (`useWallpaperDim`).
    pub fn dim(&self, tone: Tone) -> f32 {
        wallpaper::effective_dim(self.wallpaper.dim, self.wallpaper_light(), tone)
    }

    // ------------------------------------------------------------ the listener's choices

    pub fn set_mode(&mut self, mode: Mode) {
        if self.theme.mode != mode {
            self.theme.mode = mode;
            self.edited();
        }
    }

    pub fn set_accent(&mut self, accent: Accent) {
        if self.theme.accent != accent {
            self.theme.accent = accent;
            self.edited();
        }
    }

    pub fn set_aurora(&mut self, level: AuroraLevel) {
        if self.theme.aurora != level {
            self.theme.aurora = level;
            self.edited();
        }
    }

    pub fn set_transparency(&mut self, transparency: Transparency) {
        if self.glass.transparency != transparency {
            self.glass.transparency = transparency;
            self.edited();
        }
    }

    pub fn set_refraction(&mut self, on: bool) {
        if self.glass.refraction != on {
            self.glass.refraction = on;
            self.edited();
        }
    }

    pub fn set_clarity(&mut self, clarity: f32) {
        let clarity = clarity.clamp(0.0, 1.0);
        if (self.glass.clarity - clarity).abs() > 1e-4 {
            self.glass.clarity = clarity;
            self.edited();
        }
    }

    pub fn set_reduce_motion(&mut self, reduce: ReduceMotion) {
        if self.motion.reduce != reduce {
            self.motion.reduce = reduce;
            self.edited();
        }
    }

    pub fn set_backdrop(&mut self, backdrop: BackdropMotion) {
        if self.motion.backdrop != backdrop {
            self.motion.backdrop = backdrop;
            self.edited();
        }
    }

    pub fn set_player_backdrop(&mut self, player: PlayerBackdrop) {
        if self.motion.player != player {
            self.motion.player = player;
            self.edited();
        }
    }

    pub fn set_speed(&mut self, speed: f32) {
        let speed = speed.clamp(motion::SPEED_RANGE.0, motion::SPEED_RANGE.1);
        if (self.motion.speed - speed).abs() > 1e-4 {
            self.motion.speed = speed;
            self.edited();
        }
    }

    pub fn set_strength(&mut self, strength: f32) {
        let strength = strength.clamp(motion::STRENGTH_RANGE.0, motion::STRENGTH_RANGE.1);
        if (self.motion.strength - strength).abs() > 1e-4 {
            self.motion.strength = strength;
            self.edited();
        }
    }

    /// Shows a picture (or the aurora, for `none`); a new picture starts with the automatic
    /// cover (`choose`).
    pub fn choose_wallpaper(&mut self, id: &str) {
        if self.wallpaper.id != id {
            id.clone_into(&mut self.wallpaper.id);
            self.wallpaper.dim = None;
            self.edited();
        }
    }

    pub fn set_blur(&mut self, blur: u32) {
        let blur = blur.min(wallpaper::MAX_BLUR);
        if self.wallpaper.blur != blur {
            self.wallpaper.blur = blur;
            self.edited();
        }
    }

    pub fn set_dim(&mut self, dim: f32) {
        let dim = dim.clamp(0.0, wallpaper::MAX_DIM);
        if self.wallpaper.dim != Some(dim) {
            self.wallpaper.dim = Some(dim);
            self.edited();
        }
    }

    /// The listener's own picture is stored and chosen: a new picture is a new choice, even
    /// if "your picture" was already selected.
    pub fn set_custom(&mut self, light: ImageLight) {
        self.custom = Some(light);
        wallpaper::CUSTOM.clone_into(&mut self.wallpaper.id);
        self.wallpaper.dim = None;
        self.edited();
    }

    /// The listener's picture is gone (removed, or its file is not there): the aurora comes
    /// back if it was showing.
    pub fn forget_custom(&mut self) {
        if self.custom.take().is_some() || self.wallpaper.id == wallpaper::CUSTOM {
            if self.wallpaper.id == wallpaper::CUSTOM {
                wallpaper::NONE.clone_into(&mut self.wallpaper.id);
            }
            self.edited();
        }
    }

    pub fn set_lyric_font(&mut self, font: LyricFont) {
        if self.lyric_font != font {
            self.lyric_font = font;
            self.edited();
        }
    }

    /// A look: scheme, accent and backdrop in one tap. The scheme goes first: the wallpaper's
    /// starting cover depends on it.
    pub fn apply_look(&mut self, look: &Look) {
        self.set_mode(Mode::Scheme(look.scheme));
        self.set_accent(look.accent);
        self.choose_wallpaper(look.wallpaper);
    }

    // ------------------------------------------------------------ the account's copy

    /// The settings as the account keeps them (`readSettings`). The listener's own picture
    /// lives on one device only, so a wallpaper that is it is not sent; and "reduce motion"
    /// and the lens stay with this computer.
    pub fn to_doc(&self) -> sync::Doc {
        let mut doc = sync::Doc::new();
        let mut put = |key: &str, value: Value| {
            doc.insert(key.to_owned(), value);
        };
        put("theme.mode", json!(self.theme.mode.key()));
        put("theme.accent", json!(self.theme.accent.key()));
        put("theme.aurora", json!(self.theme.aurora.key()));
        put("glass.transparency", json!(self.glass.transparency.key()));
        put("glass.clarity", json!(two(self.glass.clarity)));
        put("motion.backdrop", json!(self.motion.backdrop.key()));
        put("motion.player", json!(self.motion.player.key()));
        put("motion.speed", json!(two(self.motion.speed)));
        put("motion.strength", json!(two(self.motion.strength)));
        if self.wallpaper.id != wallpaper::CUSTOM {
            put("wallpaper.id", json!(self.wallpaper.id));
            put("wallpaper.blur", json!(f64::from(self.wallpaper.blur)));
            put("wallpaper.dim", json!(self.wallpaper.dim.map(two)));
        }
        sync::parse(&Value::Object(doc.into_iter().collect()))
    }

    /// Applies what parses, through each setting's own rules (`applySettings`). Returns
    /// whether anything changed. The account's copy never counts as an edit here.
    pub fn apply_doc(&mut self, doc: &sync::Doc) -> bool {
        let before = self.to_json();
        let get = |k: &str| doc.get(k);
        let text = |k: &str| get(k).and_then(Value::as_str);

        let d = ThemeSettings::default();
        self.theme = ThemeSettings {
            mode: text("theme.mode")
                .and_then(Mode::from_key)
                .unwrap_or(d.mode),
            accent: text("theme.accent")
                .and_then(Accent::from_key)
                .unwrap_or(d.accent),
            aurora: text("theme.aurora")
                .and_then(AuroraLevel::from_key)
                .unwrap_or(d.aurora),
        };

        let g = GlassSettings::default();
        self.glass.transparency = text("glass.transparency")
            .and_then(Transparency::from_key)
            .unwrap_or(g.transparency);
        self.glass.clarity = match get("glass.clarity").and_then(Value::as_f64) {
            Some(c) if c.is_finite() => c.clamp(0.0, 1.0) as f32,
            _ => g.clarity,
        };

        // "Reduce motion" stays with the device: it is about this screen and this person's setup.
        let m = self.motion;
        let synced = MotionSettings::parse(&json!({
            "reduce": m.reduce.key(),
            "backdrop": get("motion.backdrop").cloned().unwrap_or(json!(m.backdrop.key())),
            "player": get("motion.player").cloned().unwrap_or(json!(m.player.key())),
            "speed": get("motion.speed").cloned().unwrap_or(json!(m.speed)),
            "strength": get("motion.strength").cloned().unwrap_or(json!(m.strength)),
        }));
        self.motion = synced;

        // A custom picture on this device, or an account with no wallpaper to say, is left be.
        if self.wallpaper.id != wallpaper::CUSTOM && get("wallpaper.id").is_some() {
            let w = WallpaperSettings::parse(&json!({
                "id": get("wallpaper.id"),
                "blur": get("wallpaper.blur"),
                "dim": get("wallpaper.dim"),
            }));
            if w.id != wallpaper::CUSTOM {
                if w.id != self.wallpaper.id {
                    w.id.clone_into(&mut self.wallpaper.id);
                }
                self.wallpaper.blur = w.blur;
                self.wallpaper.dim = w.dim;
            }
        }

        let changed = self.to_json() != before;
        if changed {
            self.revision += 1;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use looks::LOOKS;
    use scheme::Scheme;

    fn settings() -> Settings {
        // No disk: nothing is read or written in these.
        Settings::default()
    }

    #[test]
    fn a_choice_counts_as_an_edit_and_the_same_choice_does_not() {
        let mut s = settings();
        s.set_mode(Mode::Scheme(Scheme::Dark));
        s.set_clarity(0.95);
        assert_eq!((s.revision(), s.edits()), (0, 0));
        s.set_mode(Mode::Scheme(Scheme::Paper));
        s.set_accent(Accent::Teal);
        assert_eq!((s.revision(), s.edits()), (2, 2));
        s.set_clarity(0.5);
        assert_eq!(s.edits(), 3);
    }

    #[test]
    fn a_new_picture_starts_with_the_automatic_cover() {
        let mut s = settings();
        s.choose_wallpaper("cat-stargazing");
        s.set_dim(0.7);
        assert_eq!(s.wallpaper.dim, Some(0.7));
        // The same picture again leaves the listener's cover.
        s.choose_wallpaper("cat-stargazing");
        assert_eq!(s.wallpaper.dim, Some(0.7));
        s.choose_wallpaper("shiba-matcha");
        assert_eq!(s.wallpaper.dim, None);
    }

    #[test]
    fn a_look_sets_all_three_parts() {
        let mut s = settings();
        let onsen = LOOKS.iter().find(|l| l.id == "onsen").unwrap();
        s.apply_look(onsen);
        assert_eq!(s.theme.mode, Mode::Scheme(Scheme::Espresso));
        assert_eq!(s.theme.accent, Accent::Amber);
        assert_eq!(s.wallpaper.id, "capybara-onsen");
    }

    #[test]
    fn the_listeners_own_picture_comes_and_goes() {
        let mut s = settings();
        let light = ImageLight {
            luminance: 0.4,
            spread: 0.1,
        };
        s.set_custom(light);
        assert_eq!(s.wallpaper.id, wallpaper::CUSTOM);
        assert!(s.custom.is_some());
        s.forget_custom();
        assert_eq!(s.wallpaper.id, wallpaper::NONE);
        assert!(s.custom.is_none());
        // Another wallpaper is not disturbed by the picture going.
        s.set_custom(light);
        s.choose_wallpaper("shiba-matcha");
        s.forget_custom();
        assert_eq!(s.wallpaper.id, "shiba-matcha");
    }

    #[test]
    fn the_account_copy_holds_the_webs_keys_and_leaves_the_device_out() {
        let mut s = settings();
        s.set_reduce_motion(ReduceMotion::On);
        s.set_refraction(false);
        let doc = s.to_doc();
        let keys: Vec<&str> = doc.keys().map(String::as_str).collect();
        for key in [
            "theme.mode",
            "theme.accent",
            "theme.aurora",
            "glass.transparency",
            "glass.clarity",
            "motion.backdrop",
            "motion.player",
            "motion.speed",
            "motion.strength",
            "wallpaper.id",
            "wallpaper.blur",
            "wallpaper.dim",
        ] {
            assert!(keys.contains(&key), "{key}");
        }
        assert_eq!(keys.len(), 12);
        // "Reduce motion" and the lens are this computer's.
        assert!(!doc.contains_key("motion.reduce") && !doc.contains_key("glass.refraction"));
        // The listener's own picture is not sent.
        s.set_custom(ImageLight {
            luminance: 0.5,
            spread: 0.1,
        });
        assert!(!s.to_doc().contains_key("wallpaper.id"));
    }

    #[test]
    fn the_account_copy_is_applied_without_counting_as_an_edit() {
        let mut s = settings();
        s.set_reduce_motion(ReduceMotion::On);
        let before = s.edits();
        let mut doc = settings().to_doc();
        doc.insert("theme.mode".into(), json!("dusk"));
        doc.insert("theme.accent".into(), json!("rose"));
        doc.insert("glass.clarity".into(), json!(0.3));
        doc.insert("motion.backdrop".into(), json!("flow"));
        doc.insert("motion.speed".into(), json!(1.5));
        doc.insert("wallpaper.id".into(), json!("red-panda-autumn"));
        doc.insert("wallpaper.blur".into(), json!(6));
        doc.insert("wallpaper.dim".into(), Value::Null);
        assert!(s.apply_doc(&sync::parse(&Value::Object(doc.into_iter().collect()))));
        assert_eq!(s.edits(), before, "an arrival is not the listener's edit");
        assert!(s.revision() > 0);
        assert_eq!(s.theme.mode, Mode::Scheme(Scheme::Dusk));
        assert_eq!(s.theme.accent, Accent::Rose);
        assert!((s.glass.clarity - 0.3).abs() < 1e-6);
        assert_eq!(s.motion.backdrop, BackdropMotion::Flow);
        assert_eq!(s.motion.speed, 1.5);
        assert_eq!(s.wallpaper.id, "red-panda-autumn");
        assert_eq!(s.wallpaper.blur, 6);
        // "Reduce motion" stayed what this computer had.
        assert_eq!(s.motion.reduce, ReduceMotion::On);
        // The same copy again changes nothing.
        let again = s.to_doc();
        assert!(!s.apply_doc(&again));
    }

    #[test]
    fn a_device_with_its_own_picture_keeps_it_when_the_account_names_another() {
        let mut s = settings();
        s.set_custom(ImageLight {
            luminance: 0.5,
            spread: 0.1,
        });
        let mut doc = s.to_doc();
        doc.insert("wallpaper.id".into(), json!("shiba-matcha"));
        s.apply_doc(&doc);
        assert_eq!(s.wallpaper.id, wallpaper::CUSTOM);
        // And an account that says "the listener's picture" cannot make this one show it.
        let mut other = settings();
        let mut doc = other.to_doc();
        doc.insert("wallpaper.id".into(), json!("custom"));
        other.apply_doc(&doc);
        assert_eq!(other.wallpaper.id, wallpaper::NONE);
    }

    #[test]
    fn the_file_reads_back_what_it_wrote() {
        let mut s = settings();
        s.set_mode(Mode::System);
        s.set_accent(Accent::Graphite);
        s.set_speed(1.7);
        s.set_lyric_font(LyricFont::Script);
        s.set_custom(ImageLight {
            luminance: 0.31,
            spread: 0.12,
        });
        let raw = s.to_json();
        assert_eq!(ThemeSettings::parse(&raw["theme"]), s.theme);
        assert_eq!(MotionSettings::parse(&raw["motion"]), s.motion);
        assert_eq!(WallpaperSettings::parse(&raw["wallpaper"]), s.wallpaper);
        assert_eq!(
            ImageLight::parse(&raw["wallpaper"]["customLight"]).map(|l| l.luminance),
            Some(0.31)
        );
        assert_eq!(raw["lyricFont"], json!("script"));
    }
}
