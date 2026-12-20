//! What the music goes through on its way to the device: the equalizer's ten filters, the
//! preamp, the volume and mute, as the web's audio graph has them (`audioGraph.ts`: a preamp
//! `GainNode` and ten `BiquadFilterNode`s). Changes glide with the web's 20 ms time constant
//! (`setTargetAtTime(…, 0.02)`), so moving a fader or the volume never clicks.

use crate::equalizer::{self, BANDS, Coefficients, Gains};

/// `setTargetAtTime`'s time constant on the web.
const GLIDE_SECONDS: f64 = 0.02;
/// A measurement may arrive during playback. Ease it in over about a second,
/// independently of the quick response the volume slider and mute need.
const LEVEL_SECONDS: f64 = 0.35;
/// Frames between coefficient updates while a band glides.
const BLOCK: usize = 32;
/// Close enough to the target to stop gliding, in dB.
const SNAP_DB: f64 = 0.001;

/// How the music should sound: the curve and preamp the equalizer asks for (flat while it is
/// off), and the volume (amplitude, after `volume::amplitude_for`) and mute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub gains: Gains,
    pub preamp_db: f64,
    pub normalization_db: f64,
    pub volume: f32,
    pub muted: bool,
}

impl Default for Mix {
    fn default() -> Self {
        Self {
            gains: equalizer::FLAT,
            preamp_db: 0.0,
            normalization_db: 0.0,
            volume: 1.0,
            muted: false,
        }
    }
}

/// One channel's memory of one biquad (direct form 1): the last two inputs and outputs.
#[derive(Clone, Copy, Debug, Default)]
struct History {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

pub struct Chain {
    rate: f64,
    channels: usize,
    /// Each band's gain now and where it is gliding to, in dB, and its coefficients now.
    now: Gains,
    target: Gains,
    coefficients: [Coefficients; 10],
    /// `history[band * channels + channel]`.
    history: Vec<History>,
    /// Output gain (safe preamp × volume × mute) now and where it is gliding to, linear.
    gain: f64,
    gain_target: f64,
    level: f64,
    level_target: f64,
    level_glide: f64,
    /// Frames left of a fade-in, and its length.
    fade_left: usize,
    fade_len: usize,
    /// Per block: how far a glide moves toward its target.
    glide: f64,
}

impl Chain {
    pub fn new(rate: u32, channels: usize) -> Self {
        let rate = f64::from(rate.max(1));
        let channels = channels.max(1);
        Self {
            rate,
            channels,
            now: equalizer::FLAT,
            target: equalizer::FLAT,
            coefficients: [Coefficients::IDENTITY; 10],
            history: vec![History::default(); BANDS.len() * channels],
            gain: 1.0,
            gain_target: 1.0,
            level: 1.0,
            level_target: 1.0,
            level_glide: 1.0 - (-(BLOCK as f64) / (LEVEL_SECONDS * rate)).exp(),
            fade_left: 0,
            fade_len: 0,
            glide: 1.0 - (-(BLOCK as f64) / (GLIDE_SECONDS * rate)).exp(),
        }
    }

    /// Glides to `mix` from wherever it is.
    pub fn set(&mut self, mix: &Mix) {
        self.target = mix.gains.map(equalizer::clamp_gain);
        let preamp = equalizer::safe_preamp(&self.target, mix.preamp_db, self.rate);
        let volume = if mix.muted || !mix.volume.is_finite() {
            0.0
        } else {
            f64::from(mix.volume.clamp(0.0, 1.0))
        };
        self.gain_target = 10f64.powf(preamp / 20.0) * volume;
        self.level_target = if mix.normalization_db.is_finite() {
            10f64.powf(mix.normalization_db.clamp(-24.0, 0.0) / 20.0)
        } else {
            1.0
        };
    }

    /// Takes `mix` at once, with no glide (a track starting).
    pub fn jump(&mut self, mix: &Mix) {
        self.set(mix);
        self.now = self.target;
        for (i, c) in self.coefficients.iter_mut().enumerate() {
            *c = equalizer::band(i, self.now[i], self.rate);
        }
        self.gain = self.gain_target;
        self.level = self.level_target;
    }

    /// Forgets the music before a jump in it (a seek), so the filters do not ring with it.
    pub fn reset(&mut self) {
        self.history.fill(History::default());
    }

    /// Fades the next `frames` in from silence: after a seek, or after the music ran dry.
    pub fn fade_in(&mut self, frames: usize) {
        self.fade_len = frames.max(1);
        self.fade_left = self.fade_len;
    }

    fn gliding(&self) -> bool {
        self.now != self.target || self.gain != self.gain_target || self.level != self.level_target
    }

    /// Nothing to do: every band flat, unity gain, no fade.
    fn transparent(&self) -> bool {
        !self.gliding()
            && self.now.iter().all(|g| *g == 0.0)
            && self.gain == 1.0
            && self.level == 1.0
            && self.fade_left == 0
    }

