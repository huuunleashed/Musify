//! The music's spectrum as the web's `AnalyserNode` gives it (`apps/web/src/player/audioGraph.ts`:
//! `fftSize` 2048, `smoothingTimeConstant` 0.82, the default −100 to −30 dB range), so the
//! visuals that read it (`features/relax/wave.ts`'s band levels, the player backdrop's pulse)
//! are ported with their maths unchanged: 1024 bytes, 0 to 255, each the level of a band
//! `rate / 2048` Hz wide, as `getByteFrequencyData` fills them.
//!
//! The Web Audio spec's recipe, step by step: the newest 2048 samples (mixed to mono) are
//! multiplied by a Blackman window (α = 0.16), Fourier-transformed, and each bin's magnitude is
//! divided by 2048; that magnitude is smoothed over time (`τ·previous + (1 − τ)·now`), turned
//! into decibels (`20·log10`) and mapped from −100…−30 dB onto 0…255.
//!
//! The samples come from the render callback's tap (`tap.rs`), read up to the frame the
//! speakers are playing, after the equalizer, the volume and the fades: what is heard. The
//! transform runs on the window's thread, when a visual asks, never in the render callback: a
//! 2048-point transform is some 40 µs, and nothing costs anything while no visual is up.
//!
//! The FFT is hand-written radix-2 rather than a crate: the size is fixed, so it is a table
//! and a loop of forty lines, checked against a direct transform in the tests, and the exe
//! carries nothing more.

use std::f32::consts::TAU;

/// The transform's length, in samples (`analyser.fftSize`).
pub const FFT_SIZE: usize = 2048;
/// How many levels a reading holds (`analyser.frequencyBinCount`).
pub const BINS: usize = FFT_SIZE / 2;
/// The decibel range the bytes map (`minDecibels`, `maxDecibels`).
pub const MIN_DB: f32 = -100.0;
pub const MAX_DB: f32 = -30.0;
/// `analyser.smoothingTimeConstant`, per read of a visual that draws at 60 frames a second.
pub const SMOOTHING: f32 = 0.82;
/// The web smooths once per read, and a visual reads once per animation frame.
const WEB_READS_PER_SECOND: f32 = 60.0;

pub struct Analyser {
    window: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    reverse: Vec<u16>,
    re: Vec<f32>,
    im: Vec<f32>,
    /// Each bin's smoothed magnitude (the spec's `X̂`).
    smooth: Vec<f32>,
    bytes: Vec<u8>,
}

impl Default for Analyser {
    fn default() -> Self {
        let n = FFT_SIZE as f32;
        let bits = FFT_SIZE.trailing_zeros();
        Self {
            // The spec's Blackman: 0.42 − 0.5·cos(2πi/N) + 0.08·cos(4πi/N).
            window: (0..FFT_SIZE)
                .map(|i| {
                    let x = i as f32 / n;
                    0.42 - 0.5 * (TAU * x).cos() + 0.08 * (2.0 * TAU * x).cos()
                })
                .collect(),
            cos: (0..FFT_SIZE / 2)
                .map(|k| (TAU * k as f32 / n).cos())
                .collect(),
            sin: (0..FFT_SIZE / 2)
                .map(|k| (TAU * k as f32 / n).sin())
                .collect(),
            reverse: (0..FFT_SIZE)
                .map(|i| (i.reverse_bits() >> (usize::BITS - bits)) as u16)
                .collect(),
            re: vec![0.0; FFT_SIZE],
            im: vec![0.0; FFT_SIZE],
            smooth: vec![0.0; BINS],
            bytes: vec![0; BINS],
        }
    }
}

impl Analyser {
    /// The levels as of the last reading.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether every level is zero: nothing to draw, nothing to decay.
    pub fn is_silent(&self) -> bool {
        self.smooth.iter().all(|m| *m == 0.0)
    }

