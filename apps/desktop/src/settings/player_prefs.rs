//! What the player keeps between launches (`musify.player.v1` in `apps/web/src/player/store.ts`):
//! the volume, normalization, mute, shuffle and repeat, in `%APPDATA%\Musify\player.json`. Per computer, not
//! synced, as on the web.

use serde_json::{Value, json};

use crate::library::disk::Disk;
use crate::player::{Repeat, volume::DEFAULT_VOLUME};

const FILE: &str = "player.json";
/// Version 2: the slider follows a curve (`volume.ts`). Levels saved before it were on a
/// straight line and mostly at 100 %, which was too loud; they reset once. The client began
/// at version 2, so only a file that says so is believed.
const VERSION: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerPrefs {
    /// The slider's position, 0..1.
    pub volume: f32,
    pub muted: bool,
    pub normalize: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
}

impl Default for PlayerPrefs {
    fn default() -> Self {
        Self {
            volume: DEFAULT_VOLUME,
            muted: false,
            normalize: true,
            shuffle: false,
            repeat: Repeat::Off,
        }
    }
}

fn repeat_key(r: Repeat) -> &'static str {
    match r {
        Repeat::Off => "off",
        Repeat::All => "all",
        Repeat::One => "one",
    }
}

impl PlayerPrefs {
    /// `loadPrefs`: anything missing or odd is the default.
    pub fn parse(raw: &Value) -> Self {
        let d = Self::default();
        let current = raw.get("version").and_then(Value::as_u64) == Some(VERSION);
        Self {
            volume: raw
                .get("volume")
                .and_then(Value::as_f64)
                .filter(|v| current && (0.0..=1.0).contains(v))
                .map_or(d.volume, |v| v as f32),
            muted: raw.get("muted").and_then(Value::as_bool) == Some(true),
            normalize: raw
                .get("normalize")
                .and_then(Value::as_bool)
                .unwrap_or(d.normalize),
            shuffle: raw.get("shuffle").and_then(Value::as_bool) == Some(true),
            repeat: [Repeat::Off, Repeat::All, Repeat::One]
                .into_iter()
                .find(|r| raw.get("repeat").and_then(Value::as_str) == Some(repeat_key(*r)))
                .unwrap_or(d.repeat),
        }
    }

    pub fn to_json(self) -> Value {
        json!({
            "version": VERSION,
            "volume": (f64::from(self.volume) * 1000.0).round() / 1000.0,
            "muted": self.muted,
            "normalize": self.normalize,
            "shuffle": self.shuffle,
            "repeat": repeat_key(self.repeat),
        })
    }
}

/// Reads the file at launch and writes it again when the player's choices change.
#[derive(Default)]
pub struct Keeper {
    disk: Disk,
    saved: Option<PlayerPrefs>,
}

impl Keeper {
    /// What was kept, and the start of keeping it.
    pub fn load(&mut self) -> PlayerPrefs {
        self.disk = Disk::open();
        let prefs = self
            .disk
            .read(FILE)
            .map_or_else(PlayerPrefs::default, |v| PlayerPrefs::parse(&v));
        self.saved = Some(prefs);
        prefs
    }

    /// Writes `now` if it is not what was last kept. A slider drag changes it every frame;
    /// the disk's own slot keeps only the newest text.
    pub fn keep(&mut self, now: PlayerPrefs) {
        if self.saved == Some(now) {
            return;
        }
        self.saved = Some(now);
        self.disk.write(FILE, now.to_json().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefs_read_back_what_they_wrote() {
        let p = PlayerPrefs {
            volume: 0.35,
            muted: true,
            normalize: false,
            shuffle: true,
            repeat: Repeat::All,
        };
        assert_eq!(PlayerPrefs::parse(&p.to_json()), p);
    }

    #[test]
    fn a_volume_from_before_the_curve_is_forgotten_but_the_rest_stays() {
        let old = PlayerPrefs::parse(&json!({
            "version": 1, "volume": 0.95, "muted": true, "shuffle": true, "repeat": "one"
        }));
        assert_eq!(old.volume, DEFAULT_VOLUME);
        assert!(old.muted && old.shuffle);
        assert!(old.normalize);
        assert_eq!(old.repeat, Repeat::One);
    }

    #[test]
    fn nonsense_is_the_default() {
        assert_eq!(PlayerPrefs::parse(&Value::Null), PlayerPrefs::default());
        let odd = PlayerPrefs::parse(&json!({
            "version": 2, "volume": 4, "muted": "yes", "shuffle": 1, "repeat": "loud"
        }));
        assert_eq!(odd, PlayerPrefs::default());
    }
}
