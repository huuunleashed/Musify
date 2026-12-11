//! Colour schemes, accents and the aurora's strength (`apps/web/src/design/theme.ts`,
//! `themes.css`, and `paletteFromHue` in `lib/palette.ts`).
//!
//! A scheme is a tone (which way the text goes) with its own canvas and ink; it only
//! reassigns tokens, and no view asks which scheme is on. The accent is a hue: the aurora's
//! (the artwork's, or a pinned accent's), at the lightness the tone reads on.

use rune::{Color, oklch, oklcha};
use serde_json::Value;

use crate::theme::{Palette, Theme, hsl};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
    Dark,
    Light,
    Oled,
    Paper,
    Espresso,
    Dusk,
}

pub struct SchemeInfo {
    pub id: Scheme,
    /// The id the web stores and syncs (`theme.mode`).
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub tone: Tone,
}

/// `SCHEMES` in `theme.ts`, in the order the page shows them.
pub const SCHEMES: [SchemeInfo; 6] = [
    SchemeInfo {
        id: Scheme::Dark,
        key: "dark",
        label: "Tối",
        hint: "Than chì dịu mắt",
        tone: Tone::Dark,
    },
    SchemeInfo {
        id: Scheme::Light,
        key: "light",
        label: "Sáng",
        hint: "Trắng trong cho ban ngày",
        tone: Tone::Light,
    },
    SchemeInfo {
        id: Scheme::Oled,
        key: "oled",
        label: "OLED",
        hint: "Đen tuyệt đối, đỡ tốn pin",
        tone: Tone::Dark,
    },
    SchemeInfo {
        id: Scheme::Paper,
        key: "paper",
        label: "Giấy",
        hint: "Giấy ấm, đọc lâu không chói",
        tone: Tone::Light,
    },
    SchemeInfo {
        id: Scheme::Espresso,
        key: "espresso",
        label: "Espresso",
        hint: "Nâu ấm cho đêm khuya",
        tone: Tone::Dark,
    },
    SchemeInfo {
        id: Scheme::Dusk,
        key: "dusk",
        label: "Đêm xanh",
        hint: "Xanh xám trầm như phòng thu",
        tone: Tone::Dark,
    },
];

impl Scheme {
    pub fn info(self) -> &'static SchemeInfo {
        SCHEMES.iter().find(|s| s.id == self).unwrap_or(&SCHEMES[0])
    }

    pub fn tone(self) -> Tone {
        self.info().tone
    }

    fn from_key(key: &str) -> Option<Scheme> {
        SCHEMES.iter().find(|s| s.key == key).map(|s| s.id)
    }
}

/// A scheme, or "follow the system" (dark or light from the OS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    System,
    Scheme(Scheme),
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::System => "system",
            Mode::Scheme(s) => s.info().key,
        }
    }

    pub fn from_key(key: &str) -> Option<Mode> {
        if key == "system" {
            return Some(Mode::System);
        }
        Scheme::from_key(key).map(Mode::Scheme)
    }

    /// The scheme on screen: the mode, with "system" resolved.
    pub fn resolve(self, system_dark: bool) -> Scheme {
        match self {
            Mode::System if system_dark => Scheme::Dark,
            Mode::System => Scheme::Light,
            Mode::Scheme(s) => s,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Accent {
    Artwork,
    Crimson,
    Amber,
    Emerald,
    Teal,
    Cobalt,
    Indigo,
    Rose,
    Graphite,
}

pub struct AccentInfo {
    pub id: Accent,
    pub key: &'static str,
    pub label: &'static str,
    /// `None`: follows the artwork.
    pub hue: Option<f32>,
}

/// `ACCENTS` in `theme.ts`.
pub const ACCENTS: [AccentInfo; 9] = [
    AccentInfo {
        id: Accent::Artwork,
        key: "artwork",
        label: "Theo ảnh bìa",
        hue: None,
    },
    AccentInfo {
        id: Accent::Crimson,
        key: "crimson",
        label: "Đỏ thẫm",
        hue: Some(348.0),
    },
    AccentInfo {
        id: Accent::Amber,
        key: "amber",
        label: "Hổ phách",
        hue: Some(38.0),
    },
    AccentInfo {
        id: Accent::Emerald,
        key: "emerald",
        label: "Lục bảo",
        hue: Some(158.0),
    },
    AccentInfo {
        id: Accent::Teal,
        key: "teal",
        label: "Xanh ngọc",
        hue: Some(188.0),
    },
    AccentInfo {
        id: Accent::Cobalt,
        key: "cobalt",
        label: "Xanh coban",
        hue: Some(212.0),
    },
    AccentInfo {
        id: Accent::Indigo,
        key: "indigo",
        label: "Chàm",
        hue: Some(242.0),
    },
    AccentInfo {
        id: Accent::Rose,
        key: "rose",
        label: "Hồng",
        hue: Some(328.0),
    },
    AccentInfo {
        id: Accent::Graphite,
        key: "graphite",
        label: "Than chì",
        hue: Some(240.0),
    },
];

impl Accent {
    pub fn info(self) -> &'static AccentInfo {
        ACCENTS.iter().find(|a| a.id == self).unwrap_or(&ACCENTS[0])
    }

    pub fn key(self) -> &'static str {
        self.info().key
    }

    pub fn from_key(key: &str) -> Option<Accent> {
        ACCENTS.iter().find(|a| a.key == key).map(|a| a.id)
    }

    /// The pinned hue, or `None` when the accent follows the artwork.
    pub fn hue(self) -> Option<f32> {
        self.info().hue
    }

    /// The aurora lights for a pinned accent; `None` when the artwork decides
    /// (`accentPalette`).
    pub fn palette(self) -> Option<Palette> {
        let hue = self.hue()?;
        Some(palette_from_hue(
            hue,
            if self == Accent::Graphite {
                GRAPHITE_SATURATION
            } else {
                DEFAULT_SATURATION
            },
        ))
    }
}

