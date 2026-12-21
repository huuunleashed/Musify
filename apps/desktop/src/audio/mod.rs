//! Playback's own audio path, so the music can go through the equalizer: the server's M4A read
//! fragment by fragment (`mp4`), AAC decoded in pure Rust (`aac`), held a few seconds ahead
//! (`ring`), filtered (`filter`) and played through Rune's `AudioOutput` (`engine`), with a tap
//! on what goes out (`tap`) that the spectrum analyser reads (`spectrum`). Rune's
//! media `Player` decodes and plays inside Rune, where no sample can be reached. A track kept
//! on this computer (`downloads`) is read from its file (`local`) in place of the server.

pub mod aac;
mod ahead;
mod device;
pub mod engine;
pub mod filter;
pub mod local;
pub mod mp4;
pub mod ring;
pub mod spectrum;
#[cfg(test)]
mod stall_tests;
pub mod tap;

pub use engine::{Engine, Failure, Input};
pub use filter::Mix;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equalizer::{self, response_at};

    /// The power at `frequency` summed over Hann-windowed blocks of the left channel
    /// (Goertzel), so two renders of the same music can be compared band by band.
    fn power_at(samples: &[f32], rate: u32, frequency: f64) -> f64 {
        const N: usize = 8192;
        let w = std::f64::consts::TAU * frequency / f64::from(rate);
        let coeff = 2.0 * w.cos();
        let left: Vec<f64> = samples.chunks(2).map(|f| f64::from(f[0])).collect();
        left.as_chunks::<N>()
            .0
            .iter()
            .map(|block| {
                let (mut s1, mut s2) = (0.0, 0.0);
                for (n, x) in block.iter().enumerate() {
                    let hann = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / N as f64).cos();
                    let s = x * hann + coeff * s1 - s2;
                    s2 = s1;
                    s1 = s;
                }
                s1 * s1 + s2 * s2 - coeff * s1 * s2
            })
            .sum()
    }

    /// A real track from the server's cache through the demuxer, the decoder and the filters:
    /// `MUSIFY_CHECK_M4A=<file> cargo test -- --ignored --nocapture real_music`. At each band
    /// centre the equalized render's power over the flat one's is the curve's gain.
    #[test]
    #[ignore = "needs a track from the server's audio cache"]
    fn real_music_goes_through_the_equalizer() {
        let Ok(path) = std::env::var("MUSIFY_CHECK_M4A") else {
            return;
        };
        let bytes = std::fs::read(&path).expect("the track");
        let started = std::time::Instant::now();
        let (rate, flat) = engine::render_file(bytes.clone(), &Mix::default()).expect("decodes");
        let decoded_in = started.elapsed();
        let seconds = flat.len() as f64 / 2.0 / f64::from(rate);
        println!("decoded {seconds:.1} s of music at {rate} Hz in {decoded_in:?}");
        let peak = flat.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1 && peak <= 1.5, "the music is there: peak {peak}");

        for preset in ["rock", "vocal", "bass"] {
            let p = equalizer::PRESETS
                .iter()
                .find(|p| p.id == preset)
                .expect("a preset");
            let mix = Mix {
                gains: p.gains,
                preamp_db: equalizer::headroom_for(&p.gains),
                ..Mix::default()
            };
            let (_, shaped) = engine::render_file(bytes.clone(), &mix).expect("decodes");
            let preamp = equalizer::safe_preamp(&p.gains, mix.preamp_db, f64::from(rate));
            let mut worst: f64 = 0.0;
            for f in equalizer::BANDS.iter().filter(|f| **f < 16_000.0) {
                let heard =
                    10.0 * (power_at(&shaped, rate, *f) / power_at(&flat, rate, *f)).log10();
                let drawn = response_at(*f, &p.gains, preamp, f64::from(rate));
                println!("{preset}: {f:>6} Hz heard {heard:+6.2} dB, curve {drawn:+6.2} dB");
                worst = worst.max((heard - drawn).abs());
            }
            let top = shaped.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            println!("{preset}: largest miss {worst:.3} dB, peak {top:.3} (flat {peak:.3})");
            assert!(worst < 0.5, "{preset} misses its curve by {worst} dB");
        }
    }

    /// Real unfragmented MP4s (the 360p video file's shape) through the demuxer's table and the
    /// decoder: `MUSIFY_CHECK_MP4=<file>;<file> cargo test -- --ignored --nocapture real_video`.
    #[test]
    #[ignore = "needs unfragmented MP4 files"]
    fn real_video_files_give_their_whole_audio() {
        let Ok(paths) = std::env::var("MUSIFY_CHECK_MP4") else {
            return;
        };
        for path in paths.split(';').filter(|p| !p.is_empty()) {
            let bytes = std::fs::read(path).expect("the file");
            let mut d = mp4::Demuxer::open(bytes.clone()).expect("opens");
            let length = d.duration().expect("the table's length");
            let (rate, pcm) = engine::render_file(bytes, &Mix::default()).expect("decodes");
            let seconds = pcm.len() as f64 / 2.0 / f64::from(rate);
            let peak = pcm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            println!("{path}: {length:.2} s in the table, {seconds:.2} s decoded, peak {peak:.2}");
            assert!((seconds - length).abs() < 0.05, "{seconds} s of {length}");
            assert!(peak > 0.1, "the music is there: peak {peak}");
            let landed = d.seek(100.0).expect("seeks") as f64 / f64::from(d.track().timescale);
            assert!(
                (99.9..=100.0).contains(&landed),
                "a seek to 100 s lands at {landed}"
            );
        }
    }

    #[test]
    fn frames_that_are_not_aac_do_not_bring_the_decoder_down() {
        // The test fragments hold made-up bytes: whatever the decoder makes of them, it answers.
        let file = mp4::tests::file(2, true);
        let _ = engine::render_file(file, &Mix::default());
    }
}
