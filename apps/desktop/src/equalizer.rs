//! The equalizer as numbers (`apps/web/src/player/equalizer.ts`): bands, presets and the
//! response curve the panel draws, with the RBJ cookbook formulas the Web Audio filters use;
//! and the listener's settings (`equalizerStore.ts`), kept on this computer as the web keeps
//! them in this browser. `audio::filter` runs the same filters over the music.

use serde_json::{Value, json};

use crate::library::disk::Disk;

/// Centre frequencies in Hz, one octave apart.
pub const BANDS: [f64; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const LIMIT_DB: f64 = 12.0;
/// Quality of the eight middle bands: about one octave wide.
pub const Q: f64 = 1.41;
/// The rate the web draws its curve at (`responseAt`'s default).
pub const CURVE_RATE: f64 = 48_000.0;

pub type Gains = [f64; 10];
pub const FLAT: Gains = [0.0; 10];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandKind {
    LowShelf,
    Peaking,
    HighShelf,
}

/// The ends are shelves, so "more bass" lifts everything below, not a bump at 32 Hz.
pub fn band_kind(index: usize) -> BandKind {
    if index == 0 {
        BandKind::LowShelf
    } else if index == BANDS.len() - 1 {
        BandKind::HighShelf
    } else {
        BandKind::Peaking
    }
}

/// "32", "1K", "16K".
pub fn band_label(frequency: f64) -> String {
    if frequency >= 1000.0 {
        format!("{}K", frequency / 1000.0)
    } else {
        format!("{frequency}")
    }
}

pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub gains: Gains,
}

pub const PRESETS: [Preset; 12] = [
    preset("flat", "Phẳng", [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    preset("bass", "Tăng trầm", [6, 5, 4, 2, 0, 0, 0, 0, 0, 0]),
    preset("treble", "Tăng bổng", [0, 0, 0, 0, 0, 1, 2, 4, 5, 6]),
    preset("vocal", "Giọng hát", [-2, -2, -1, 1, 3, 4, 3, 1, 0, -1]),
    preset("pop", "Pop", [-1, 1, 3, 4, 3, 0, -1, -1, 1, 2]),
    preset("rock", "Rock", [5, 4, 2, -1, -2, -1, 2, 3, 4, 4]),
    preset("edm", "Điện tử", [6, 5, 2, 0, -1, 1, 0, 2, 4, 5]),
    preset("hiphop", "Hip-hop", [5, 5, 3, 1, -1, -1, 1, 0, 2, 3]),
    preset("acoustic", "Acoustic", [3, 3, 2, 1, 1, 1, 2, 3, 2, 1]),
    preset("jazz", "Jazz", [3, 2, 1, 2, -1, -1, 0, 1, 2, 3]),
    preset("classical", "Cổ điển", [4, 3, 2, 1, -1, -1, 0, 2, 3, 4]),
    preset("night", "Nghe khẽ", [5, 4, 2, 0, 0, 0, 0, 1, 3, 4]),
];

const fn preset(id: &'static str, label: &'static str, db: [i8; 10]) -> Preset {
    let mut gains = [0.0; 10];
    let mut i = 0;
    while i < 10 {
        gains[i] = db[i] as f64;
        i += 1;
    }
    Preset { id, label, gains }
}

pub fn clamp_gain(db: f64) -> f64 {
    if db.is_finite() {
        db.clamp(-LIMIT_DB, LIMIT_DB)
    } else {
        0.0
    }
}

/// Headroom for a curve that lifts: boosting bands on full-scale music clips, so a preset
/// brings the preamp down by part of its largest boost (the web's `headroomFor`).
pub fn headroom_for(gains: &Gains) -> f64 {
    let peak = gains.iter().copied().fold(0.0_f64, f64::max);
    -(peak * 0.6 * 2.0).round() / 2.0
}

/// The preset whose curve this is, if any.
pub fn preset_of(gains: &Gains) -> Option<&'static Preset> {
    PRESETS
        .iter()
        .find(|p| p.gains.iter().zip(gains).all(|(a, b)| (a - b).abs() < 0.01))
}

/// A biquad's coefficients, divided through by `a0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Coefficients {
    /// The filter that changes nothing.
    pub const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };
}