/// The field's saturation, in percent, and how much colour graphite's lights keep: enough to
/// not look dead, not enough to read as a hue.
const DEFAULT_SATURATION: f32 = 72.0;
const GRAPHITE_SATURATION: f32 = 7.0;

/// Four lights in one hue's family, for an accent the listener pinned: the hue and the same
/// neighbours the artwork rule fills in with (`paletteFromHue`).
pub fn palette_from_hue(hue: f32, saturation: f32) -> Palette {
    let wrap = |h: f32| h.rem_euclid(360.0);
    // The web writes each hue with `toFixed(0)`, so the lights sit on whole degrees.
    let light =
        |h: f32, lightness: f32| hsl(wrap(h).round(), saturation / 100.0, lightness / 100.0);
    Palette {
        lights: [
            light(hue, 54.0),
            light(hue + 32.0, 50.0),
            light(hue - 38.0, 52.0),
            light(hue + 64.0, 48.0),
        ],
        hue: wrap(hue).round() % 360.0,
    }
}

/// `--accent`: the hue at the lightness that reads on the tone's canvas
/// (`--accent-s`, `--accent-l`; graphite is nearly colourless).
pub fn accent_color(tone: Tone, accent: Accent, hue: f32) -> Color {
    let (s, l) = match (tone, accent == Accent::Graphite) {
        (Tone::Dark, false) => (0.82, 0.76),
        (Tone::Light, false) => (0.70, 0.37),
        (Tone::Dark, true) => (0.04, 0.88),
        (Tone::Light, true) => (0.05, 0.22),
    };
    hsl(hue, s, l)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuroraLevel {
    Full,
    Subtle,
    Off,
}

impl AuroraLevel {
    pub fn key(self) -> &'static str {
        match self {
            AuroraLevel::Full => "full",
            AuroraLevel::Subtle => "subtle",
            AuroraLevel::Off => "off",
        }
    }

    pub fn from_key(key: &str) -> Option<AuroraLevel> {
        [AuroraLevel::Full, AuroraLevel::Subtle, AuroraLevel::Off]
            .into_iter()
            .find(|l| l.key() == key)
    }
}

/// What the listener chose (`ThemeSettings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeSettings {
    pub mode: Mode,
    pub accent: Accent,
    pub aurora: AuroraLevel,
}

impl Default for ThemeSettings {
    /// `DEFAULT_THEME`.
    fn default() -> Self {
        Self {
            mode: Mode::Scheme(Scheme::Dark),
            accent: Accent::Artwork,
            aurora: AuroraLevel::Full,
        }
    }
}

impl ThemeSettings {
    /// Reads the stored object; anything missing or unknown falls back to the default
    /// (`parseThemeSettings`).
    pub fn parse(raw: &Value) -> Self {
        let d = Self::default();
        let get = |k: &str| raw.get(k).and_then(Value::as_str);
        Self {
            mode: get("mode").and_then(Mode::from_key).unwrap_or(d.mode),
            accent: get("accent").and_then(Accent::from_key).unwrap_or(d.accent),
            aurora: get("aurora")
                .and_then(AuroraLevel::from_key)
                .unwrap_or(d.aurora),
        }
    }

    pub fn to_json(self) -> Value {
        serde_json::json!({
            "mode": self.mode.key(),
            "accent": self.accent.key(),
            "aurora": self.aurora.key(),
        })
    }
}

