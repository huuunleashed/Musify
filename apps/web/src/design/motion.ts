/**
 * How much the app moves: the backdrop behind every page, the livelier one
 * behind the player, and the listener's own "reduce motion" (which can follow
 * the system, or override it either way).
 *
 * `initMotion` writes the outcome onto <html>: `data-motion` ("full" or
 * "reduced"), `data-backdrop` (the app backdrop's style). CSS does the rest.
 */

import { useSyncExternalStore } from 'react';
import { create } from 'zustand';

export type ReduceMotion = 'system' | 'on' | 'off';
/** Behind every page: held still, breathing slowly, or drifting more freely. */
export type BackdropMotion = 'still' | 'breathe' | 'flow';
/** Behind the player. "pulse" follows the music itself. */
export type PlayerBackdrop = 'still' | 'aurora' | 'flow' | 'pulse';

export interface MotionSettings {
  reduce: ReduceMotion;
  backdrop: BackdropMotion;
  player: PlayerBackdrop;
  /** Tempo multiplier for the player's backdrop. */
  speed: number;
  /** How strongly the player's colours show, 0.3–1. */
  strength: number;
}

export const DEFAULT_MOTION: MotionSettings = {
  reduce: 'system',
  backdrop: 'breathe',
  player: 'aurora',
  speed: 1,
  strength: 0.8,
};

export const SPEED_RANGE = [0.5, 2] as const;
export const STRENGTH_RANGE = [0.3, 1] as const;

const pick = <T extends string>(value: unknown, allowed: readonly T[], fallback: T): T =>
  allowed.find((option) => option === value) ?? fallback;

const within = (value: unknown, [low, high]: readonly [number, number], fallback: number) =>
  typeof value === 'number' && Number.isFinite(value)
    ? Math.max(low, Math.min(high, value))
    : fallback;

/** Settings from storage or a synced copy; anything unknown falls back to the default. */
export function parseMotionSettings(raw: unknown): MotionSettings {
  const value = typeof raw === 'object' && raw !== null ? (raw as Record<string, unknown>) : {};
  return {
    reduce: pick(value.reduce, ['system', 'on', 'off'], DEFAULT_MOTION.reduce),
    backdrop: pick(value.backdrop, ['still', 'breathe', 'flow'], DEFAULT_MOTION.backdrop),
    player: pick(value.player, ['still', 'aurora', 'flow', 'pulse'], DEFAULT_MOTION.player),
    speed: within(value.speed, SPEED_RANGE, DEFAULT_MOTION.speed),
    strength: within(value.strength, STRENGTH_RANGE, DEFAULT_MOTION.strength),
  };
}

/** Whether motion is reduced, given the setting and what the system asks for. */
export function motionReduced(reduce: ReduceMotion, systemPrefersLess: boolean): boolean {
  return reduce === 'on' || (reduce === 'system' && systemPrefersLess);
}

const STORAGE_KEY = 'musify.motion.v1';

function load(): MotionSettings {
  try {
    return parseMotionSettings(JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? 'null'));
  } catch {
    return DEFAULT_MOTION;
  }
}

interface MotionState extends MotionSettings {
  update: (change: Partial<MotionSettings>) => void;
}

export const useMotion = create<MotionState>((set, get) => ({
  ...load(),
  update: (change) => {
    set(parseMotionSettings({ ...get(), ...change }));
    const { reduce, backdrop, player, speed, strength } = get();
    try {
      window.localStorage.setItem(
        STORAGE_KEY,
        JSON.stringify({ reduce, backdrop, player, speed, strength }),
      );
    } catch {
      // Storage blocked: the choice lasts until the page closes.
    }
  },
}));

const systemQuery = () => window.matchMedia('(prefers-reduced-motion: reduce)');

function subscribeSystem(onChange: () => void): () => void {
  const query = systemQuery();
  query.addEventListener('change', onChange);
  return () => query.removeEventListener('change', onChange);
}

/** True when the app should hold still: the listener's setting, or the system's. */
export function useReducedMotion(): boolean {
  const reduce = useMotion((state) => state.reduce);
  const system = useSyncExternalStore(subscribeSystem, () => systemQuery().matches);
  return motionReduced(reduce, system);
}

/** For code outside React: whether to skip an animation right now. */
export function motionIsReduced(): boolean {
  return document.documentElement.dataset.motion === 'reduced';
}

/** Keeps <html> in step with the settings and the system preference. */
export function initMotion(): void {
  const root = document.documentElement;
  const apply = () => {
    const { reduce, backdrop } = useMotion.getState();
    const reduced = motionReduced(reduce, systemQuery().matches);
    root.dataset.motion = reduced ? 'reduced' : 'full';
    root.dataset.backdrop = reduced ? 'still' : backdrop;
  };
  apply();
  useMotion.subscribe(apply);
  subscribeSystem(apply);
}
