//! The two soft notes that end a focus phase (`chime` in
//! `apps/web/src/features/relax/TimeWidgets.tsx`): 659.25 and 987.77 Hz sines, 0.22 s apart,
//! each rising to 0.08 in 20 ms and fading exponentially over a second and a bit. They play on a
//! stream of their own, so the music is not touched.

use std::f32::consts::TAU;
use std::time::Duration;

use rune_media::{AudioOutput, AudioOutputSpec, SampleFormat};

const RATE: u32 = 44_100;
const NOTES: [f32; 2] = [659.25, 987.77];
const GAP: f32 = 0.22;
/// A note's length, and where its fade starts and ends.
const NOTE_SECONDS: f32 = 1.3;
const RISE: f32 = 0.02;
const FADE_END: f32 = 1.2;
const PEAK: f32 = 0.08;
const FLOOR: f32 = 0.0001;

/// The note's loudness `t` seconds after it starts: a ramp up, then an exponential fall.
fn envelope(t: f32) -> f32 {
    if !(0.0..NOTE_SECONDS).contains(&t) {
        0.0
    } else if t < RISE {
        PEAK * t / RISE
    } else if t < FADE_END {
        PEAK * (FLOOR / PEAK).powf((t - RISE) / (FADE_END - RISE))
    } else {
        0.0
    }
}

/// The chime as interleaved stereo samples.
pub fn samples() -> Vec<f32> {
    let length = ((GAP + NOTE_SECONDS) * RATE as f32) as usize;
    (0..length)
        .flat_map(|i| {
            let t = i as f32 / RATE as f32;
            let v: f32 = NOTES
                .iter()
                .enumerate()
                .map(|(n, hz)| {
                    let at = t - n as f32 * GAP;
                    envelope(at) * (TAU * hz * at.max(0.0)).sin()
                })
                .sum();
            [v, v]
        })
        .collect()
}

/// Plays the chime on a worker and lets go of the device when it is done.
pub fn play() {
    let _ = rune::task::spawn("musify-chime", || {
        let spec = AudioOutputSpec::new(SampleFormat::F32, RATE, 2)
            .app_name("Musify")
            .stream_name("Hẹn giờ tập trung");
        let Ok(output) = AudioOutput::open(spec) else {
            return;
        };
        let samples = samples();
        if output.push_f32(&samples).is_err() {
            return;
        }
        output.play();
        output.finish();
        // The notes last under two seconds; give it three before letting go regardless.
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(100));
            if matches!(output.state(), rune_media::AudioOutputState::Ended) {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_notes_a_fifth_apart_that_fade_and_end_in_silence() {
        let all = samples();
        assert_eq!(all.len() % 2, 0);
        let frames = all.len() / 2;
        assert_eq!(frames, ((0.22 + 1.3) * 44_100.0) as usize);
        let peak = all.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        // Quiet: 0.08 for one note, a little over for the second on top of the first.
        assert!((0.07..0.17).contains(&peak), "{peak}");
        // The tail is nearly silent, and the very end is.
        let tail = &all[all.len() - 2 * 2000..];
        assert!(tail.iter().all(|s| s.abs() < 0.001));
        assert_eq!(all[all.len() - 1], 0.0);
        // Left and right are the same.
        assert!(all.as_chunks::<2>().0.iter().all(|f| f[0] == f[1]));
    }

    #[test]
    fn the_second_note_comes_in_after_the_gap() {
        let envelope_at = |t: f32| envelope(t);
        assert_eq!(envelope_at(-0.1), 0.0);
        assert!(envelope_at(0.01) > 0.0 && envelope_at(0.01) < PEAK);
        assert!((envelope_at(RISE) - PEAK).abs() < 1e-6);
        // Falls to a thousandth of its peak by the end.
        assert!(envelope_at(FADE_END - 0.001) < PEAK * 0.002);
        assert_eq!(envelope_at(1.25), 0.0);
        // Before the second note starts, only the first is heard.
        let all = samples();
        let first_peak = all[..(0.2 * 44_100.0) as usize * 2]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(first_peak <= PEAK + 1e-6);
    }
}
