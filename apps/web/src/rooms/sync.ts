/**
 * Keeping a listener on the room's beat. Pure arithmetic: the store feeds it
 * clocks and positions and carries out what it decides.
 *
 * The room's position is a reading (`positionSec` at server time `updatedAt`).
 * Everyone extrapolates from it with their own estimate of the server clock, so
 * two listeners agree to within their clock error plus their audio latency.
 */

import type { Playback } from './protocol';

/** How far a listener may drift from the room before being pulled back. */
export const DRIFT_TOLERANCE_SECONDS = 1.5;
/** Never seek right onto the end of a track: it would end before it is heard. */
const END_MARGIN_SECONDS = 0.25;

/**
 * Where the room is in its track right now. `clockOffset` is server time minus
 * local time, in ms.
 */
export function livePosition(playback: Playback, now: number, clockOffset: number): number {
  const elapsed = playback.isPlaying
    ? Math.max(0, (now + clockOffset - playback.updatedAt) / 1000)
    : 0;
  const position = playback.positionSec + elapsed;
  const duration = playback.track?.duration ?? 0;
  return duration > 0 ? Math.min(position, duration) : position;
}

/** Clock offset from one ping: the server's reading belongs to the middle of the round trip. */
export function measureOffset(sentAt: number, receivedAt: number, serverNow: number): number {
  return serverNow - (sentAt + receivedAt) / 2;
}

/** The first measurement is taken as it is; later ones nudge it, so one slow ping does not jerk playback. */
export function blendOffset(previous: number | null, measured: number): number {
  return previous === null ? measured : Math.round(previous * 0.7 + measured * 0.3);
}

/** The position to jump to for a room that is at `live`: never onto the very end of the track. */
export function seekTarget(playback: Playback, live: number): number {
  const duration = playback.track?.duration ?? 0;
  return duration > 0 ? Math.max(0, Math.min(live, duration - END_MARGIN_SECONDS)) : live;
}

export interface LocalPlayback {
  trackId: string | null;
  position: number;
  /** Whether the listener's player is playing or trying to. */
  playing: boolean;
}

export interface SyncStep {
  /** Load the room's track: the listener is on another one, or on none. */
  load: boolean;
  /** Jump here, or null to leave the position alone. */
  seekTo: number | null;
  playing: boolean;
}

/**
 * What a listener's player must do to match the room, or null when it already
 * does. `force` seeks even inside the tolerance — the host moved on purpose.
 */
export function planSync(
  local: LocalPlayback,
  playback: Playback,
  live: number,
  force: boolean,
): SyncStep | null {
  const { track } = playback;
  if (!track) {
    // A room with nothing on is silent.
    return local.playing ? { load: false, seekTo: null, playing: false } : null;
  }
  const target = seekTarget(playback, live);
  if (local.trackId !== track.id) {
    return { load: true, seekTo: target, playing: playback.isPlaying };
  }
  const seek = force || Math.abs(local.position - target) > DRIFT_TOLERANCE_SECONDS;
  if (!seek && local.playing === playback.isPlaying) return null;
  return { load: false, seekTo: seek ? target : null, playing: playback.isPlaying };
}

export const MAX_RECONNECT_ATTEMPTS = 6;

/** Wait before reconnect attempt `attempt` (1-based): 1.5 s, growing to a 10 s ceiling. */
export function reconnectDelay(attempt: number): number {
  return Math.min(10_000, Math.round(1500 * 1.6 ** (Math.max(1, attempt) - 1)));
}
