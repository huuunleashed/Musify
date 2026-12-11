//! Timing for the breathing guide and the focus timer
//! (`apps/web/src/features/relax/rhythm.ts`). Pure.

use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreathPattern {
    Calm,
    Box,
    Sleep,
}

impl BreathPattern {
    pub fn from_key(key: &str) -> BreathPattern {
        match key {
            "box" => BreathPattern::Box,
            "sleep" => BreathPattern::Sleep,
            _ => BreathPattern::Calm,
        }
    }

    pub fn steps(self) -> &'static [BreathStep] {
        const CALM: [BreathStep; 2] = [
            BreathStep::new("Hít vào", 4, true),
            BreathStep::new("Thở ra", 6, false),
        ];
        const BOX: [BreathStep; 4] = [
            BreathStep::new("Hít vào", 4, true),
            BreathStep::new("Giữ", 4, true),
            BreathStep::new("Thở ra", 4, false),
            BreathStep::new("Giữ", 4, false),
        ];
        const SLEEP: [BreathStep; 3] = [
            BreathStep::new("Hít vào", 4, true),
            BreathStep::new("Giữ", 7, true),
            BreathStep::new("Thở ra", 8, false),
        ];
        match self {
            BreathPattern::Calm => &CALM,
            BreathPattern::Box => &BOX,
            BreathPattern::Sleep => &SLEEP,
        }
    }

    /// "4–6", "4–4–4–4", "4–7–8": what the button says its pace is.
    pub fn pace(self) -> String {
        let seconds: Vec<String> = self.steps().iter().map(|s| s.seconds.to_string()).collect();
        seconds.join("–")
    }

    /// Seconds in one round of breathing.
    pub fn cycle_seconds(self) -> u32 {
        self.steps().iter().map(|s| s.seconds).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreathStep {
    pub label: &'static str,
    pub seconds: u32,
    /// Whether the circle is full at the end of the step; small otherwise.
    pub full: bool,
}

impl BreathStep {
    const fn new(label: &'static str, seconds: u32, full: bool) -> Self {
        Self {
            label,
            seconds,
            full,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreathMoment {
    pub label: &'static str,
    /// Whole seconds left in this step, counting down to 1.
    pub left: u32,
    /// How full the circle is now, 0–1, eased.
    pub fill: f64,
}

fn ease(t: f64) -> f64 {
    0.5 - (PI * t).cos() / 2.0
}

pub fn breath_at(pattern: BreathPattern, elapsed_ms: f64) -> BreathMoment {
    let steps = pattern.steps();
    let cycle = f64::from(pattern.cycle_seconds()) * 1000.0;
    let mut into = ((elapsed_ms % cycle) + cycle) % cycle;
    let level = |full: bool| if full { 1.0 } else { 0.0 };
    let mut from = steps.last().map_or(0.0, |s| level(s.full));
    for step in steps {
        let length = f64::from(step.seconds) * 1000.0;
        if into < length {
            let progress = into / length;
            return BreathMoment {
                label: step.label,
                left: (((length - into) / 1000.0).ceil() as u32).max(1),
                fill: from + (level(step.full) - from) * ease(progress),
            };
        }
        into -= length;
        from = level(step.full);
    }
    BreathMoment {
        label: steps.first().map_or("", |s| s.label),
        left: 1,
        fill: 0.0,
    }
}

/// Milliseconds until what the guide says changes (its count or its word) from `elapsed_ms` in.
pub fn until_next_second(pattern: BreathPattern, elapsed_ms: f64) -> f64 {
    let cycle = f64::from(pattern.cycle_seconds()) * 1000.0;
    let into = ((elapsed_ms % cycle) + cycle) % cycle;
    // Steps are whole seconds long, so the count turns over on whole seconds of the round.
    1000.0 - into % 1000.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusPhase {
    Work,
    Rest,
}

/// A focus timer: when the running phase ends (milliseconds on whatever clock the caller keeps,
/// `None` while paused), and how long is left while it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusState {
    pub phase: FocusPhase,
    pub ends_at: Option<i64>,
    pub left: i64,
    /// Work phases finished.
    pub done: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lengths {
    pub work: i64,
    pub rest: i64,
}

impl Lengths {
    pub fn of(self, phase: FocusPhase) -> i64 {
        match phase {
            FocusPhase::Work => self.work,
            FocusPhase::Rest => self.rest,
        }
    }
}

/// "25", "50", "15": minutes of work, and the rest that goes with them.
pub fn focus_lengths(choice: &str) -> Lengths {
    let work: i64 = choice.parse().ok().filter(|n| *n > 0).unwrap_or(25);
    let rest = if work >= 50 {
        10
    } else if work <= 15 {
        3
    } else {
        5
    };
    Lengths {
        work: work * 60_000,
        rest: rest * 60_000,
    }
}

pub fn fresh_focus(lengths: Lengths) -> FocusState {
    FocusState {
        phase: FocusPhase::Work,
        ends_at: None,
        left: lengths.work,
        done: 0,
    }
}

pub fn remaining(state: &FocusState, now: i64) -> i64 {
    match state.ends_at {
        None => state.left,
        Some(end) => (end - now).max(0),
    }
}

pub fn start_focus(state: FocusState, now: i64) -> FocusState {
    match state.ends_at {
        None => FocusState {
            ends_at: Some(now + state.left),
            ..state
        },
        Some(_) => state,
    }
}

pub fn pause_focus(state: FocusState, now: i64) -> FocusState {
    match state.ends_at {
        None => state,
        Some(_) => FocusState {
            ends_at: None,
            left: remaining(&state, now),
            ..state
        },
    }
}

/// The next phase, starting at once if this one was running.
pub fn skip_focus(state: FocusState, lengths: Lengths, now: i64) -> FocusState {
    let phase = match state.phase {
        FocusPhase::Work => FocusPhase::Rest,
        FocusPhase::Rest => FocusPhase::Work,
    };
    let left = lengths.of(phase);
    FocusState {
        phase,
        left,
        ends_at: state.ends_at.map(|_| now + left),
        done: state.done + u32::from(state.phase == FocusPhase::Work),
    }
}

/// Moves on when the running phase has ended; the same state otherwise.
pub fn tick_focus(state: FocusState, lengths: Lengths, now: i64) -> FocusState {
    let Some(end) = state.ends_at else {
        return state;
    };
    if now < end {
        return state;
    }
    let next = skip_focus(state, lengths, end);
    // Asleep through several phases (a closed laptop): land in the right one.
    match next.ends_at {
        Some(at) if at <= now => tick_focus(next, lengths, now),
        _ => next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leads_each_breath_full_at_the_top_and_small_at_the_bottom() {
        let first = breath_at(BreathPattern::Calm, 0.0);
        assert_eq!((first.label, first.left), ("Hít vào", 4));
        assert!(first.fill.abs() < 1e-9);
        let top = breath_at(BreathPattern::Calm, 4000.0);
        assert_eq!((top.label, top.left), ("Thở ra", 6));
        assert!((top.fill - 1.0).abs() < 1e-9);
        assert!((breath_at(BreathPattern::Calm, 2000.0).fill - 0.5).abs() < 1e-9);
        let held = breath_at(BreathPattern::Box, 5000.0);
        assert_eq!(held.label, "Giữ");
        assert!((held.fill - 1.0).abs() < 1e-9);
        let again = breath_at(BreathPattern::Sleep, 19_000.0);
        assert_eq!(again.label, "Hít vào");
        assert!(again.fill.abs() < 1e-9);
    }

    #[test]
    fn counts_the_seconds_down_to_one_and_wraps_round() {
        assert_eq!(breath_at(BreathPattern::Calm, 3999.0).left, 1);
        assert_eq!(breath_at(BreathPattern::Calm, 4001.0).left, 6);
        assert_eq!(breath_at(BreathPattern::Calm, 10_000.0).label, "Hít vào");
        // Before the start, as a clock a step behind would see it.
        assert_eq!(breath_at(BreathPattern::Calm, -1000.0).label, "Thở ra");
    }

    #[test]
    fn says_how_long_until_the_count_turns_over() {
        assert_eq!(until_next_second(BreathPattern::Calm, 0.0), 1000.0);
        assert_eq!(until_next_second(BreathPattern::Calm, 250.0), 750.0);
        assert_eq!(until_next_second(BreathPattern::Calm, 10_250.0), 750.0);
        // The count and the word really do change there.
        let wait = until_next_second(BreathPattern::Sleep, 3_600.0);
        let before = breath_at(BreathPattern::Sleep, 3_600.0 + wait - 1.0);
        let after = breath_at(BreathPattern::Sleep, 3_600.0 + wait + 1.0);
        assert_ne!((before.label, before.left), (after.label, after.left));
    }

    #[test]
    fn the_pace_reads_as_the_web_labels_it() {
        assert_eq!(BreathPattern::Calm.pace(), "4–6");
        assert_eq!(BreathPattern::Box.pace(), "4–4–4–4");
        assert_eq!(BreathPattern::Sleep.pace(), "4–7–8");
        assert_eq!(BreathPattern::from_key("sleep"), BreathPattern::Sleep);
        assert_eq!(BreathPattern::from_key("anything"), BreathPattern::Calm);
    }

    #[test]
    fn runs_pauses_and_moves_between_work_and_rest() {
        let lengths = focus_lengths("25");
        assert_eq!(
            lengths,
            Lengths {
                work: 25 * 60_000,
                rest: 5 * 60_000
            }
        );
        let mut state = start_focus(fresh_focus(lengths), 0);
        assert_eq!(remaining(&state, 60_000), 24 * 60_000);
        state = pause_focus(state, 60_000);
        assert_eq!(remaining(&state, 999_999), 24 * 60_000);
        state = start_focus(state, 100_000);
        state = tick_focus(state, lengths, 100_000 + 24 * 60_000);
        assert_eq!((state.phase, state.done), (FocusPhase::Rest, 1));
        assert_eq!(remaining(&state, 100_000 + 24 * 60_000), 5 * 60_000);
        // Asleep for an hour: lands in the right phase, counting what passed.
        let later = tick_focus(state, lengths, 100_000 + 84 * 60_000);
        assert_eq!((later.phase, later.done), (FocusPhase::Rest, 3));
    }

    #[test]
    fn the_rest_that_goes_with_each_length() {
        assert_eq!(focus_lengths("50").rest, 10 * 60_000);
        assert_eq!(focus_lengths("15").rest, 3 * 60_000);
        assert_eq!(focus_lengths("nonsense").work, 25 * 60_000);
    }

    #[test]
    fn a_paused_timer_is_not_moved_on_and_skipping_keeps_it_paused() {
        let lengths = focus_lengths("25");
        let paused = fresh_focus(lengths);
        assert_eq!(tick_focus(paused, lengths, 10_000_000), paused);
        let skipped = skip_focus(paused, lengths, 5);
        assert_eq!(
            (skipped.phase, skipped.ends_at, skipped.done),
            (FocusPhase::Rest, None, 1)
        );
        // Skipping back out of a rest does not count a session.
        assert_eq!(skip_focus(skipped, lengths, 5).done, 1);
    }
}
