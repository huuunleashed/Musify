//! The story's motion as plain functions of time (`Slides.tsx`, `conclude.css`): the figures
//! that count up when their page comes to the front, the bars that grow, the lights behind the
//! deck that change colour, and where a card sits for its distance from the front. The page
//! draws these each frame while something moves, so a picture at a given time is exact.

use std::f32::consts::PI;

/// `cubic-bezier(x1, y1, x2, y2)` at time fraction `x`, as CSS solves it.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let at = |a: f32, b: f32, t: f32| {
        3.0 * a * (1.0 - t).powi(2) * t + 3.0 * b * (1.0 - t) * t * t + t.powi(3)
    };
    // Bisection: the curve's x is monotonic for the CSS curves used here.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

/// `--ease-out-soft`, which the bars and the lights ride.
pub fn ease_out_soft(x: f32) -> f32 {
    bezier(0.22, 1.0, 0.36, 1.0, x)
}

/// How long a figure counts up to `value` (`CountUp`): longer for larger figures, never past
/// 2.2 s.
pub fn count_seconds(value: u64) -> f32 {
    (0.8 + ((value + 1) as f32).log10() * 0.35).min(2.2)
}

/// The figure shown `t` seconds after its page came to the front (`CountUp`'s `[0.16, 1, 0.3, 1]`
/// ease). `f32::INFINITY` is "done": a page seen before, or motion reduced.
pub fn counted(value: u64, t: f32) -> u64 {
    if !t.is_finite() || t >= count_seconds(value) {
        return value;
    }
    let k = bezier(0.16, 1.0, 0.3, 1.0, (t / count_seconds(value)).max(0.0));
    (value as f32 * k).round() as u64
}

/// A bar's growth (`.conclude-rise`, `.conclude-grow`): `duration` seconds on the soft ease, each
/// bar `step` seconds after the one before, 0 to 1.
pub fn grown(t: f32, index: usize, step: f32, duration: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    ease_out_soft(((t - index as f32 * step) / duration).clamp(0.0, 1.0))
}

/// `.conclude-rise`: a column, 900 ms, 25 ms apart.
pub fn rise(t: f32, index: usize) -> f32 {
    grown(t, index, 0.025, 0.9)
}

/// `.conclude-grow`: a bar, 1000 ms, 80 ms apart.
pub fn grow(t: f32, index: usize) -> f32 {
    grown(t, index, 0.08, 1.0)
}

/// The last thing to settle on any page: a count-up's cap, or the last of twelve columns.
pub const SETTLES_BY: f32 = 2.6;

/// How long the lights take to turn to a page's colours (`--c1` and `--c2` transition).
pub const LIGHTS_SECONDS: f32 = 1.4;

/// Where a card sits for its place `offset` from the front (`placement`): how far across
/// (in card widths), how much smaller it looks for being set back, and how far it turns (radians;
/// the web's `rotateY`, a step of 42° capped at 58°).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub across: f32,
    pub scale: f32,
    pub turn: f32,
}

/// The web's card sits `translateZ(-260px)` per step behind the front, seen from 1800 px.
const DEPTH: f32 = 260.0;
const EYE: f32 = 1800.0;

pub fn place(offset: f32, reduced: bool) -> Place {
    let away = offset.abs();
    if reduced {
        return Place {
            across: offset * 1.04,
            scale: 1.0,
            turn: 0.0,
        };
    }
    let side = offset.signum();
    let turn = (-offset * 42.0).clamp(-58.0, 58.0);
    Place {
        across: offset * 0.8 + side * away.min(1.0) * 0.12,
        scale: EYE / (EYE + away * DEPTH),
        turn: turn * PI / 180.0,
    }
}

/// The wheel turns pages: one flick, one page (`WHEEL_STEP`, `WHEEL_REST_MS`).
pub const WHEEL_STEP: f32 = 60.0;
pub const WHEEL_REST: f64 = 0.65;
/// How far a drag must go, in points, or how fast (points per millisecond), to turn a page.
pub const SWIPE_PX: f32 = 56.0;
pub const SWIPE_SPEED: f32 = 0.5;

/// What the wheel has added up to, and until when the rest of a flick is ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    travel: f32,
    rest_until: f64,
}

