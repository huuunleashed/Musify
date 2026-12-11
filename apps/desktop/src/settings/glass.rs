//! The listener's say over the glass material (`apps/web/src/glass/mode.ts`): how see-through
//! it is, whether it bends what is behind it, and whether it is transparent at all.

use serde_json::{Value, json};

use crate::glass::Mode;

/// "Độ trong suốt". `System` follows the OS's "reduce transparency".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transparency {
    System,
    On,
    Off,
}

impl Transparency {
    pub fn key(self) -> &'static str {
        match self {
            Transparency::System => "system",
            Transparency::On => "on",
            Transparency::Off => "off",
        }
    }

    pub fn from_key(key: &str) -> Option<Transparency> {
        [Transparency::System, Transparency::On, Transparency::Off]
            .into_iter()
            .find(|t| t.key() == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassSettings {
    pub transparency: Transparency,
    /// Lets the listener drop the lens but keep the frost ("Thấu kính").
    pub refraction: bool,
    /// How see-through the glass is: 0 is dense, 1 is nearly clear.
    pub clarity: f32,
}

impl Default for GlassSettings {
    /// The owner's choice (2026-11-28): glass stays transparent even when the OS asks for less
    /// transparency, and nearly clear.
    fn default() -> Self {
        Self {
            transparency: Transparency::On,
            refraction: true,
            clarity: 0.95,
        }
    }
}

impl GlassSettings {
    /// `parseGlassSettings`: anything missing or unknown falls back to the default.
    pub fn parse(raw: &Value) -> Self {
        let d = Self::default();
        Self {
            transparency: raw
                .get("transparency")
                .and_then(Value::as_str)
                .and_then(Transparency::from_key)
                .unwrap_or(d.transparency),
            refraction: raw
                .get("refraction")
                .and_then(Value::as_bool)
                .unwrap_or(d.refraction),
            clarity: match raw.get("clarity").and_then(Value::as_f64) {
                Some(c) if c.is_finite() => c.clamp(0.0, 1.0) as f32,
                _ => d.clarity,
            },
        }
    }

    pub fn to_json(self) -> Value {
        json!({
            "transparency": self.transparency.key(),
            "refraction": self.refraction,
            "clarity": (f64::from(self.clarity) * 100.0).round() / 100.0,
        })
    }

    /// Which tier of the material is in effect (`resolveGlassMode`). The client's lens works
    /// everywhere, so only the listener's settings and the OS's preference decide.
    pub fn mode(self, system_reduces_transparency: bool) -> Mode {
        let transparent = match self.transparency {
            Transparency::On => true,
            Transparency::Off => false,
            Transparency::System => !system_reduces_transparency,
        };
        if !transparent {
            Mode::Solid
        } else if self.refraction {
            Mode::Refract
        } else {
            Mode::Frost
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_owners() {
        let d = GlassSettings::default();
        assert_eq!(d.transparency, Transparency::On);
        assert!(d.refraction);
        assert_eq!(d.clarity, 0.95);
    }

    #[test]
    fn the_mode_follows_transparency_then_the_lens() {
        let mut g = GlassSettings::default();
        // "On" ignores the OS, as the owner chose.
        assert_eq!(g.mode(true), Mode::Refract);
        g.refraction = false;
        assert_eq!(g.mode(false), Mode::Frost);
        g.transparency = Transparency::System;
        assert_eq!(g.mode(false), Mode::Frost);
        assert_eq!(g.mode(true), Mode::Solid);
        g.transparency = Transparency::Off;
        assert_eq!(g.mode(false), Mode::Solid);
    }

    #[test]
    fn reading_clamps_and_falls_back() {
        let g = GlassSettings::parse(
            &json!({ "transparency": "off", "refraction": false, "clarity": 7 }),
        );
        assert_eq!(g.transparency, Transparency::Off);
        assert!(!g.refraction);
        assert_eq!(g.clarity, 1.0);
        let junk = GlassSettings::parse(&json!({ "transparency": "maybe", "clarity": "x" }));
        assert_eq!(junk, GlassSettings::default());
        assert_eq!(GlassSettings::parse(&json!({ "clarity": -2 })).clarity, 0.0);
    }

    #[test]
    fn the_settings_read_back_what_they_wrote() {
        let g = GlassSettings {
            transparency: Transparency::System,
            refraction: false,
            clarity: 0.4,
        };
        assert_eq!(GlassSettings::parse(&g.to_json()), g);
    }
}
