//! Decoded music waiting for the device: interleaved samples numbered by their frame in the
//! track, so the device's position maps to a place in the track exactly.
//!
//! The decoder pushes frames in order; the device's render callback asks for frames by the
//! output's frame index (`AudioRenderInfo::frame_index`), which counts from `base`, the frame a
//! seek landed on. Rune rolls that index back to what was heard when playback pauses, so the
//! ring keeps a little of what it has handed out. A seek starts a new `epoch`: anything the
//! decoder made for an older one is refused.

/// Frames kept behind the newest one handed out, for Rune's rollback on pause.
pub fn keep_frames(rate: u32) -> usize {
    rate as usize / 2
}

#[derive(Debug, Default)]
pub struct Ring {
    channels: usize,
    capacity: usize,
    data: Vec<f32>,
    keep: usize,
    epoch: u64,
    base: u64,
    /// The oldest frame still held, one past the newest, one past the newest handed out, and
    /// one past the newest that has been through the filters.
    start: u64,
    end: u64,
    read: u64,
    processed: u64,
    done: bool,
    fresh: bool,
}

impl Ring {
    pub fn new(channels: usize, capacity: usize, keep: usize) -> Self {
        let channels = channels.max(1);
        let capacity = capacity.max(keep + 1);
        Self {
            channels,
            capacity,
            data: vec![0.0; capacity * channels],
            keep,
            ..Self::default()
        }
    }