impl Wheel {
    /// Takes one wheel event of `delta` points (positive: forward) at time `now`; the step to
    /// turn by, if this event completes one.
    pub fn turn(&mut self, delta: f32, now: f64) -> Option<i32> {
        if now < self.rest_until {
            // The tail of a flick keeps it resting.
            self.rest_until = now + 0.12;
            return None;
        }
        self.travel += delta;
        if self.travel.abs() >= WHEEL_STEP {
            let step = self.travel.signum() as i32;
            self.travel = 0.0;
            self.rest_until = now + WHEEL_REST;
            return Some(step);
        }
        None
    }
}

/// Whether a drag of `dx` points that took `millis` turns the page.
pub fn swipes(dx: f32, millis: f32) -> bool {
    dx.abs() > SWIPE_PX || dx.abs() / millis.max(1.0) > SWIPE_SPEED
}

/// Two colours mixed, `k` of the way from `a` to `b`, per channel.
pub fn mix(a: [f32; 4], b: [f32; 4], k: f32) -> [f32; 4] {
    let k = k.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_start_at_zero_and_end_at_one_without_going_back() {
        let mut last = 0.0;
        for step in 0..=20 {
            let v = ease_out_soft(step as f32 / 20.0);
            assert!(v >= last - 1e-4, "{step}: {v} < {last}");
            last = v;
        }
        assert_eq!((ease_out_soft(0.0), ease_out_soft(1.0)), (0.0, 1.0));
        // Soft out: most of the way there early.
        assert!(ease_out_soft(0.3) > 0.7);
    }

    #[test]
    fn a_figure_counts_up_and_holds() {
        assert_eq!(counted(1000, 0.0), 0);
        let half = counted(1000, count_seconds(1000) / 2.0);
        assert!(half > 500 && half < 1000, "{half}");
        assert_eq!(counted(1000, count_seconds(1000)), 1000);
        assert_eq!(counted(1000, f32::INFINITY), 1000);
        // Larger figures take longer, within a cap.
        assert!(count_seconds(10) < count_seconds(100_000));
        assert_eq!(count_seconds(u64::MAX / 2), 2.2);
    }

    #[test]
    fn bars_wait_their_turn() {
        assert_eq!(rise(0.0, 0), 0.0);
        assert_eq!(rise(0.0, 5), 0.0);
        assert!(rise(0.5, 0) > rise(0.5, 11));
        assert_eq!(rise(1.2, 0), 1.0);
        // Twelve columns are done well inside the settling time.
        assert_eq!(rise(SETTLES_BY, 11), 1.0);
        assert_eq!(grow(SETTLES_BY, 4), 1.0);
        assert_eq!(grow(f32::INFINITY, 4), 1.0);
    }

    #[test]
    fn a_card_beside_the_front_sits_across_set_back_and_turned() {
        let front = place(0.0, false);
        assert_eq!((front.across, front.scale, front.turn), (0.0, 1.0, 0.0));
        let right = place(1.0, false);
        let left = place(-1.0, false);
        assert!((right.across - 0.92).abs() < 1e-6);
        assert!((left.across + 0.92).abs() < 1e-6);
        assert!(right.scale < 1.0 && (right.scale - left.scale).abs() < 1e-6);
        assert!((right.turn + 42.0_f32.to_radians()).abs() < 1e-6);
        assert!((left.turn - 42.0_f32.to_radians()).abs() < 1e-6);
        // Further out the turn stops at 58 degrees.
        assert!((place(2.0, false).turn + 58.0_f32.to_radians()).abs() < 1e-6);
        // Reduced motion: flat, a little apart.
        assert_eq!(place(1.0, true).turn, 0.0);
    }

    #[test]
    fn one_flick_of_the_wheel_turns_one_page() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.turn(30.0, 0.0), None);
        assert_eq!(wheel.turn(40.0, 0.01), Some(1));
        // The rest of the flick is ignored, and each tail of it keeps the rest going.
        assert_eq!(wheel.turn(80.0, 0.3), None);
        assert_eq!(wheel.turn(80.0, 0.4), None);
        assert_eq!(wheel.turn(80.0, 0.5), None);
        // Once it is quiet for a while the next flick counts, the other way.
        assert_eq!(wheel.turn(-70.0, 1.2), Some(-1));
    }

    #[test]
    fn a_swipe_turns_when_far_or_fast() {
        assert!(swipes(80.0, 400.0));
        assert!(swipes(-30.0, 40.0));
        assert!(!swipes(30.0, 400.0));
    }

    #[test]
    fn colours_mix_from_one_to_the_other() {
        let a = [0.0, 0.0, 0.0, 0.0];
        let b = [1.0, 0.5, 0.25, 1.0];
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), [0.5, 0.25, 0.125, 0.5]);
    }
}
