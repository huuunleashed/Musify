//! Relax mode's sound wave, drawn the way Siri draws its own: smooth because the shape is made,
//! not sampled (`apps/web/src/features/relax/wave.ts`). Each colour is a few soft bumps (a ripple
//! under a bell) that swell in, ripple, fade and are replaced; the music only sets how tall they
//! stand, eased. A bell over the whole width pins both ends to the straight line, so the motion
//! gathers in the middle. Pure; `paint.rs` draws it.
//!
//! Drawing the real waveform instead, even low-passed and lined up frame to frame, jumped too
//! much to look calm (the owner, 2026-11-29).

use std::f32::consts::TAU;

/// 1 at 0, falling smoothly to almost nothing by ±3: the attenuation curve of Siri's wave.
pub fn bell(x: f32, sharpness: f32) -> f32 {
    (sharpness / (sharpness + x * x)).powf(sharpness)
}

/// The curve with the web's own sharpness, 4.
pub fn bell4(x: f32) -> f32 {
    bell(x, 4.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bump {
    /// How tall it stands now, 0 to `max`.
    pub amplitude: f32,
    pub max: f32,
    /// Where it sits, in bump units from the middle.
    pub offset: f32,
    /// How wide it spreads.
    pub width: f32,
    /// How fast its ripple moves, relative to the others.
    pub speed: f32,
    pub phase: f32,
    pub direction: f32,
    /// Seconds left before it starts to fade.
    pub life: f32,
}

/// A source of numbers in [0, 1).
pub type Random<'a> = &'a mut dyn FnMut() -> f32;

fn between(random: Random, low: f32, high: f32) -> f32 {
    low + (high - low) * random()
}

pub fn spawn_bump(random: Random) -> Bump {
    Bump {
        amplitude: 0.0,
        max: between(random, 0.35, 1.0),
        offset: between(random, -3.0, 3.0),
        width: between(random, 1.0, 3.0),
        speed: between(random, 0.5, 1.0),
        phase: between(random, 0.0, TAU),
        direction: if random() < 0.5 { -1.0 } else { 1.0 },
        life: between(random, 1.2, 3.6),
    }
}

/// A colour's bumps when it starts: two to four.
pub fn spawn_bumps(random: Random) -> Vec<Bump> {
    let count = 2 + (random() * 3.0).floor() as usize;
    (0..count).map(|_| spawn_bump(&mut *random)).collect()
}

/// Units of height a bump gains or loses each second as it comes and goes.
const SWELL: f32 = 1.1;

/// Moves the bumps on by `seconds`: each grows while it lives, then fades; a faded one is
/// replaced by a new one somewhere else, so the wave never repeats and never empties. `pace` is
/// how fast the ripples move, in radians a second.
pub fn advance(bumps: &mut [Bump], seconds: f32, pace: f32, random: Random) {
    for bump in bumps.iter_mut() {
        bump.life -= seconds;
        let swell = if bump.life > 0.0 { SWELL } else { -SWELL } * seconds;
        bump.amplitude = (bump.amplitude + swell).clamp(0.0, bump.max);
        bump.phase = (bump.phase + pace * bump.speed * seconds) % TAU;
        if bump.life <= 0.0 && bump.amplitude == 0.0 {
            *bump = spawn_bump(&mut *random);
        }
    }
}

/// How far the line runs each way from the middle, in bump units.
const SPAN: f32 = 18.0;

/// The height at `u` (−1 at the left, 1 at the right): the bumps' ripples, each kept to its own
/// neighbourhood by a bell, under one wide bell that brings both ends down to the line. 0 to
/// about 1.
pub fn height_at(bumps: &[Bump], u: f32) -> f32 {
    let at = u * SPAN;
    let mut sum = 0.0;
    for bump in bumps {
        let x = at / bump.width - bump.offset;
        sum += (bump.amplitude * (bump.direction * x - bump.phase).sin() * bell4(x)).abs();
    }
    ((sum / bumps.len().max(1) as f32) * 2.2).min(1.0) * bell(u * 1.8, 4.0)
}

/// A thin strand of the silk style: how much its ripple is scaled, how opaque and how wide.
#[derive(Clone, Copy, Debug)]
pub struct Strand {
    pub scale: f32,
    pub alpha: f32,
    pub width: f32,
}

/// The thin strands of the silk style: each the same ripple, scaled and some turned over.
pub const STRANDS: [Strand; 5] = [
    Strand {
        scale: -0.5,
        alpha: 0.12,
        width: 1.0,
    },
    Strand {
        scale: -0.17,
        alpha: 0.22,
        width: 1.0,
    },
    Strand {
        scale: 0.25,
        alpha: 0.4,
        width: 1.0,
    },
    Strand {
        scale: 0.5,
        alpha: 0.6,
        width: 1.25,
    },
    Strand {
        scale: 1.0,
        alpha: 1.0,
        width: 2.0,
    },
];

/// A strand's height at `u` (−1 to 1): a ripple under a flat-topped bell that is 0 at the ends.
pub fn strand_at(u: f32, phase: f32, frequency: f32) -> f32 {
    let x = u * 2.0;
    let envelope = (2.0 / (2.0 + x.powi(4))).powi(2);
    envelope * (frequency * x - phase).sin()
}

/// The silk's usual ripple frequency.
pub const STRAND_FREQUENCY: f32 = 6.0;

/// Toward a target by a share of the gap: one share up, another down.
pub fn ease(current: f32, target: f32, rise: f32, fall: f32) -> f32 {
    current + (target - current) * if target > current { rise } else { fall }
}

/// The average level, 0 to 1, of an analyser's byte spectrum between two frequencies.
pub fn band_level(spectrum: &[u8], hz_per_bin: f32, from: f32, to: f32) -> f32 {
    let first = ((from / hz_per_bin).floor() as usize).max(1);
    let last = spectrum
        .len()
        .min(((to / hz_per_bin).ceil() as usize).max(first + 1));
    if last <= first {
        return 0.0;
    }
    let sum: f32 = spectrum[first..last].iter().map(|b| f32::from(*b)).sum();
    sum / (last - first) as f32 / 255.0
}

/// The three voices each colour follows: the bass, the middle (the voice), the highs.
pub const BANDS: [(f32, f32); 3] = [(40.0, 250.0), (250.0, 2000.0), (2000.0, 8000.0)];

/// Hz edges of each bar, spaced evenly on a log scale from 40 Hz to 16 kHz.
pub fn band_edges(count: usize) -> Vec<f32> {
    let (low, high) = (40.0f32.ln(), 16_000.0f32.ln());
    (0..=count)
        .map(|i| (low + (high - low) * i as f32 / count as f32).exp())
        .collect()
}

/// What the music is, as the wave sees it: the levels of the three voices, kept across a pause
/// and a resize so the wave settles or picks up smoothly (`WaveState` in `MusicWidgets.tsx`).
#[derive(Clone, Debug)]
pub struct Memory {
    /// One set of bumps per colour: the bass, the voice, the highs.
    pub layers: [Vec<Bump>; 3],
    /// Each band's level, eased, 0 to 1.
    pub levels: [f32; 3],
    /// What each band has reached lately, so a quiet volume still fills the widget.
    pub loud: [f32; 3],
    /// The silk's ripple and the orb's turn.
    pub phase: f32,
    pub turn: f32,
    /// The bars' levels, and the loudest of them lately.
    pub meters: Vec<f32>,
    pub loudest: f32,
}

/// A reading of the spectrum and how wide a bin is, or nothing while nothing is heard.
pub type Heard<'a> = Option<(&'a [u8], f32)>;

impl Memory {
    pub fn fresh(random: Random) -> Self {
        Self {
            layers: [
                spawn_bumps(&mut *random),
                spawn_bumps(&mut *random),
                spawn_bumps(&mut *random),
            ],
            levels: [0.0; 3],
            loud: [0.25; 3],
            phase: 0.0,
            turn: 0.0,
            meters: Vec::new(),
            loudest: 0.2,
        }
    }

    pub fn overall(&self) -> f32 {
        self.levels.iter().copied().fold(0.0, f32::max)
    }

    /// Each band's level, eased: quick to rise, slow to fall, and never in jumps. Returns the
    /// loudest. With nothing heard (`None`) they fall to nothing.
    pub fn listen(&mut self, seconds: f32, heard: Heard) -> f32 {
        let rise = 1.0 - (-seconds / 0.09).exp();
        let fall = 1.0 - (-seconds / 0.4).exp();
        for (index, (from, to)) in BANDS.into_iter().enumerate() {
            let raw = heard.map_or(0.0, |(bytes, hz)| band_level(bytes, hz, from, to));
            let loud = 0.08f32
                .max(raw)
                .max(self.loud[index] * (-seconds / 6.0).exp());
            self.loud[index] = loud;
            self.levels[index] = ease(self.levels[index], (raw / loud).min(1.0), rise, fall);
        }
        let level = self.overall();
        self.phase += seconds * (2.2 + 3.5 * level);
        if heard.is_some() {
            self.turn += seconds * (0.35 + 0.9 * level);
        }
        level
    }

    /// Bars: quick to rise, slower to fall, like a meter. `edges` are the Hz bounds of each
    /// bar. Returns the loudest bar.
    pub fn meter(&mut self, edges: &[f32], heard: Heard) -> f32 {
        let bars = edges.len().saturating_sub(1);
        self.meters.resize(bars, 0.0);
        let mut energy = 0.0f32;
        for index in 0..bars {
            let target = heard.map_or(0.0, |(bytes, hz)| {
                let from = ((edges[index] / hz).floor() as usize).max(1);
                let to = ((edges[index + 1] / hz).ceil() as usize).max(from + 1);
                let top = bytes.iter().take(to).skip(from).copied().max().unwrap_or(0);
                f32::from(top) / 255.0
            });
            let level = self.meters[index];
            self.meters[index] = if target > level {
                target * 0.7 + level * 0.3
            } else {
                level * 0.86 + target * 0.14
            };
            energy = energy.max(self.meters[index]);
        }
        if heard.is_some() {
            self.loudest = 0.12f32.max(energy).max(self.loudest * 0.997);
        }
        energy
    }
}

/// A small, fast, repeatable generator in [0, 1) for the bumps.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next(&mut self) -> f32 {
        // xorshift64*; the top 24 bits make a float that is never 1.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
        bits as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repeatable stand-in for the generator (the web's own test uses this one).
    fn seeded(seed: u64) -> impl FnMut() -> f32 {
        let mut state = seed;
        move || {
            state = state * 16807 % 2_147_483_647;
            (state - 1) as f32 / 2_147_483_646.0
        }
    }

    fn grown(random: &mut impl FnMut() -> f32) -> Vec<Bump> {
        spawn_bumps(random)
            .into_iter()
            .map(|b| Bump {
                amplitude: b.max,
                ..b
            })
            .collect()
    }

    #[test]
    fn has_a_bell_that_is_one_in_the_middle_and_almost_nothing_by_the_ends() {
        assert_eq!(bell4(0.0), 1.0);
        assert!((bell4(1.0) - bell4(-1.0)).abs() < 1e-9);
        assert!(bell4(3.0) < 0.01);
    }

    #[test]
    fn is_straight_at_both_ends_whatever_the_bumps() {
        let mut random = seeded(7);
        for _ in 0..20 {
            let bumps = grown(&mut random);
            assert!(height_at(&bumps, -1.0) < 0.07);
            assert!(height_at(&bumps, 1.0) < 0.07);
            for step in 0..=40 {
                let h = height_at(&bumps, step as f32 * 0.05 - 1.0);
                assert!((0.0..=1.0).contains(&h), "{h}");
            }
        }
    }

    #[test]
    fn is_flat_until_its_bumps_swell_in() {
        let mut bumps = spawn_bumps(&mut seeded(3));
        assert_eq!(height_at(&bumps, 0.0), 0.0);
        advance(&mut bumps, 0.3, 4.0, &mut seeded(3));
        assert!(bumps.iter().all(|b| b.amplitude > 0.0));
    }

    #[test]
    fn changes_only_a_little_from_one_frame_to_the_next() {
        let mut random = seeded(11);
        let mut bumps = grown(&mut random);
        let sample = |bumps: &[Bump]| -> Vec<f32> {
            (0..41)
                .map(|i| height_at(bumps, i as f32 / 20.0 - 1.0))
                .collect()
        };
        let before = sample(&bumps);
        advance(&mut bumps, 1.0 / 60.0, 6.0, &mut random);
        let after = sample(&bumps);
        let change: f32 = before.iter().zip(&after).map(|(a, b)| (a - b).abs()).sum();
        let size: f32 = before.iter().sum();
        assert!(change / size < 0.12, "{}", change / size);
    }

    #[test]
    fn fades_a_bump_at_the_end_of_its_life_and_puts_a_new_one_in_its_place() {
        let mut random = seeded(5);
        let bump = Bump {
            amplitude: 0.05,
            life: 0.01,
            ..spawn_bump(&mut random)
        };
        let mut bumps = [bump];
        advance(&mut bumps, 0.2, 4.0, &mut random);
        assert_ne!(bumps[0], bump);
        assert_eq!(bumps[0].amplitude, 0.0);
    }

    #[test]
    fn draws_silk_strands_that_rest_at_the_ends() {
        assert!(strand_at(-1.0, 0.7, STRAND_FREQUENCY).abs() < 0.02);
        assert!(strand_at(1.0, 2.1, STRAND_FREQUENCY).abs() < 0.02);
        assert!(strand_at(0.05, std::f32::consts::FRAC_PI_2 + 0.6, STRAND_FREQUENCY).abs() > 0.5);
    }

    #[test]
    fn reads_a_band_of_the_spectrum_as_zero_to_one() {
        let spectrum: Vec<u8> = (0..1024)
            .map(|bin| if bin < 20 { 255 } else { 0 })
            .collect();
        assert!((band_level(&spectrum, 23.4, 40.0, 250.0) - 1.0).abs() < 1e-6);
        assert_eq!(band_level(&spectrum, 23.4, 2000.0, 8000.0), 0.0);
        // A range past the end of the spectrum reads as nothing, not as a panic.
        assert_eq!(band_level(&[0u8; 4], 23.4, 40.0, 250.0), 0.0);
        assert_eq!(band_level(&[], 23.4, 40.0, 250.0), 0.0);
    }

    #[test]
    fn eases_faster_up_than_down_when_asked() {
        assert_eq!(ease(0.0, 1.0, 0.5, 0.5), 0.5);
        assert!(ease(0.0, 1.0, 0.4, 0.1) > 1.0 - ease(1.0, 0.0, 0.4, 0.1));
    }

    fn flat_spectrum(level: u8) -> Vec<u8> {
        vec![level; 1024]
    }

    #[test]
    fn the_wave_rises_with_the_music_and_falls_away_when_it_stops() {
        let mut memory = Memory::fresh(&mut seeded(9));
        let loud = flat_spectrum(200);
        let mut last = 0.0;
        for _ in 0..60 {
            last = memory.listen(1.0 / 60.0, Some((&loud, 23.4)));
        }
        assert!(last > 0.9, "a full spectrum fills the wave: {last}");
        assert!(memory.turn > 0.3, "the orb turns while there is music");
        let turned = memory.turn;
        for _ in 0..300 {
            last = memory.listen(1.0 / 60.0, None);
        }
        assert!(last < 0.003, "and it settles when the music stops: {last}");
        assert_eq!(memory.turn, turned, "the orb stops turning");
        assert!(memory.phase > 5.0, "the silk keeps rippling a while");
    }

    #[test]
    fn a_quiet_volume_still_fills_the_widget() {
        let mut memory = Memory::fresh(&mut seeded(2));
        let quiet = flat_spectrum(40);
        let mut last = 0.0;
        for _ in 0..600 {
            last = memory.listen(1.0 / 60.0, Some((&quiet, 23.4)));
        }
        // The same spectrum for ten seconds is the loudest the wave has heard: it reads as full.
        assert!(last > 0.9, "{last}");
    }

    #[test]
    fn levels_rise_quicker_than_they_fall() {
        let mut up = Memory::fresh(&mut seeded(1));
        up.listen(0.1, Some((&flat_spectrum(255), 23.4)));
        let risen = up.overall();
        let mut down = up.clone();
        down.listen(0.1, None);
        assert!(risen > 0.5);
        assert!(
            risen - down.overall() < risen * 0.5,
            "{risen} to {}",
            down.overall()
        );
    }

    #[test]
    fn the_bars_are_spaced_on_a_log_scale_from_forty_hertz_to_sixteen_kilohertz() {
        let edges = band_edges(24);
        assert_eq!(edges.len(), 25);
        assert!((edges[0] - 40.0).abs() < 0.01 && (edges[24] - 16_000.0).abs() < 1.0);
        let ratio = edges[1] / edges[0];
        for pair in edges.windows(2) {
            assert!((pair[1] / pair[0] - ratio).abs() < 1e-3);
        }
    }

    #[test]
    fn a_bar_follows_the_loudest_bin_in_its_band_and_falls_slower_than_it_rises() {
        let edges = band_edges(8);
        let mut memory = Memory::fresh(&mut seeded(4));
        let mut bytes = vec![0u8; 1024];
        // One loud bin at 1 kHz.
        bytes[43] = 255;
        let energy = memory.meter(&edges, Some((&bytes, 23.4375)));
        assert!(energy > 0.6, "{energy}");
        let lit: Vec<usize> = (0..8).filter(|i| memory.meters[*i] > 0.1).collect();
        assert_eq!(lit.len(), 1, "one band: {lit:?}");
        let before = memory.meters[lit[0]];
        memory.meter(&edges, Some((&flat_spectrum(0), 23.4375)));
        let after = memory.meters[lit[0]];
        assert!(
            after < before && after > before * 0.7,
            "{before} to {after}"
        );
        assert!(memory.loudest >= 0.12);
    }

    #[test]
    fn the_generator_stays_in_range_and_wanders() {
        let mut rng = Rng::new(42);
        let drawn: Vec<f32> = (0..1000).map(|_| rng.next()).collect();
        assert!(drawn.iter().all(|v| (0.0..1.0).contains(v)));
        let mean = drawn.iter().sum::<f32>() / 1000.0;
        assert!((0.45..0.55).contains(&mean), "{mean}");
        assert_ne!(Rng::new(1).next(), Rng::new(2).next());
    }
}