    /// Reads `samples` (the newest 2048, oldest first) `seconds` after the last reading, and
    /// returns the levels. The web smooths once per read at 60 reads a second; a visual that
    /// draws at another rate gets the same time constant by smoothing in proportion.
    pub fn analyse(&mut self, samples: &[f32], seconds: f32) -> &[u8] {
        for (i, (re, w)) in self.re.iter_mut().zip(&self.window).enumerate() {
            *re = samples.get(i).copied().unwrap_or(0.0) * w;
        }
        self.im.fill(0.0);
        self.transform();
        let keep = Self::keep(seconds);
        let scale = 1.0 / FFT_SIZE as f32;
        for (k, smooth) in self.smooth.iter_mut().enumerate() {
            let magnitude = self.re[k].hypot(self.im[k]) * scale;
            *smooth = keep * *smooth + (1.0 - keep) * magnitude;
        }
        self.measure()
    }

    /// A reading of silence: what the levels were fall away as they do on the web when the
    /// music stops, and settle at zero once nothing is left to hear.
    pub fn analyse_silence(&mut self, seconds: f32) -> &[u8] {
        let keep = Self::keep(seconds);
        for smooth in &mut self.smooth {
            *smooth *= keep;
            // −200 dB: far below the −100 dB floor, so it reads zero and can stop being decayed.
            if *smooth < 1e-10 {
                *smooth = 0.0;
            }
        }
        self.measure()
    }

    /// What survives of the last smoothed magnitudes after `seconds`.
    fn keep(seconds: f32) -> f32 {
        let reads = (seconds * WEB_READS_PER_SECOND).clamp(0.05, 600.0);
        SMOOTHING.powf(reads)
    }

    /// Decibels, then bytes: `floor(255 / (max − min) · (dB − min))`, kept in range.
    fn measure(&mut self) -> &[u8] {
        let span = 255.0 / (MAX_DB - MIN_DB);
        for (byte, smooth) in self.bytes.iter_mut().zip(&self.smooth) {
            *byte = if *smooth > 0.0 {
                let db = 20.0 * smooth.log10();
                (span * (db - MIN_DB)).floor().clamp(0.0, 255.0) as u8
            } else {
                0
            };
        }
        &self.bytes
    }

    /// An in-place radix-2 transform of `re` and `im` (decimation in time).
    fn transform(&mut self) {
        for i in 0..FFT_SIZE {
            let j = usize::from(self.reverse[i]);
            if j > i {
                self.re.swap(i, j);
                self.im.swap(i, j);
            }
        }
        let mut size = 2;
        while size <= FFT_SIZE {
            let half = size / 2;
            let step = FFT_SIZE / size;
            for start in (0..FFT_SIZE).step_by(size) {
                for k in 0..half {
                    // e^(−2πik/size)
                    let (wr, wi) = (self.cos[k * step], -self.sin[k * step]);
                    let (a, b) = (start + k, start + k + half);
                    let tr = self.re[b] * wr - self.im[b] * wi;
                    let ti = self.re[b] * wi + self.im[b] * wr;
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                }
            }
            size <<= 1;
        }
    }
}

/// What a visual reads: the levels, and how wide a level is (`analyser.context.sampleRate /
/// analyser.fftSize`).
#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    pub bytes: &'a [u8],
    pub bin_hz: f32,
}

/// The analyser and what it needs to be read like the web's: one reading per frame however many
/// visuals ask (the web's analyser holds its answer within a render quantum), at a rate the
/// reads' spacing sets.
pub struct Spectrum {
    analyser: Analyser,
    window: Vec<f32>,
    /// The sample rate of the last music read (48 kHz before any).
    rate: u32,
    /// When the levels were last made.
    at: Option<f64>,
}

/// Reads closer together than this are one frame's: they share a reading.
const SAME_FRAME: f64 = 0.004;
/// The longest gap smoothing counts: after a long rest the levels start afresh anyway.
const LONGEST_GAP: f64 = 2.0;

impl Default for Spectrum {
    fn default() -> Self {
        Self {
            analyser: Analyser::default(),
            window: vec![0.0; FFT_SIZE],
            rate: 48_000,
            at: None,
        }
    }
}