/// The tokens of a scheme (`themes.css`): the tone's base, then what the scheme reassigns. The
/// accent is the field's, handed in because it moves with the artwork.
pub fn theme_for(scheme: Scheme, accent: Color) -> Theme {
    let tone = scheme.tone();
    let mut t = match tone {
        Tone::Dark => Theme {
            bg: oklch(0.12, 0.012, 265.0),
            text: oklch(0.97, 0.004, 265.0),
            text2: oklcha(0.97, 0.004, 265.0, 0.68),
            text3: oklcha(0.97, 0.004, 265.0, 0.52),
            line: oklcha(1.0, 0.0, 0.0, 0.10),
            hover: oklcha(1.0, 0.0, 0.0, 0.06),
            press: oklcha(1.0, 0.0, 0.0, 0.12),
            field: oklcha(1.0, 0.0, 0.0, 0.06),
            accent,
            on_accent: oklch(0.16, 0.01, 265.0),
            warn: oklch(0.86, 0.14, 85.0),
            danger: oklch(0.80, 0.13, 20.0),
            shadow: oklcha(0.0, 0.0, 0.0, 0.45),
            surface: oklch(0.21, 0.015, 265.0),
            tone,
        },
        Tone::Light => Theme {
            bg: oklch(0.965, 0.006, 265.0),
            text: oklch(0.21, 0.02, 265.0),
            text2: oklcha(0.21, 0.02, 265.0, 0.72),
            text3: oklcha(0.21, 0.02, 265.0, 0.58),
            line: oklcha(0.0, 0.0, 0.0, 0.10),
            hover: oklcha(0.2, 0.02, 265.0, 0.06),
            press: oklcha(0.2, 0.02, 265.0, 0.11),
            field: oklcha(0.2, 0.02, 265.0, 0.06),
            accent,
            on_accent: oklch(0.99, 0.0, 0.0),
            warn: oklch(0.5, 0.13, 70.0),
            danger: oklch(0.52, 0.19, 25.0),
            shadow: oklcha(0.2, 0.03, 265.0, 0.3),
            surface: oklch(0.99, 0.003, 265.0),
            tone,
        },
    };
    match scheme {
        Scheme::Dark | Scheme::Light => {}
        // True black, so pixels are off wherever nothing is drawn.
        Scheme::Oled => {
            t.bg = oklch(0.0, 0.0, 0.0);
            t.surface = oklch(0.14, 0.005, 265.0);
        }
        // Warm paper: cream canvas, brown-black ink, nothing pure white to glare.
        Scheme::Paper => {
            t.bg = oklch(0.955, 0.014, 80.0);
            t.text = oklch(0.24, 0.016, 60.0);
            t.text2 = oklcha(0.24, 0.016, 60.0, 0.74);
            t.text3 = oklcha(0.24, 0.016, 60.0, 0.6);
            t.line = oklcha(0.3, 0.03, 60.0, 0.12);
            t.hover = oklcha(0.3, 0.03, 60.0, 0.07);
            t.field = t.hover;
            t.press = oklcha(0.3, 0.03, 60.0, 0.12);
            t.surface = oklch(0.985, 0.01, 85.0);
        }
        // Espresso: warm brown-black, cream ink.
        Scheme::Espresso => {
            t.bg = oklch(0.165, 0.013, 55.0);
            t.text = oklch(0.95, 0.014, 75.0);
            t.text2 = oklcha(0.95, 0.014, 75.0, 0.7);
            t.text3 = oklcha(0.95, 0.014, 75.0, 0.54);
            t.hover = oklcha(0.95, 0.03, 70.0, 0.07);
            t.field = t.hover;
            t.press = oklcha(0.95, 0.03, 70.0, 0.13);
            t.on_accent = oklch(0.2, 0.02, 55.0);
            t.surface = oklch(0.24, 0.02, 55.0);
        }
        // Dusk: blue slate.
        Scheme::Dusk => {
            t.bg = oklch(0.185, 0.03, 258.0);
            t.text = oklch(0.96, 0.01, 250.0);
            t.text2 = oklcha(0.96, 0.01, 250.0, 0.7);
            t.text3 = oklcha(0.96, 0.01, 250.0, 0.54);
            t.hover = oklcha(0.9, 0.04, 250.0, 0.07);
            t.field = t.hover;
            t.press = oklcha(0.9, 0.04, 250.0, 0.13);
            t.on_accent = oklch(0.2, 0.03, 258.0);
            t.surface = oklch(0.27, 0.035, 258.0);
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn srgb8(c: Color) -> [u8; 3] {
        let enc = |v: f32| {
            let v = if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        [enc(c.r), enc(c.g), enc(c.b)]
    }

    #[test]
    fn the_schemes_are_the_webs_and_know_their_tone() {
        let keys: Vec<_> = SCHEMES.iter().map(|s| s.key).collect();
        assert_eq!(keys, ["dark", "light", "oled", "paper", "espresso", "dusk"]);
        assert_eq!(Scheme::Paper.tone(), Tone::Light);
        assert_eq!(Scheme::Oled.tone(), Tone::Dark);
        assert_eq!(Scheme::Light.tone(), Tone::Light);
        for s in SCHEMES.iter() {
            assert_eq!(Mode::from_key(s.key), Some(Mode::Scheme(s.id)));
        }
        assert_eq!(Mode::from_key("system"), Some(Mode::System));
        assert_eq!(Mode::from_key("neon"), None);
    }

    #[test]
    fn system_follows_the_os_and_a_scheme_stays_put() {
        assert_eq!(Mode::System.resolve(true), Scheme::Dark);
        assert_eq!(Mode::System.resolve(false), Scheme::Light);
        assert_eq!(Mode::Scheme(Scheme::Paper).resolve(true), Scheme::Paper);
    }

    #[test]
    fn the_canvases_are_the_webs() {
        let accent = Color::WHITE;
        // oklch(0.12 0.012 265) is rgb(4 6 10); oklch(0) is black.
        assert_eq!(srgb8(theme_for(Scheme::Dark, accent).bg), [4, 6, 10]);
        assert_eq!(srgb8(theme_for(Scheme::Oled, accent).bg), [0, 0, 0]);
        // The light canvases are lighter than any dark one, the ink darker than the canvas.
        for s in [Scheme::Light, Scheme::Paper] {
            let t = theme_for(s, accent);
            assert_eq!(t.tone, Tone::Light);
            assert!(t.bg.r > 0.85 && t.text.r < 0.2, "{s:?}");
        }
        for s in [Scheme::Dark, Scheme::Oled, Scheme::Espresso, Scheme::Dusk] {
            let t = theme_for(s, accent);
            assert_eq!(t.tone, Tone::Dark);
            assert!(t.bg.r < 0.1 && t.text.r > 0.8, "{s:?}");
        }
    }

    #[test]
    fn the_accent_reads_on_each_tone() {
        // `hsl(165 82% 76%)` on dark, the resting accent: #90f4db.
        assert_eq!(
            srgb8(accent_color(Tone::Dark, Accent::Artwork, 165.0)),
            [0x90, 0xf4, 0xdb]
        );
        // Dark enough on light to carry white text: hsl(165 70% 37%).
        let on_light = accent_color(Tone::Light, Accent::Artwork, 165.0);
        assert!(on_light.g < 0.4, "{on_light:?}");
        // Graphite is grey on both.
        for tone in [Tone::Dark, Tone::Light] {
            let [r, g, b] = srgb8(accent_color(tone, Accent::Graphite, 240.0));
            assert!(r.abs_diff(b) < 10 && g.abs_diff(b) < 10, "{r} {g} {b}");
        }
    }

    #[test]
    fn a_pinned_accent_lights_the_field_in_its_family() {
        assert!(Accent::Artwork.palette().is_none());
        let crimson = Accent::Crimson.palette().unwrap();
        assert_eq!(crimson.hue, 348.0);
        // 348, +32, -38 and +64 degrees, as `paletteFromHue`.
        let want = |h: f32, l: f32| srgb8(hsl(h, 0.72, l));
        assert_eq!(srgb8(crimson.lights[0]), want(348.0, 0.54));
        assert_eq!(srgb8(crimson.lights[1]), want(20.0, 0.50));
        assert_eq!(srgb8(crimson.lights[2]), want(310.0, 0.52));
        assert_eq!(srgb8(crimson.lights[3]), want(52.0, 0.48));
        // Graphite keeps almost no colour.
        let graphite = Accent::Graphite.palette().unwrap();
        let [r, _, b] = srgb8(graphite.lights[0]);
        assert!(r.abs_diff(b) < 30, "{r} {b}");
    }

    #[test]
    fn settings_read_back_and_fall_back_on_nonsense() {
        let s = ThemeSettings {
            mode: Mode::System,
            accent: Accent::Teal,
            aurora: AuroraLevel::Subtle,
        };
        assert_eq!(ThemeSettings::parse(&s.to_json()), s);
        assert_eq!(
            ThemeSettings::parse(&json!({ "mode": "neon", "accent": 3, "aurora": null })),
            ThemeSettings::default()
        );
        assert_eq!(ThemeSettings::parse(&Value::Null), ThemeSettings::default());
    }
}