    /// Filters interleaved samples in place.
    pub fn process(&mut self, samples: &mut [f32]) {
        let ch = self.channels;
        let frames = samples.len() / ch;
        if frames == 0 {
            return;
        }
        if self.transparent() {
            // Every filter is the identity, whose outputs equal its inputs: keep each band's
            // memory that way, so taking it up again later starts without a jump.
            for c in 0..ch {
                let last = f64::from(samples[(frames - 1) * ch + c]);
                let before = if frames > 1 {
                    f64::from(samples[(frames - 2) * ch + c])
                } else {
                    self.history[c].x1
                };
                for b in 0..BANDS.len() {
                    self.history[b * ch + c] = History {
                        x1: last,
                        x2: before,
                        y1: last,
                        y2: before,
                    };
                }
            }
            return;
        }
        for block in samples.chunks_mut(BLOCK * ch) {
            let block_frames = block.len() / ch;
            let gain_from = self.gain * self.level;
            if self.gliding() {
                self.step_glide();
            }
            let gain_to = self.gain * self.level;
            for f in 0..block_frames {
                // The output gain moves in a straight line across the block.
                let t = (f + 1) as f64 / block_frames as f64;
                let mut g = gain_from + (gain_to - gain_from) * t;
                if self.fade_left > 0 {
                    let done = (self.fade_len - self.fade_left) as f64 / self.fade_len as f64;
                    g *= done;
                    self.fade_left -= 1;
                }
                for c in 0..ch {
                    let i = f * ch + c;
                    let mut x = f64::from(block[i]);
                    for (b, k) in self.coefficients.iter().enumerate() {
                        let h = &mut self.history[b * ch + c];
                        let y = k.b0 * x + k.b1 * h.x1 + k.b2 * h.x2 - k.a1 * h.y1 - k.a2 * h.y2;
                        *h = History {
                            x1: x,
                            x2: h.x1,
                            y1: y,
                            y2: h.y1,
                        };
                        x = y;
                    }
                    block[i] = (x * g) as f32;
                }
            }
        }
    }

