/** Timing for the breathing guide and the focus timer. Pure. */

export type BreathPattern = 'calm' | 'box' | 'sleep';

interface BreathStep {
  label: string;
  seconds: number;
  /** Where the circle is at the end of the step: 1 full, 0 small. */
  to: 0 | 1;
}

export const BREATH_PATTERNS: Record<BreathPattern, readonly BreathStep[]> = {
  calm: [
    { label: 'Hít vào', seconds: 4, to: 1 },
    { label: 'Thở ra', seconds: 6, to: 0 },
  ],
  box: [
    { label: 'Hít vào', seconds: 4, to: 1 },
    { label: 'Giữ', seconds: 4, to: 1 },
    { label: 'Thở ra', seconds: 4, to: 0 },
    { label: 'Giữ', seconds: 4, to: 0 },
  ],
  sleep: [
    { label: 'Hít vào', seconds: 4, to: 1 },
    { label: 'Giữ', seconds: 7, to: 1 },
    { label: 'Thở ra', seconds: 8, to: 0 },
  ],
};

export interface BreathMoment {
  label: string;
  /** Whole seconds left in this step, counting down to 1. */
  left: number;
  /** How full the circle is now, 0–1, eased. */
  fill: number;
}

const ease = (t: number) => 0.5 - Math.cos(Math.PI * t) / 2;

export function breathAt(pattern: BreathPattern, elapsedMs: number): BreathMoment {
  const steps = BREATH_PATTERNS[pattern];
  const cycle = steps.reduce((sum, step) => sum + step.seconds, 0) * 1000;
  let into = ((elapsedMs % cycle) + cycle) % cycle;
  let from: 0 | 1 = steps.at(-1)?.to ?? 0;
  for (const step of steps) {
    const length = step.seconds * 1000;
    if (into < length) {
      const progress = into / length;
      return {
        label: step.label,
        left: Math.max(1, Math.ceil((length - into) / 1000)),
        fill: from + (step.to - from) * ease(progress),
      };
    }
    into -= length;
    from = step.to;
  }
  return { label: steps[0]?.label ?? '', left: 1, fill: 0 };
}

export type FocusPhase = 'work' | 'rest';

export interface FocusState {
  phase: FocusPhase;
  /** When the running phase ends (epoch ms); null while paused. */
  endsAt: number | null;
  /** Milliseconds left, kept while paused. */
  left: number;
  /** Work phases finished. */
  done: number;
}

export function focusLengths(choice: string): Record<FocusPhase, number> {
  const work = Number(choice) || 25;
  const rest = work >= 50 ? 10 : work <= 15 ? 3 : 5;
  return { work: work * 60_000, rest: rest * 60_000 };
}

export function freshFocus(lengths: Record<FocusPhase, number>): FocusState {
  return { phase: 'work', endsAt: null, left: lengths.work, done: 0 };
}

export function remaining(state: FocusState, now: number): number {
  return state.endsAt === null ? state.left : Math.max(0, state.endsAt - now);
}

export function startFocus(state: FocusState, now: number): FocusState {
  return state.endsAt === null ? { ...state, endsAt: now + state.left } : state;
}

export function pauseFocus(state: FocusState, now: number): FocusState {
  return state.endsAt === null ? state : { ...state, endsAt: null, left: remaining(state, now) };
}

/** The next phase, starting at once if this one was running. */
export function skipFocus(
  state: FocusState,
  lengths: Record<FocusPhase, number>,
  now: number,
): FocusState {
  const phase: FocusPhase = state.phase === 'work' ? 'rest' : 'work';
  const left = lengths[phase];
  return {
    phase,
    left,
    endsAt: state.endsAt === null ? null : now + left,
    done: state.done + (state.phase === 'work' ? 1 : 0),
  };
}

/** Moves on when the running phase has ended; the same state otherwise. */
export function tickFocus(
  state: FocusState,
  lengths: Record<FocusPhase, number>,
  now: number,
): FocusState {
  if (state.endsAt === null || now < state.endsAt) return state;
  const next = skipFocus(state, lengths, state.endsAt);
  // Asleep through several phases (a closed laptop): land in the right one.
  return next.endsAt !== null && next.endsAt <= now ? tickFocus(next, lengths, now) : next;
}
