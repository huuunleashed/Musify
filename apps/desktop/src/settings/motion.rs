//! How much the app moves (`apps/web/src/design/motion.ts`): the backdrop behind every page,
//! the livelier one behind the player, and the listener's own "reduce motion", which can
//! follow the system or override it either way.

use serde_json::{Value, json};

/// "Giảm chuyển động".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReduceMotion {
    System,
    On,
    Off,
}

/// Behind every page: held still, breathing slowly, or drifting more freely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackdropMotion {
    Still,
    Breathe,
    Flow,
}

/// Behind the player. `Pulse` follows the music itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerBackdrop {
    Still,
    Aurora,
    Flow,
    Pulse,
}

macro_rules! keyed {
    ($ty:ident { $($variant:ident => $key:literal),+ $(,)? }) => {
        impl $ty {
            pub fn key(self) -> &'static str {
                match self { $($ty::$variant => $key),+ }
            }

            pub fn from_key(key: &str) -> Option<$ty> {
                match key { $($key => Some($ty::$variant),)+ _ => None }
            }
        }
    };
}

keyed!(ReduceMotion { System => "system", On => "on", Off => "off" });
keyed!(BackdropMotion { Still => "still", Breathe => "breathe", Flow => "flow" });
keyed!(PlayerBackdrop { Still => "still", Aurora => "aurora", Flow => "flow", Pulse => "pulse" });

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionSettings {
    pub reduce: ReduceMotion,
    pub backdrop: BackdropMotion,
    pub player: PlayerBackdrop,
    /// Tempo multiplier for the player's backdrop.
    pub speed: f32,
    /// How strongly the player's colours show.
    pub strength: f32,
}

pub const SPEED_RANGE: (f32, f32) = (0.5, 2.0);
pub const STRENGTH_RANGE: (f32, f32) = (0.3, 1.0);

impl Default for MotionSettings {
    /// `DEFAULT_MOTION`.
    fn default() -> Self {
        Self {
            reduce: ReduceMotion::System,
            backdrop: BackdropMotion::Breathe,
            player: PlayerBackdrop::Aurora,
            speed: 1.0,
            strength: 0.8,
        }
    }
}

fn within(value: Option<f64>, (low, high): (f32, f32), fallback: f32) -> f32 {
    match value {
        Some(v) if v.is_finite() => (v as f32).clamp(low, high),
        _ => fallback,
    }
}

impl MotionSettings {
    /// Settings from storage or a synced copy; anything unknown falls back to the default
    /// (`parseMotionSettings`).
    pub fn parse(raw: &Value) -> Self {
        let d = Self::default();
        let key = |k: &str| raw.get(k).and_then(Value::as_str);
        Self {
            reduce: key("reduce")
                .and_then(ReduceMotion::from_key)
                .unwrap_or(d.reduce),
            backdrop: key("backdrop")
                .and_then(BackdropMotion::from_key)
                .unwrap_or(d.backdrop),
            player: key("player")
                .and_then(PlayerBackdrop::from_key)
                .unwrap_or(d.player),
            speed: within(
                raw.get("speed").and_then(Value::as_f64),
                SPEED_RANGE,
                d.speed,
            ),
            strength: within(
                raw.get("strength").and_then(Value::as_f64),
                STRENGTH_RANGE,
                d.strength,
            ),
        }
    }

    pub fn to_json(self) -> Value {
        json!({
            "reduce": self.reduce.key(),
            "backdrop": self.backdrop.key(),
            "player": self.player.key(),
            "speed": round2(self.speed),
            "strength": round2(self.strength),
        })
    }

    /// Whether motion is reduced, given what the system asks for (`motionReduced`).
    pub fn reduced(self, system_prefers_less: bool) -> bool {
        match self.reduce {
            ReduceMotion::On => true,
            ReduceMotion::Off => false,
            ReduceMotion::System => system_prefers_less,
        }
    }

    /// The backdrop's style on screen: held still while motion is reduced.
    pub fn app_backdrop(self, reduced: bool) -> BackdropMotion {
        if reduced {
            BackdropMotion::Still
        } else {
            self.backdrop
        }
    }

    /// The player's style on screen, the same way.
    pub fn player_backdrop(self, reduced: bool) -> PlayerBackdrop {
        if reduced {
            PlayerBackdrop::Still
        } else {
            self.player
        }
    }
}

/// Slider values are kept to two decimals, so the stored and synced numbers stay readable.
fn round2(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_webs() {
        let d = MotionSettings::default();
        assert_eq!(d.reduce, ReduceMotion::System);
        assert_eq!(d.backdrop, BackdropMotion::Breathe);
        assert_eq!(d.player, PlayerBackdrop::Aurora);
        assert_eq!((d.speed, d.strength), (1.0, 0.8));
    }

    #[test]
    fn reading_clamps_and_falls_back() {
        let m = MotionSettings::parse(&json!({
            "reduce": "on", "backdrop": "flow", "player": "pulse", "speed": 9, "strength": 0.0
        }));
        assert_eq!(m.reduce, ReduceMotion::On);
        assert_eq!(m.backdrop, BackdropMotion::Flow);
        assert_eq!(m.player, PlayerBackdrop::Pulse);
        assert_eq!((m.speed, m.strength), (2.0, 0.3));
        let junk = MotionSettings::parse(&json!({ "reduce": 4, "backdrop": "wild", "speed": "x" }));
        assert_eq!(junk, MotionSettings::default());
        assert_eq!(
            MotionSettings::parse(&Value::Null),
            MotionSettings::default()
        );
    }

    #[test]
    fn the_settings_read_back_what_they_wrote() {
        let m = MotionSettings {
            reduce: ReduceMotion::Off,
            backdrop: BackdropMotion::Still,
            player: PlayerBackdrop::Flow,
            speed: 1.5,
            strength: 0.55,
        };
        assert_eq!(MotionSettings::parse(&m.to_json()), m);
    }

    #[test]
    fn the_listener_can_override_the_system_either_way() {
        let mut m = MotionSettings::default();
        assert!(m.reduced(true) && !m.reduced(false));
        m.reduce = ReduceMotion::On;
        assert!(m.reduced(false));
        m.reduce = ReduceMotion::Off;
        assert!(!m.reduced(true));
    }

    #[test]
    fn reduced_motion_holds_both_backdrops_still() {
        let m = MotionSettings {
            backdrop: BackdropMotion::Flow,
            player: PlayerBackdrop::Flow,
            ..MotionSettings::default()
        };
        assert_eq!(m.app_backdrop(true), BackdropMotion::Still);
        assert_eq!(m.player_backdrop(true), PlayerBackdrop::Still);
        assert_eq!(m.app_backdrop(false), BackdropMotion::Flow);
        assert_eq!(m.player_backdrop(false), PlayerBackdrop::Flow);
    }
}