/// RBJ's cookbook, as the Web Audio specification uses it (shelf slope 1).
pub fn coefficients(
    kind: BandKind,
    frequency: f64,
    gain_db: f64,
    sample_rate: f64,
) -> Coefficients {
    let a = 10f64.powf(gain_db / 40.0);
    let w0 = std::f64::consts::TAU * frequency / sample_rate;
    let (sin, cos) = w0.sin_cos();
    let (b0, b1, b2, a0, a1, a2) = match kind {
        BandKind::Peaking => {
            let alpha = sin / (2.0 * Q);
            (
                1.0 + alpha * a,
                -2.0 * cos,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos,
                1.0 - alpha / a,
            )
        }
        BandKind::LowShelf | BandKind::HighShelf => {
            let alpha = sin / 2.0 * std::f64::consts::SQRT_2;
            let root = 2.0 * a.sqrt() * alpha;
            if kind == BandKind::LowShelf {
                (
                    a * (a + 1.0 - (a - 1.0) * cos + root),
                    2.0 * a * (a - 1.0 - (a + 1.0) * cos),
                    a * (a + 1.0 - (a - 1.0) * cos - root),
                    a + 1.0 + (a - 1.0) * cos + root,
                    -2.0 * (a - 1.0 + (a + 1.0) * cos),
                    a + 1.0 + (a - 1.0) * cos - root,
                )
            } else {
                (
                    a * (a + 1.0 + (a - 1.0) * cos + root),
                    -2.0 * a * (a - 1.0 + (a + 1.0) * cos),
                    a * (a + 1.0 + (a - 1.0) * cos - root),
                    a + 1.0 - (a - 1.0) * cos + root,
                    2.0 * (a - 1.0 - (a + 1.0) * cos),
                    a + 1.0 - (a - 1.0) * cos - root,
                )
            }
        }
    };
    Coefficients {
        b0: b0 / a0,
        b1: b1 / a0,
        b2: b2 / a0,
        a1: a1 / a0,
        a2: a2 / a0,
    }
}

/// One band's coefficients at `sample_rate`.
pub fn band(index: usize, gain_db: f64, sample_rate: f64) -> Coefficients {
    if gain_db == 0.0 {
        return Coefficients::IDENTITY;
    }
    coefficients(band_kind(index), BANDS[index], gain_db, sample_rate)
}

/// The sines and cosines of one and two steps of `frequency` at `sample_rate`.
fn turn(frequency: f64, sample_rate: f64) -> [f64; 4] {
    let w = std::f64::consts::TAU * frequency / sample_rate;
    let (s1, c1) = w.sin_cos();
    let (s2, c2) = (2.0 * w).sin_cos();
    [s1, c1, s2, c2]
}

/// A filter's power gain (|H|²) at the frequency `turn` was taken at.
fn power(c: &Coefficients, [s1, c1, s2, c2]: [f64; 4]) -> f64 {
    let num_re = c.b0 + c.b1 * c1 + c.b2 * c2;
    let num_im = -(c.b1 * s1 + c.b2 * s2);
    let den_re = 1.0 + c.a1 * c1 + c.a2 * c2;
    let den_im = -(c.a1 * s1 + c.a2 * s2);
    (num_re * num_re + num_im * num_im) / (den_re * den_re + den_im * den_im)
}

/// A filter's gain at `frequency`, in dB.
pub fn magnitude_db(c: &Coefficients, frequency: f64, sample_rate: f64) -> f64 {
    10.0 * power(c, turn(frequency, sample_rate)).log10()
}

/// The whole chain's gain at `frequency`, in dB.
pub fn response_at(frequency: f64, gains: &Gains, preamp: f64, sample_rate: f64) -> f64 {
    preamp
        + gains
            .iter()
            .enumerate()
            .filter(|(_, g)| **g != 0.0)
            .map(|(i, g)| magnitude_db(&band(i, *g, sample_rate), frequency, sample_rate))
            .sum::<f64>()
}