    fn step_glide(&mut self) {
        self.level += (self.level_target - self.level) * self.level_glide;
        if (self.level_target - self.level).abs() < 1e-6 {
            self.level = self.level_target;
        }
        for i in 0..BANDS.len() {
            let (now, to) = (self.now[i], self.target[i]);
            if now == to {
                continue;
            }
            let next = now + (to - now) * self.glide;
            self.now[i] = if (to - next).abs() < SNAP_DB {
                to
            } else {
                next
            };
            self.coefficients[i] = equalizer::band(i, self.now[i], self.rate);
        }
        let (g, to) = (self.gain, self.gain_target);
        let next = g + (to - g) * self.glide;
        // A thousandth of a dB, or silence reached.
        self.gain = if (to - next).abs() <= to.abs() * 1.2e-4 || (to == 0.0 && next.abs() < 1e-6) {
            to
        } else {
            next
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equalizer::{PRESETS, headroom_for, response_at};

    const RATE: u32 = 44_100;

    fn sine(freq: f64, amplitude: f64, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|n| {
                let v = (amplitude
                    * (std::f64::consts::TAU * freq * n as f64 / f64::from(RATE)).sin())
                    as f32;
                [v, v]
            })
            .collect()
    }

    /// The peak of the left channel over the last `tail` frames.
    fn peak(samples: &[f32], tail: usize) -> f64 {
        samples
            .chunks(2)
            .rev()
            .take(tail)
            .map(|f| f64::from(f[0].abs()))
            .fold(0.0, f64::max)
    }

    /// The root mean square of the left channel over the last `tail` frames: unlike the
    /// sampled peak, it does not depend on where the samples fall on the wave.
    fn rms(samples: &[f32], tail: usize) -> f64 {
        let sum: f64 = samples
            .chunks(2)
            .rev()
            .take(tail)
            .map(|f| f64::from(f[0]).powi(2))
            .sum();
        (sum / tail as f64).sqrt()
    }

    fn mix(gains: Gains, preamp_db: f64) -> Mix {
        Mix {
            gains,
            preamp_db,
            ..Mix::default()
        }
    }

    #[test]
    fn flat_and_full_volume_changes_nothing_at_all() {
        let mut chain = Chain::new(RATE, 2);
        chain.jump(&Mix::default());
        let input = sine(440.0, 0.9, 4096);
        let mut out = input.clone();
        chain.process(&mut out);
        assert_eq!(out, input);
    }

    #[test]
    fn the_running_filters_do_what_the_curve_says() {
        // A sine through the real chain, against the response the panel draws.
        let mut gains = equalizer::FLAT;
        gains[3] = 6.0;
        gains[7] = -9.0;
        for freq in [250.0, 1000.0, 4000.0, 100.0] {
            let mut chain = Chain::new(RATE, 2);
            chain.jump(&mix(gains, 0.0));
            let input = sine(freq, 0.1, RATE as usize);
            let mut s = input.clone();
            chain.process(&mut s);
            let heard = 20.0 * (rms(&s, 22_050) / rms(&input, 22_050)).log10();
            let pre = equalizer::safe_preamp(&gains, 0.0, f64::from(RATE));
            let drawn = response_at(freq, &gains, pre, f64::from(RATE));
            assert!(
                (heard - drawn).abs() < 0.1,
                "{freq} Hz: heard {heard} drawn {drawn}"
            );
        }
    }

    #[test]
    fn no_preset_clips_full_scale_music_at_its_loudest_frequency() {
        for p in &PRESETS {
            let pre = headroom_for(&p.gains);
            // Its loudest band centre, and the low corner the bass shelves lift most.
            let mut loudest = 40.0;
            let mut best = f64::NEG_INFINITY;
            for f in equalizer::log_frequencies(200) {
                let r = response_at(f, &p.gains, 0.0, f64::from(RATE));
                if r > best {
                    best = r;
                    loudest = f;
                }
            }
            let mut chain = Chain::new(RATE, 2);
            chain.jump(&mix(p.gains, pre));
            let mut s = sine(loudest, 1.0, RATE as usize);
            chain.process(&mut s);
            let top = peak(&s, 8000);
            assert!(top <= 1.0005, "{} at {loudest:.0} Hz peaks at {top}", p.id);
        }
    }

    #[test]
    fn measured_gain_only_attenuates_and_leaves_the_volume_curve_in_place() {
        let mut chain = Chain::new(RATE, 2);
        for (db, expected) in [(-6.0206, 0.125), (6.0, 0.25), (f64::NAN, 0.25)] {
            chain.jump(&Mix {
                volume: 0.25,
                normalization_db: db,
                ..Mix::default()
            });
            let mut out = [1.0; 64];
            chain.process(&mut out);
            assert!(out.iter().all(|v| (*v - expected).abs() < 0.0001));
        }
    }

    #[test]
    fn a_late_measurement_fades_slowly_without_delaying_mute() {
        let mut chain = Chain::new(RATE, 2);
        let mix = Mix {
            normalization_db: -12.0,
            ..Mix::default()
        };
        chain.set(&mix);
        let mut out = vec![1.0; 2 * RATE as usize / 10];
        chain.process(&mut out);
        assert!(out[0] > 0.999 && out[out.len() - 1] > 0.8);
        let mut tail = vec![1.0; 2 * RATE as usize * 3];
        chain.process(&mut tail);
        assert!((tail[tail.len() - 1] - 0.2512).abs() < 0.001);
        chain.set(&Mix {
            muted: true,
            ..Mix::default()
        });
        let mut muted = vec![1.0; RATE as usize];
        chain.process(&mut muted);
        assert_eq!(muted[muted.len() - 1], 0.0);
    }

    #[test]
    fn changes_glide_instead_of_jumping() {
        let mut chain = Chain::new(RATE, 2);
        chain.jump(&Mix::default());
        // Ten time constants: 200 ms.
        let mut s = vec![0.5f32; 2 * 8820];
        chain.set(&Mix {
            volume: 0.25,
            ..Mix::default()
        });
        chain.process(&mut s);
        // No sample steps by more than a glide allows, and it ends where it was asked to.
        let steps = s.chunks(2).map(|f| f[0]).collect::<Vec<_>>();
        let largest = steps
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(largest < 0.01, "a step of {largest}");
        assert!((steps[steps.len() - 1] - 0.125).abs() < 1e-3);
    }

    #[test]
    fn mute_reaches_silence() {
        let mut chain = Chain::new(RATE, 2);
        chain.jump(&Mix::default());
        chain.set(&Mix {
            muted: true,
            ..Mix::default()
        });
        let mut s = sine(440.0, 0.8, RATE as usize / 2);
        chain.process(&mut s);
        assert_eq!(peak(&s, 1000), 0.0);
    }

    #[test]
    fn a_fade_in_starts_from_silence() {
        let mut chain = Chain::new(RATE, 2);
        chain.jump(&Mix::default());
        chain.fade_in(441);
        let mut s = vec![1.0f32; 2 * 1000];
        chain.process(&mut s);
        assert_eq!(s[0], 0.0);
        assert!(s[2 * 220] > 0.4 && s[2 * 220] < 0.6);
        assert_eq!(s[2 * 999], 1.0);
    }

    #[test]
    fn coming_back_from_flat_starts_without_a_jump() {
        let mut chain = Chain::new(RATE, 2);
        chain.jump(&Mix::default());
        let mut s = sine(60.0, 0.5, 4410);
        chain.process(&mut s);
        let last = s[s.len() - 2];
        // Turned on: the first samples after continue the wave rather than leap.
        let mut gains = equalizer::FLAT;
        gains[1] = 0.5;
        chain.set(&mix(gains, 0.0));
        let mut next = sine(60.0, 0.5, 4420)[2 * 4410..].to_vec();
        chain.process(&mut next);
        assert!((next[0] - last).abs() < 0.01, "{last} then {}", next[0]);
    }
}
