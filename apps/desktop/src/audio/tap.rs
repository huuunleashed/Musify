//! A listening post on the way to the device: the frames the render callback hands out, mixed to
//! one channel and kept for a third of a second, so the spectrum analyser can read the stretch
//! the speakers are playing (`spectrum.rs`) without ever holding the callback up.
//!
//! The callback is the only writer and the window the only reader, so no lock is needed: every
//! sample is an atomic word, and one counter says how far the writer has got. The callback
//! never waits and allocates nothing; a reader that is overtaken (the writer lapped the part it
//! was reading) says so and tries again next frame.
//!
//! Frames are numbered as the output numbers them (`AudioRenderInfo::frame_index`, which counts
//! from the output's open or last flush and rolls back to what was heard on a pause), the same
//! count `AudioPosition::heard_frames` gives. Reading "up to what was heard" is therefore
//! reading what the listener hears now, the device's own latency left out; after a pause the
//! callback writes the same frames over again, in the same places.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Frames kept: a power of two, about 340 ms at 48 kHz. The device buffers 50 ms, so what is
/// being heard is always well inside.
pub const KEPT: usize = 1 << 14;

pub struct Tap {
    /// Mono samples as `f32` bits, frame `n` in slot `n % KEPT`.
    slots: Box<[AtomicU32]>,
    /// One past the newest frame written.
    end: AtomicU64,
}

impl Default for Tap {
    fn default() -> Self {
        Self {
            slots: (0..KEPT).map(|_| AtomicU32::new(0)).collect(),
            end: AtomicU64::new(0),
        }
    }
}

impl Tap {
    /// From the render callback: `interleaved` holds the frames that start at output frame
    /// `index`, `channels` samples each. Never blocks or allocates.
    pub fn write(&self, index: u64, interleaved: &[f32], channels: usize) {
        let channels = channels.max(1);
        let share = 1.0 / channels as f32;
        let mut frame = index;
        for samples in interleaved.chunks_exact(channels) {
            let mono: f32 = samples.iter().sum::<f32>() * share;
            self.slots[(frame as usize) & (KEPT - 1)].store(mono.to_bits(), Ordering::Relaxed);
            frame += 1;
        }
        // Published last: a reader that sees the new end sees every sample before it.
        self.end.store(frame, Ordering::Release);
    }

    /// Fills `into` with the frames just before output frame `at` (the newest frame the writer
    /// has not got to is as far as it reads; what lies before the start of the stream is
    /// silence). False when the writer overtook the read, or `into` asks for more than is kept.
    pub fn read(&self, at: u64, into: &mut [f32]) -> bool {
        let len = into.len() as u64;
        if into.len() > KEPT / 2 {
            return false;
        }
        let end = self.end.load(Ordering::Acquire);
        let at = at.min(end);
        let first = at.saturating_sub(len);
        // The slots hold the last KEPT frames: anything older is gone.
        if end.saturating_sub(first) > KEPT as u64 {
            return false;
        }
        let lead = len - (at - first);
        for (i, sample) in into.iter_mut().enumerate() {
            *sample = if (i as u64) < lead {
                0.0
            } else {
                let frame = first + (i as u64 - lead);
                f32::from_bits(self.slots[(frame as usize) & (KEPT - 1)].load(Ordering::Relaxed))
            };
        }
        // Whether the writer got far enough ahead to have rewritten the oldest slot we read.
        self.end.load(Ordering::Acquire).saturating_sub(first) <= KEPT as u64
    }

    /// Frames the writer has got to, for tests and the debug log.
    #[cfg(test)]
    fn written(&self) -> u64 {
        self.end.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stereo frames whose left sample is the frame's number and right its negative double.
    fn frames(from: u64, count: u64) -> Vec<f32> {
        (from..from + count)
            .flat_map(|f| [f as f32, -(f as f32) * 2.0])
            .collect()
    }

    #[test]
    fn keeps_the_mono_mix_of_what_the_callback_wrote() {
        let tap = Tap::default();
        tap.write(0, &frames(0, 10), 2);
        let mut got = [9.0; 4];
        assert!(tap.read(10, &mut got));
        // (f - 2f) / 2 = -f / 2, for frames 6 to 9.
        assert_eq!(got, [-3.0, -3.5, -4.0, -4.5]);
        assert_eq!(tap.written(), 10);
    }

    #[test]
    fn reads_up_to_where_it_is_asked_and_no_further_than_was_written() {
        let tap = Tap::default();
        tap.write(0, &frames(0, 100), 2);
        let mut got = [0.0; 2];
        assert!(tap.read(50, &mut got));
        assert_eq!(got, [-24.0, -24.5]);
        // Asked past the end (the device ahead of what is known): the newest frames.
        assert!(tap.read(500, &mut got));
        assert_eq!(got, [-49.0, -49.5]);
    }

    #[test]
    fn before_the_stream_began_there_is_silence() {
        let tap = Tap::default();
        tap.write(0, &frames(0, 4), 2);
        let mut got = [7.0; 6];
        assert!(tap.read(4, &mut got));
        assert_eq!(got, [0.0, 0.0, -0.0, -0.5, -1.0, -1.5]);
        // Nothing written at all: all silence, still a valid read.
        let empty = Tap::default();
        assert!(empty.read(0, &mut got));
        assert!(got.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn a_rollback_writes_the_same_frames_over_in_the_same_places() {
        let tap = Tap::default();
        tap.write(0, &frames(0, 100), 2);
        // The output was paused at frame 60 and plays on: the callback is asked for 60 again.
        tap.write(60, &frames(60, 20), 2);
        assert_eq!(tap.written(), 80);
        let mut got = [0.0; 1];
        assert!(tap.read(80, &mut got));
        assert_eq!(got, [-39.5]);
    }

    #[test]
    fn the_oldest_frames_are_dropped_and_a_read_of_them_fails() {
        let tap = Tap::default();
        let mut next = 0;
        while next < KEPT as u64 * 2 {
            tap.write(next, &frames(next, 1000), 2);
            next += 1000;
        }
        let mut got = [0.0; 8];
        // The newest are fine.
        assert!(tap.read(next, &mut got));
        assert_eq!(got[7], -((next - 1) as f32) * 0.5);
        // What the writer has since lapped is refused rather than made up.
        assert!(!tap.read(next - KEPT as u64 - 100, &mut got));
        // And so is a window longer than the tap can promise.
        assert!(!tap.read(next, &mut vec![0.0; KEPT]));
    }

    #[test]
    fn a_reader_and_a_writer_on_two_threads_agree_on_what_a_frame_holds() {
        use std::sync::Arc;
        let tap = Arc::new(Tap::default());
        let writer = tap.clone();
        let thread = std::thread::spawn(move || {
            let mut next = 0u64;
            while next < 200_000 {
                writer.write(next, &frames(next, 480), 2);
                next += 480;
            }
        });
        let mut got = vec![0.0f32; 512];
        let mut checked = 0;
        while !thread.is_finished() || checked == 0 {
            let at = tap.written();
            if tap.read(at, &mut got) && at >= 512 {
                // A frame's sample is its own number, so the window runs in steps of one half.
                for pair in got.windows(2) {
                    assert_eq!(pair[1] - pair[0], -0.5);
                }
                checked += 1;
            }
        }
        thread.join().expect("the writer finishes");
        assert!(checked > 0);
    }
}
