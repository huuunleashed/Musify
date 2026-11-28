import { describe, expect, it } from 'vitest';
import type { Playback } from './protocol';
import {
  blendOffset,
  DRIFT_TOLERANCE_SECONDS,
  livePosition,
  measureOffset,
  planSync,
  reconnectDelay,
  seekTarget,
} from './sync';

const track = { id: 'a', title: 'T', artist: 'A', thumbnail: '', duration: 200 };
const playing = (positionSec: number, updatedAt: number): Playback => ({
  track,
  isPlaying: true,
  positionSec,
  updatedAt,
});

describe('livePosition', () => {
  it('moves on with the server clock while playing', () => {
    // Read 10 s in at server time 1000; the local clock is 400 ms behind the server.
    expect(livePosition(playing(10, 1000), 3600, 400)).toBe(13);
  });

  it('stands still while paused', () => {
    expect(livePosition({ ...playing(42, 1000), isPlaying: false }, 99_000, 0)).toBe(42);
  });

  it('never runs backwards on a clock that reads early', () => {
    expect(livePosition(playing(10, 5000), 1000, 0)).toBe(10);
  });

  it('stops at the end of the track', () => {
    expect(livePosition(playing(190, 0), 60_000, 0)).toBe(200);
  });

  it('keeps counting when the length is unknown', () => {
    const unknown = { ...playing(190, 0), track: { ...track, duration: 0 } };
    expect(livePosition(unknown, 60_000, 0)).toBe(250);
  });
});

describe('clock offset', () => {
  it('places the server reading in the middle of the round trip', () => {
    // Sent at 1000, back at 1200: the server read its clock at about local 1100.
    expect(measureOffset(1000, 1200, 6100)).toBe(5000);
  });

  it('takes the first measurement whole and smooths the rest', () => {
    expect(blendOffset(null, 480)).toBe(480);
    expect(blendOffset(500, 600)).toBe(530);
  });
});

describe('planSync', () => {
  const room = playing(60, 0);

  it('does nothing when the listener is already with the room', () => {
    expect(planSync({ trackId: 'a', position: 60.8, playing: true }, room, 60, false)).toBeNull();
  });

  it('pulls a drifting listener back', () => {
    const drifted = 60 + DRIFT_TOLERANCE_SECONDS + 0.1;
    expect(planSync({ trackId: 'a', position: drifted, playing: true }, room, 60, false)).toEqual({
      load: false,
      seekTo: 60,
      playing: true,
    });
  });

  it('seeks inside the tolerance when the host moved on purpose', () => {
    expect(planSync({ trackId: 'a', position: 60.5, playing: true }, room, 60, true)).toEqual({
      load: false,
      seekTo: 60,
      playing: true,
    });
  });

  it('pauses without seeking when only the play state differs', () => {
    const paused = { ...room, isPlaying: false };
    expect(planSync({ trackId: 'a', position: 60.2, playing: true }, paused, 60, false)).toEqual({
      load: false,
      seekTo: null,
      playing: false,
    });
  });

  it('loads the room’s track when the listener is on another', () => {
    expect(planSync({ trackId: 'z', position: 5, playing: true }, room, 61, false)).toEqual({
      load: true,
      seekTo: 61,
      playing: true,
    });
    expect(planSync({ trackId: null, position: 0, playing: false }, room, 61, false)?.load).toBe(
      true,
    );
  });

  it('silences a listener when the room has nothing on', () => {
    const empty: Playback = { track: null, isPlaying: false, positionSec: 0, updatedAt: 0 };
    expect(planSync({ trackId: 'z', position: 5, playing: true }, empty, 0, false)).toEqual({
      load: false,
      seekTo: null,
      playing: false,
    });
    expect(planSync({ trackId: 'z', position: 5, playing: false }, empty, 0, true)).toBeNull();
  });
});

describe('seekTarget', () => {
  it('stays clear of the very end', () => {
    expect(seekTarget(playing(0, 0), 200)).toBe(199.75);
    expect(seekTarget(playing(0, 0), 80)).toBe(80);
  });
});

describe('reconnectDelay', () => {
  it('backs off to a ceiling', () => {
    expect(reconnectDelay(1)).toBe(1500);
    expect(reconnectDelay(2)).toBe(2400);
    expect(reconnectDelay(3)).toBe(3840);
    expect(reconnectDelay(9)).toBe(10_000);
  });
});