    /// Starts again at `base` (a seek): everything held is dropped. Returns the new epoch.
    pub fn reset(&mut self, base: u64) -> u64 {
        self.epoch += 1;
        self.base = base;
        self.start = base;
        self.end = base;
        self.read = base;
        self.processed = base;
        self.done = false;
        self.fresh = true;
        self.epoch
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The track frame the output's frame 0 stands for.
    pub fn base(&self) -> u64 {
        self.base
    }

    /// One past the newest frame held: where the decoder goes on.
    pub fn end(&self) -> u64 {
        self.end
    }

    /// Whether anything has been handed out since the last seek.
    pub fn heard(&self) -> bool {
        self.read > self.base
    }

    /// Frames held that the device has not asked for yet.
    pub fn ahead(&self) -> u64 {
        self.end.saturating_sub(self.read)
    }

    /// Frames the decoder can push now without dropping anything still needed.
    pub fn room(&self) -> usize {
        let floor = self.start.max(self.read.saturating_sub(self.keep as u64));
        self.capacity
            .saturating_sub(self.end.saturating_sub(floor) as usize)
    }

    /// Whether the decoder has pushed this epoch's last frame.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// The last frame has been handed to the device.
    pub fn exhausted(&self) -> bool {
        self.done && self.read >= self.end
    }

    /// Nothing has been handed out since the last reset (the filters should start clean).
    pub fn take_fresh(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }

    pub fn finish(&mut self, epoch: u64) {
        if epoch == self.epoch {
            self.done = true;
        }
    }

    /// Adds frames starting at track frame `at`. Frames before `base` are dropped (a seek lands
    /// inside a fragment), frames already held are skipped, and a gap is filled with silence so
    /// the numbering stays true. Returns the frames of `samples` taken; fewer when there is no
    /// room, and none for an old epoch.
    pub fn push(&mut self, epoch: u64, at: u64, samples: &[f32]) -> usize {
        let ch = self.channels;
        let frames = samples.len() / ch;
        if epoch != self.epoch || self.done || frames == 0 {
            return 0;
        }
        let first = at.max(self.end);
        let skip = (first - at) as usize;
        if skip >= frames {
            return frames;
        }
        // Silence for a gap, as far as there is room.
        while self.end < first {
            if self.room() == 0 {
                return 0;
            }
            self.write_frame(None);
        }
        let mut taken = skip;
        while taken < frames && self.room() > 0 {
            let run = (frames - taken).min(self.room());
            for f in taken..taken + run {
                self.write_frame(Some(&samples[f * ch..(f + 1) * ch]));
            }
            taken += run;
        }
        taken
    }

    fn write_frame(&mut self, frame: Option<&[f32]>) {
        let ch = self.channels;
        let i = (self.end % self.capacity as u64) as usize * ch;
        match frame {
            Some(f) => self.data[i..i + ch].copy_from_slice(f),
            None => self.data[i..i + ch].fill(0.0),
        }
        self.end += 1;
        let held = self.end - self.start;
        if held > self.capacity as u64 {
            self.start = self.end - self.capacity as u64;
        }
    }

    /// The device asks for frames from its frame `index`: copies what is held into `dst`, after
    /// running frames that have not been through `process` yet through it (in place, so a
    /// rollback replays exactly what was heard). Frames rolled back past what is kept come out
    /// as silence. Returns the frames written.
    pub fn render(
        &mut self,
        index: u64,
        dst: &mut [f32],
        process: &mut dyn FnMut(&mut [f32]),
    ) -> usize {
        let ch = self.channels;
        let want = (dst.len() / ch) as u64;
        let at = self.base + index;
        let mut written = 0u64;
        if at < self.start {
            let lost = (self.start - at).min(want);
            dst[..lost as usize * ch].fill(0.0);
            written = lost;
        }
        let from = at + written;
        let n = want
            .saturating_sub(written)
            .min(self.end.saturating_sub(from));
        if n == 0 {
            if written > 0 {
                self.read = self.read.max(at + written);
            }
            return written as usize;
        }
        let to = from + n;
        if to > self.processed {
            let p0 = self.processed.max(from);
            self.each_run(p0, to, &mut |run| process(run));
            self.processed = to;
        }
        let mut out = written as usize * ch;
        self.each_run(from, to, &mut |run| {
            dst[out..out + run.len()].copy_from_slice(run);
            out += run.len();
        });
        self.read = self.read.max(to);
        (written + n) as usize
    }

    /// Calls `f` on the samples of frames `[from, to)`, in one or two runs around the end.
    fn each_run(&mut self, from: u64, to: u64, f: &mut dyn FnMut(&mut [f32])) {
        let ch = self.channels;
        let cap = self.capacity as u64;
        let mut at = from;
        while at < to {
            let i = (at % cap) as usize;
            let run = ((to - at) as usize).min(self.capacity - i);
            f(&mut self.data[i * ch..(i + run) * ch]);
            at += run as u64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stereo frames whose samples are their own frame numbers (left) and minus them (right).
    fn frames(from: u64, count: u64) -> Vec<f32> {
        (from..from + count)
            .flat_map(|f| [f as f32, -(f as f32)])
            .collect()
    }

    fn render(ring: &mut Ring, index: u64, count: usize) -> (usize, Vec<f32>) {
        let mut out = vec![9.0; count * 2];
        let n = ring.render(index, &mut out, &mut |_| {});
        (n, out)
    }

    #[test]
    fn hands_out_frames_by_the_output_index_from_the_base() {
        let mut ring = Ring::new(2, 100, 10);
        let e = ring.reset(1000);
        assert_eq!(ring.push(e, 1000, &frames(1000, 50)), 50);
        let (n, out) = render(&mut ring, 5, 4);
        assert_eq!(n, 4);
        assert_eq!(&out[..4], &[1005.0, -1005.0, 1006.0, -1006.0]);
        assert_eq!(ring.ahead(), 41);
    }

    #[test]
    fn a_seek_inside_a_fragment_drops_what_comes_before_it() {
        let mut ring = Ring::new(2, 100, 10);
        let e = ring.reset(1030);
        // The decoder starts at the fragment's first frame, 1024.
        assert_eq!(ring.push(e, 1024, &frames(1024, 20)), 20);
        let (n, out) = render(&mut ring, 0, 2);
        assert_eq!((n, out[0]), (2, 1030.0));
    }

    #[test]
    fn refuses_what_was_decoded_for_an_older_seek() {
        let mut ring = Ring::new(2, 100, 10);
        let old = ring.reset(0);
        let new = ring.reset(500);
        assert_eq!(ring.push(old, 600, &frames(600, 10)), 0);
        assert_eq!(ring.ahead(), 0);
        assert_eq!(ring.push(new, 500, &frames(500, 10)), 10);
    }

    #[test]
    fn stops_taking_frames_when_full_and_frees_what_was_heard() {
        let mut ring = Ring::new(2, 100, 10);
        let e = ring.reset(0);
        assert_eq!(ring.push(e, 0, &frames(0, 150)), 100);
        assert_eq!(ring.room(), 0);
        render(&mut ring, 0, 60);
        // Ten of the sixty handed out are kept for a rollback.
        assert_eq!(ring.room(), 50);
        assert_eq!(ring.push(e, 100, &frames(100, 50)), 50);
        // A pause rolled the device back five frames: they are still there.
        let (n, out) = render(&mut ring, 55, 2);
        assert_eq!((n, out[0]), (2, 55.0));
    }

    #[test]
    fn a_rollback_replays_the_filtered_frames_without_filtering_them_twice() {
        let mut ring = Ring::new(2, 100, 20);
        let e = ring.reset(0);
        ring.push(e, 0, &frames(0, 40));
        let mut times = 0;
        let mut double = |s: &mut [f32]| {
            times += s.len() / 2;
            s.iter_mut().for_each(|x| *x *= 2.0);
        };
        let mut out = vec![0.0; 20];
        ring.render(0, &mut out, &mut double);
        ring.render(5, &mut out, &mut double);
        assert_eq!(out[0], 10.0);
        assert_eq!(times, 15);
    }

    #[test]
    fn wraps_around_its_storage() {
        let mut ring = Ring::new(2, 16, 2);
        let e = ring.reset(0);
        let mut next = 0;
        let mut heard = Vec::new();
        for _ in 0..20 {
            next += ring.push(e, next, &frames(next, 7)) as u64;
            let mut out = vec![0.0; 10];
            let index = heard.len() as u64;
            let n = ring.render(index, &mut out, &mut |_| {});
            heard.extend(out[..n * 2].chunks(2).map(|f| f[0]));
        }
        let expected: Vec<f32> = (0..heard.len()).map(|f| f as f32).collect();
        assert_eq!(heard, expected);
    }

    #[test]
    fn fills_a_gap_with_silence_and_skips_what_it_holds() {
        let mut ring = Ring::new(2, 100, 10);
        let e = ring.reset(0);
        ring.push(e, 0, &frames(0, 4));
        assert_eq!(ring.push(e, 2, &frames(2, 4)), 4);
        ring.push(e, 8, &frames(8, 2));
        let (n, out) = render(&mut ring, 0, 10);
        assert_eq!(n, 10);
        let left: Vec<f32> = out.chunks(2).map(|f| f[0]).collect();
        assert_eq!(left, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 0.0, 0.0, 8.0, 9.0]);
    }

    #[test]
    fn knows_when_the_last_frame_has_gone_out() {
        let mut ring = Ring::new(2, 100, 10);
        let e = ring.reset(0);
        ring.push(e, 0, &frames(0, 10));
        ring.finish(e);
        assert!(ring.is_done() && !ring.exhausted());
        assert_eq!(render(&mut ring, 0, 16).0, 10);
        assert!(ring.exhausted());
        assert_eq!(ring.push(e, 10, &frames(10, 5)), 0, "nothing after the end");
        ring.reset(0);
        assert!(!ring.is_done());
        assert!(ring.take_fresh() && !ring.take_fresh());
    }

    #[test]
    fn a_rollback_past_what_is_kept_plays_silence_rather_than_stopping() {
        let mut ring = Ring::new(2, 40, 4);
        let e = ring.reset(0);
        ring.push(e, 0, &frames(0, 40));
        render(&mut ring, 0, 30);
        ring.push(e, 40, &frames(40, 26));
        let (n, out) = render(&mut ring, 20, 10);
        assert_eq!(n, 10);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[2 * 6], 26.0);
    }
}