/// `count` frequencies spread evenly on a log scale from 20 Hz to 20 kHz.
pub fn log_frequencies(count: usize) -> Vec<f64> {
    let (low, high) = (20f64.log10(), 20_000f64.log10());
    let steps = count.max(2) - 1;
    (0..count)
        .map(|i| 10f64.powf(low + (high - low) * i as f64 / steps as f64))
        .collect()
}

/// The loudest the chain makes any frequency, in dB, over a grid fine enough (1/40 octave)
/// that the octave-wide bands cannot peak between its points by more than a hundredth of a dB.
/// It runs on the audio thread when the settings change, so each band's coefficients are
/// worked out once and each frequency takes one logarithm.
pub fn peak_db(gains: &Gains, preamp: f64, sample_rate: f64) -> f64 {
    if gains.iter().all(|g| *g == 0.0) {
        return preamp;
    }
    let filters: [Coefficients; 10] = std::array::from_fn(|i| band(i, gains[i], sample_rate));
    let top = (sample_rate / 2.0 * 0.95).min(20_000.0);
    let (low, high) = (20f64.log10(), top.log10());
    let steps = 400;
    let loudest = (0..=steps)
        .map(|i| 10f64.powf(low + (high - low) * f64::from(i) / f64::from(steps)))
        .chain(BANDS.iter().copied().filter(|f| *f < top))
        .map(|f| {
            let t = turn(f, sample_rate);
            filters.iter().map(|c| power(c, t)).product::<f64>()
        })
        .fold(0.0, f64::max);
    preamp + 10.0 * loudest.log10()
}

/// The preamp the music actually goes through: the listener's, brought down further when the
/// curve would still lift some frequency above full scale, so the sum never clips. The web
/// leaves that to the listener's preamp; here a curve can only lift what has room.
pub fn safe_preamp(gains: &Gains, preamp: f64, sample_rate: f64) -> f64 {
    let over = peak_db(gains, preamp, sample_rate);
    if over > 0.0 { preamp - over } else { preamp }
}

// ---------------------------------------------------------------- the settings

/// `musify.equalizer.v1` on the web.
const FILE: &str = "equalizer.json";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    pub gains: Gains,
    pub preamp: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            gains: FLAT,
            preamp: 0.0,
        }
    }
}

impl Settings {
    /// What was saved, as the web's `load` reads it: anything malformed falls back to off and
    /// flat, gains are clamped, and a list of the wrong length is ignored.
    pub fn from_json(v: &Value) -> Self {
        let mut s = Self {
            enabled: v.get("enabled") == Some(&Value::Bool(true)),
            ..Self::default()
        };
        if let Some(list) = v.get("gains").and_then(Value::as_array)
            && list.len() == BANDS.len()
        {
            for (g, x) in s.gains.iter_mut().zip(list) {
                *g = clamp_gain(x.as_f64().unwrap_or(0.0));
            }
        }
        s.preamp = v
            .get("preamp")
            .and_then(Value::as_f64)
            .map_or(0.0, clamp_gain);
        s
    }

    pub fn to_json(&self) -> Value {
        json!({ "enabled": self.enabled, "gains": self.gains, "preamp": self.preamp })
    }

    /// What the filters are set to: the curve while the equalizer is on, flat while it is off.
    pub fn heard(&self) -> (Gains, f64) {
        if self.enabled {
            (self.gains, self.preamp)
        } else {
            (FLAT, 0.0)
        }
    }
}

/// The settings and where they are kept. They belong to this computer (they depend on the
/// headphones or speakers in use), so, as on the web, they are not synced to the account.
#[derive(Default)]
pub struct Equalizer {
    pub settings: Settings,
    disk: Option<Disk>,
}

impl Equalizer {
    /// The saved settings, read once at launch.
    pub fn load() -> Self {
        let disk = Disk::open();
        let settings = disk
            .read(FILE)
            .map(|v| Settings::from_json(&v))
            .unwrap_or_default();
        Self {
            settings,
            disk: Some(disk),
        }
    }