impl Spectrum {
    /// The levels at `now` (seconds on the frame clock). `heard` fills the window with the
    /// newest samples the speakers are playing and says the sample rate, or answers `None`
    /// when nothing is playing, and the levels fall away to zero.
    pub fn read(&mut self, now: f64, heard: impl FnOnce(&mut [f32]) -> Option<u32>) -> Reading<'_> {
        let gap = self.at.map(|at| now - at);
        if gap.is_none_or(|g| !(0.0..SAME_FRAME).contains(&g)) {
            let seconds = gap.map_or(LONGEST_GAP, |g| g.clamp(SAME_FRAME, LONGEST_GAP)) as f32;
            match heard(&mut self.window) {
                Some(rate) => {
                    self.rate = rate.max(1);
                    self.analyser.analyse(&self.window, seconds);
                }
                None if self.analyser.is_silent() => {}
                None => {
                    self.analyser.analyse_silence(seconds);
                }
            }
            self.at = Some(now);
        }
        self.reading()
    }

    /// The levels as they stand.
    pub fn reading(&self) -> Reading<'_> {
        Reading {
            bytes: self.analyser.bytes(),
            bin_hz: self.rate as f32 / FFT_SIZE as f32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// A sine of `amplitude` at the centre of bin `bin`, 2048 samples.
    fn tone(bin: usize, amplitude: f32) -> Vec<f32> {
        (0..FFT_SIZE)
            .map(|i| amplitude * (TAU * bin as f32 * i as f32 / FFT_SIZE as f32).sin())
            .collect()
    }

    /// The first reading of a window: the previous levels carry no weight after a long gap.
    fn first(samples: &[f32]) -> Vec<u8> {
        Analyser::default().analyse(samples, 5.0).to_vec()
    }

    #[test]
    fn the_transform_matches_the_definition() {
        // A direct transform of a few mixed tones, windowed as the analyser does.
        let mut a = Analyser::default();
        let samples: Vec<f32> = (0..FFT_SIZE)
            .map(|i| {
                let t = i as f32;
                0.3 * (TAU * 50.0 * t / 2048.0).sin()
                    + 0.2 * (TAU * 301.5 * t / 2048.0).cos()
                    + 0.1 * ((i * 7919 % 101) as f32 / 101.0 - 0.5)
            })
            .collect();
        for (i, (re, w)) in a.re.iter_mut().zip(&a.window).enumerate() {
            *re = samples[i] * w;
        }
        a.im.fill(0.0);
        let windowed = a.re.clone();
        a.transform();
        let mut worst = 0.0f32;
        let mut biggest = 0.0f32;
        for k in [0, 1, 7, 50, 51, 300, 301, 302, 777, 1023, 1024] {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (n, x) in windowed.iter().enumerate() {
                let angle = f64::from(TAU) * (k * n % FFT_SIZE) as f64 / FFT_SIZE as f64;
                re += f64::from(*x) * angle.cos();
                im -= f64::from(*x) * angle.sin();
            }
            worst = worst.max((a.re[k] - re as f32).abs().max((a.im[k] - im as f32).abs()));
            biggest = biggest.max(re.abs() as f32);
        }
        assert!(worst < biggest * 1e-4, "off by {worst} of {biggest}");
    }

    #[test]
    fn a_tone_stands_up_in_its_own_bin_at_the_level_the_web_gives() {
        // 0.01 across the window: A/2 × 0.42 (the Blackman's mean) = 0.0021, −53.6 dB, so
        // floor(255 / 70 × 46.4) = 169.
        let bytes = first(&tone(100, 0.01));
        assert_eq!(bytes.len(), BINS);
        let peak = bytes.iter().enumerate().max_by_key(|(_, b)| **b).unwrap();
        assert_eq!(peak.0, 100);
        assert!((168..=170).contains(peak.1), "peak {}", peak.1);
        // The Blackman main lobe is ±3 bins wide, and a few bins on it has fallen far: well
        // under the peak, and the rest of the spectrum is below −100 dB.
        assert!(bytes[103] < bytes[100] / 2, "{}", bytes[103]);
        assert!(
            bytes[96] < 40 && bytes[110] == 0 && bytes[400] == 0,
            "{bytes:?}"
        );
        assert!(bytes[..90].iter().all(|b| *b < 5));
    }

    #[test]
    fn the_band_a_frequency_falls_in_is_the_sample_rate_over_the_transform_length() {
        let spectrum = Spectrum::default();
        assert_eq!(spectrum.reading().bin_hz, 48_000.0 / 2048.0);
        // 1 kHz at 48 kHz sits in bin 43 (23.4 Hz wide).
        assert_eq!((1000.0 / (RATE / 2048.0)).round() as usize, 43);
    }

    #[test]
    fn loud_music_fills_the_top_of_the_range_and_silence_is_zero() {
        // A half-scale tone is −13.5 dB at its peak: well past −30 dB, so the byte is full.
        assert_eq!(first(&tone(64, 0.5))[64], 255);
        assert!(first(&vec![0.0; FFT_SIZE]).iter().all(|b| *b == 0));
        // A window the transform is given short is treated as if the rest were silence.
        assert!(first(&[0.0; 10]).iter().all(|b| *b == 0));
    }

    #[test]
    fn levels_ease_in_with_the_webs_time_constant() {
        let mut a = Analyser::default();
        let samples = tone(100, 0.01);
        let full = first(&samples)[100];
        // One read a sixtieth of a second after the start: 18 % of the magnitude, −14.9 dB,
        // which is 54 levels lower.
        let one = a.analyse(&samples, 1.0 / 60.0)[100];
        assert!(
            (i32::from(full) - i32::from(one) - 54).abs() <= 2,
            "{full} then {one}"
        );
        // A second later it has all but arrived.
        let later = a.analyse(&samples, 1.0)[100];
        assert!(i32::from(full) - i32::from(later) <= 1);
    }

    #[test]
    fn the_time_constant_holds_whatever_rate_the_visual_reads_at() {
        let samples = tone(100, 0.01);
        let mut slow = Analyser::default();
        let mut fast = Analyser::default();
        slow.analyse(&samples, 5.0);
        fast.analyse(&samples, 5.0);
        // The music stops. Two reads at 60 a second, or one at 30: the same fall.
        fast.analyse_silence(1.0 / 60.0);
        fast.analyse_silence(1.0 / 60.0);
        slow.analyse_silence(2.0 / 60.0);
        for (a, b) in fast.bytes().iter().zip(slow.bytes()) {
            assert!(a.abs_diff(*b) <= 1, "{a} against {b}");
        }
    }

    #[test]
    fn when_the_music_stops_the_levels_fall_to_zero_and_stay() {
        let mut a = Analyser::default();
        a.analyse(&tone(100, 0.01), 5.0);
        assert!(a.bytes()[100] > 100);
        assert!(!a.is_silent());
        let mut reads = 0;
        while !a.is_silent() {
            a.analyse_silence(1.0 / 60.0);
            reads += 1;
            assert!(reads < 400, "never settled");
        }
        assert!(a.bytes().iter().all(|b| *b == 0));
        // Within a few seconds, as the web's decay is (0.82 per read at 60 a second).
        assert!(reads < 250, "{reads} reads");
    }

    #[test]
    fn a_reading_is_made_once_a_frame_however_many_visuals_ask() {
        let mut spectrum = Spectrum::default();
        let samples = tone(100, 0.01);
        let asked = std::cell::Cell::new(0);
        let heard = |into: &mut [f32]| {
            asked.set(asked.get() + 1);
            into.copy_from_slice(&samples);
            Some(44_100)
        };
        let a = spectrum.read(1.0, heard).bytes.to_vec();
        let b = spectrum.read(1.001, heard).bytes.to_vec();
        assert_eq!(a, b);
        assert_eq!(asked.get(), 1, "the second ask is the same frame");
        let c = spectrum.read(1.0167, heard);
        assert_eq!(c.bin_hz, 44_100.0 / 2048.0);
        assert_eq!(asked.get(), 2);
    }

    #[test]
    fn nothing_playing_reads_as_silence() {
        let mut spectrum = Spectrum::default();
        let samples = tone(100, 0.01);
        spectrum.read(1.0, |into| {
            into.copy_from_slice(&samples);
            Some(48_000)
        });
        assert!(spectrum.reading().bytes[100] > 100);
        // Paused: the window answers that nothing is playing, and the levels die away within
        // seconds.
        let mut t = 1.0;
        for _ in 0..200 {
            t += 1.0 / 60.0;
            let reading = spectrum.read(t, |_| None);
            if reading.bytes.iter().all(|b| *b == 0) {
                return;
            }
        }
        panic!("the levels never fell to zero");
    }
}