    fn save(&self) {
        if let Some(disk) = &self.disk {
            disk.write(FILE, self.settings.to_json().to_string());
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.settings.enabled = enabled;
        self.save();
    }

    /// Moving a band or the preamp, or picking a preset, turns the equalizer on, as on the web.
    pub fn set_gain(&mut self, index: usize, db: f64) {
        if let Some(g) = self.settings.gains.get_mut(index) {
            *g = clamp_gain(db);
            self.settings.enabled = true;
            self.save();
        }
    }

    pub fn set_preamp(&mut self, db: f64) {
        self.settings.preamp = clamp_gain(db);
        self.settings.enabled = true;
        self.save();
    }

    pub fn apply_preset(&mut self, id: &str) {
        if let Some(p) = PRESETS.iter().find(|p| p.id == id) {
            self.settings.gains = p.gains;
            self.settings.preamp = headroom_for(&p.gains);
            self.settings.enabled = true;
            self.save();
        }
    }

    /// "Đặt lại": flat, preamp at zero, on or off as it was.
    pub fn reset(&mut self) {
        self.settings.gains = FLAT;
        self.settings.preamp = 0.0;
        self.save();
    }
}

/// A gain as the panel writes it: "+6 dB", "−3.5 dB", "0 dB".
pub fn signed(db: f64) -> String {
    format!("{} dB", signed_number(db))
}

/// "+6", "-3.5", "0", as each band's label above its fader.
pub fn signed_number(db: f64) -> String {
    let db = if db.abs() < 0.005 { 0.0 } else { db };
    let sign = if db > 0.0 { "+" } else { "" };
    if db.fract() == 0.0 {
        format!("{sign}{db:.0}")
    } else {
        format!("{sign}{db:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lift(index: usize, db: f64) -> Gains {
        let mut g = FLAT;
        g[index] = db;
        g
    }

    #[test]
    fn is_flat_when_every_band_is_at_zero() {
        for f in [30.0, 440.0, 9000.0] {
            assert!(response_at(f, &FLAT, 0.0, CURVE_RATE).abs() < 1e-9);
        }
        assert_eq!(band(3, 0.0, 44_100.0), Coefficients::IDENTITY);
    }

    #[test]
    fn each_middle_band_lifts_its_centre_by_what_it_asks() {
        for rate in [44_100.0, 48_000.0] {
            for (i, f) in BANDS.iter().enumerate().skip(1).take(8) {
                for db in [-12.0, -6.0, 3.0, 6.0, 12.0] {
                    let at = response_at(*f, &lift(i, db), 0.0, rate);
                    assert!((at - db).abs() < 0.5, "{f} Hz at {rate}: {at} for {db}");
                }
            }
        }
    }

    #[test]
    fn peaks_at_a_lifted_band_and_fades_an_octave_and_more_away() {
        let gains = lift(5, 6.0);
        assert!((response_at(1000.0, &gains, 0.0, CURVE_RATE) - 6.0).abs() < 0.05);
        assert!(response_at(250.0, &gains, 0.0, CURVE_RATE) < 1.0);
        assert!(response_at(4000.0, &gains, 0.0, CURVE_RATE) < 1.0);
    }

    #[test]
    fn shelves_the_ends_a_bass_lift_holds_all_the_way_down() {
        let gains = lift(0, 6.0);
        // A shelf is at half its gain at its corner and near all of it below.
        assert!((response_at(32.0, &gains, 0.0, CURVE_RATE) - 3.0).abs() < 0.5);
        assert!(response_at(20.0, &gains, 0.0, CURVE_RATE) > 5.0);
        assert!(response_at(1000.0, &gains, 0.0, CURVE_RATE) < 0.5);
        let top = lift(9, -6.0);
        assert!(response_at(19_000.0, &top, 0.0, CURVE_RATE) < -5.0);
    }

    #[test]
    fn adds_the_preamp_everywhere() {
        assert!((response_at(500.0, &FLAT, -3.0, CURVE_RATE) + 3.0).abs() < 1e-9);
    }

    #[test]
    fn gives_room_for_boosts_none_for_cuts() {
        assert_eq!(headroom_for(&lift(0, 6.0)), -3.5);
        let mut cuts = FLAT;
        cuts[0] = -4.0;
        cuts[1] = -2.0;
        assert_eq!(headroom_for(&cuts), 0.0);
    }

    #[test]
    fn the_safe_preamp_keeps_every_preset_at_full_scale_or_below() {
        for rate in [44_100.0, 48_000.0] {
            for p in &PRESETS {
                let pre = safe_preamp(&p.gains, headroom_for(&p.gains), rate);
                let peak = peak_db(&p.gains, pre, rate);
                assert!(peak <= 1e-9, "{} at {rate}: {peak}", p.id);
            }
            // Every band at the top and the preamp at the top: still no louder than the input.
            let all = [LIMIT_DB; 10];
            assert!(peak_db(&all, safe_preamp(&all, LIMIT_DB, rate), rate) <= 1e-9);
        }
    }

    #[test]
    fn the_safe_preamp_leaves_a_curve_with_room_alone() {
        assert_eq!(safe_preamp(&lift(4, -6.0), -2.0, 44_100.0), -2.0);
        assert_eq!(safe_preamp(&FLAT, 0.0, 44_100.0), 0.0);
        // A 6 dB lift with 3.5 dB of preamp still peaks above zero: the rest comes off.
        let pre = safe_preamp(&lift(5, 6.0), -3.5, 44_100.0);
        assert!((pre + 6.0).abs() < 0.02, "{pre}");
    }

    #[test]
    fn recognises_a_preset_curve_and_nothing_else() {
        let rock = PRESETS.iter().find(|p| p.id == "rock").map(|p| p.gains);
        assert_eq!(rock.and_then(|g| preset_of(&g)).map(|p| p.id), Some("rock"));
        assert!(preset_of(&lift(3, 1.0)).is_none());
        assert_eq!(preset_of(&FLAT).map(|p| p.label), Some("Phẳng"));
    }

    #[test]
    fn spreads_frequencies_over_the_audible_range() {
        let points = log_frequencies(5);
        assert!((points[0] - 20.0).abs() < 1e-9);
        assert!((points[4] - 20_000.0).abs() < 1e-6);
        assert!((points[2] - 632.5).abs() < 0.5);
    }

    #[test]
    fn labels_bands_and_gains_as_the_panel_writes_them() {
        assert_eq!(band_label(32.0), "32");
        assert_eq!(band_label(1000.0), "1K");
        assert_eq!(band_label(16000.0), "16K");
        assert_eq!(signed(6.0), "+6 dB");
        assert_eq!(signed(-3.5), "-3.5 dB");
        assert_eq!(signed(0.0), "0 dB");
        assert_eq!(signed_number(-0.0), "0");
    }

    #[test]
    fn reads_saved_settings_as_the_web_does() {
        let saved =
            json!({ "enabled": true, "gains": [1, 2, 3, 4, 5, 6, 7, 8, 9, 40], "preamp": -3.5 });
        let s = Settings::from_json(&saved);
        assert!(s.enabled);
        assert_eq!(s.gains[9], LIMIT_DB);
        assert_eq!(s.preamp, -3.5);
        assert_eq!(Settings::from_json(&s.to_json()), s);
        // Wrong length or garbage: off and flat.
        let bad = Settings::from_json(&json!({ "enabled": "yes", "gains": [1, 2], "preamp": "x" }));
        assert_eq!(bad, Settings::default());
        assert_eq!(bad.heard(), (FLAT, 0.0));
    }

    #[test]
    fn editing_turns_it_on_and_a_preset_brings_its_headroom() {
        let mut eq = Equalizer::default();
        eq.apply_preset("bass");
        assert!(eq.settings.enabled);
        assert_eq!(eq.settings.preamp, -3.5);
        eq.set_enabled(false);
        assert_eq!(eq.settings.heard(), (FLAT, 0.0));
        eq.set_gain(2, 20.0);
        assert!(eq.settings.enabled);
        assert_eq!(eq.settings.gains[2], LIMIT_DB);
        eq.reset();
        assert_eq!((eq.settings.gains, eq.settings.preamp), (FLAT, 0.0));
        assert!(eq.settings.enabled);
    }

    #[test]
    fn every_preset_has_a_gain_for_every_band() {
        for p in &PRESETS {
            assert_eq!(p.gains.len(), BANDS.len());
            assert!(p.gains.iter().all(|g| g.abs() <= LIMIT_DB));
        }
    }
}
