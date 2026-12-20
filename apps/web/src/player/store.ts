/**
 * Playback state and the single <audio> element behind it.
 *
 * Queue rules live in `queue.ts` and session persistence in `session.ts`
 * (both pure, tested); this module owns the element, the OS media session,
 * timers and preferences. Crossfade from the legacy app is not ported yet.
 *
 * A shared listening session plugs in through `SessionLink`: the player asks
 * it before acting on the listener's behalf and tells it afterwards, and the
 * session drives the player with `follow`. The player knows nothing else
 * about rooms.
 */

import { create } from 'zustand';
import { artworkSource } from '@/design/Artwork';
import { toast } from '@/design/toast';
import { api, ApiError, fetchRecommendations, getAuthToken, type Track } from '@/lib/api';
import { appleTouch } from '@/lib/device';
import { countsAsPlay } from '@/library/stats';
import { usePlayStats } from '@/library/statsStore';
import { useLibrary } from '@/library/store';
import {
  append,
  canSkipFailure,
  insertNext,
  moveUpcoming,
  remove,
  reorderUpcoming,
  restoreOrder,
  shuffleUpcoming,
  trackAfter,
  trackBefore,
  trackToWarm,
  upcoming,
  type RepeatMode,
} from './queue';
import { parseSession, serializeSession, SESSION_STORAGE_KEY } from './session';
import { serverUrl } from '@/lib/server';
import { resumeAudio } from './audioGraph';
import { mayListen } from './gate';
import { loadLevel, TrackVolume } from './loudness';
import { amplitudeFor, DEFAULT_VOLUME } from './volume';

export type PlaybackStatus = 'idle' | 'loading' | 'playing' | 'paused' | 'error';
export { upcoming, type RepeatMode } from './queue';

/** Minutes, or "track" for the end of the current track. */
export type SleepChoice = number | 'track';

/** Something the listener (or the end of a track) is about to do to playback. */
export type SessionAction = 'play' | 'toggle' | 'seek' | 'skip' | 'advance';
/** `started` is the moment audio is first heard after a track was loaded. */
export type SessionChange = 'track' | 'state' | 'seek' | 'started';

export interface PlaybackSnapshot {
  track: Track | null;
  /** What the listener wants, not whether the element has caught up yet. */
  playing: boolean;
  position: number;
}

export interface SessionLink {
  /** Asked before an action is carried out. True means the session dealt with it. */
  intercept: (action: SessionAction) => boolean;
  /** The next track of the shared queue; it goes ahead of the listener's own. */
  next: () => Track | null;
  /** Told after playback changed for any reason other than `follow`. */
  changed: (change: SessionChange, now: PlaybackSnapshot) => void;
}

/**
 * Audio kept on the device. Set by `downloads/`; the player only knows that some
 * tracks can be opened locally instead of streamed.
 */
export interface LocalAudio {
  /** Answered at once, so streaming a track that is not saved stays synchronous. */
  has: (id: string) => boolean;
  /** An object URL for the saved audio, or null if it has gone. The player revokes it. */
  open: (id: string) => Promise<string | null>;
}

let localAudio: LocalAudio | null = null;

export function setLocalAudio(source: LocalAudio | null): void {
  localAudio = source;
}

const playedListeners = new Set<(track: Track) => void>();

/**
 * Calls `listener` each time a track counts as played: enough of it has been
 * heard (see `countsAsPlay`), not merely started. Returns an unsubscribe.
 */
export function onPlayed(listener: (track: Track) => void): () => void {
  playedListeners.add(listener);
  return () => playedListeners.delete(listener);
}

/** Whether a session is attached, and whether this listener steers it. */
export type Sharing = 'off' | 'leading' | 'following';

/** An instruction from a shared session. */
export interface FollowStep {
  /** The session's track; null when it has none and playback should stop. */
  track: Track | null;
  /** Where to be; a function is read again once the audio has loaded. Null leaves the position alone. */
  position: number | (() => number) | null;
  playing: boolean;
}

interface PlayerState {
  current: Track | null;
  queue: Track[];
  status: PlaybackStatus;
  error: string | null;
  /** Seconds. */
  position: number;
  duration: number;
  /** Slider position, 0–1. The element gets `amplitudeFor(volume)`. */
  volume: number;
  muted: boolean;
  shuffle: boolean;
  repeat: RepeatMode;
  /** Keep playing similar tracks when the queue runs out. */
  autoplay: boolean;
  normalize: boolean;
  /** Epoch ms when playback will pause, or "track" for the end of this track. */
  sleep: number | 'track' | null;
  /** Length of the running sleep timer in ms, for showing how much is left; 0 when none. */
  sleepTotal: number;
  /** Whether the full-screen Now Playing view is open. */
  expanded: boolean;
  sharing: Sharing;

  /** Starts `track`; with `queue`, replaces what is queued. */
  play: (track: Track, queue?: Track[]) => void;
  toggle: () => void;
  next: () => void;
  previous: () => void;
  seek: (seconds: number) => void;
  setVolume: (volume: number) => void;
  toggleMuted: () => void;
  toggleShuffle: () => void;
  cycleRepeat: () => void;
  setAutoplay: (autoplay: boolean) => void;
  setNormalize: (enabled: boolean) => void;
  setSleep: (choice: SleepChoice | null) => void;
  /** Adds minutes to a running sleep timer. */
  extendSleep: (minutes: number) => void;
  /** The audio element, made on first use. For the equalizer and visualisers. */
  audioElement: () => HTMLAudioElement;
  playNext: (track: Track) => void;
  enqueue: (track: Track) => void;
  removeFromQueue: (id: string) => void;
  /** Puts the waiting tracks into the given order of ids. */
  reorder: (order: readonly string[]) => void;
  /** Moves a waiting track one place earlier or later. */
  nudge: (id: string, step: -1 | 1) => void;
  clearUpcoming: () => void;
  setExpanded: (expanded: boolean) => void;

  /** Attaches a shared session, or detaches it with null. */
  attach: (link: SessionLink | null, sharing?: Sharing) => void;
  /** Carries out a shared session's instruction. Never reported back through the link. */
  follow: (step: FollowStep) => void;
  /** Playback as it is this instant, read from the audio element. */
  snapshot: () => PlaybackSnapshot;
  /**
   * Moves on from a track that ended while the session was expected to choose
   * the next one. For a listener who has just become the one who chooses.
   */
  carryOn: () => void;
}

const FALLBACK_ERROR = 'Không phát được bài này.';
/** Past this point "previous" restarts the track instead of leaving it. */
const RESTART_THRESHOLD_SECONDS = 3;
const PREFS_KEY = 'musify.player.v1';
/**
 * Version 2: the slider follows a curve (`volume.ts`). Levels saved before it
 * were on a straight line and mostly at 100 %, which was too loud; they reset once.
 */
const PREFS_VERSION = 2;
const REPEAT_ORDER: RepeatMode[] = ['off', 'all', 'one'];
/** How often the position is written to storage while playing. */
const SESSION_SAVE_INTERVAL_SECONDS = 5;
const AUTOPLAY_BATCH = 20;

interface Prefs {
  normalize: boolean;
  volume: number;
  muted: boolean;
  shuffle: boolean;
  repeat: RepeatMode;
  autoplay: boolean;
}

const DEFAULT_PREFS: Prefs = {
  // On iOS a Web Audio graph can interrupt background playback. Let the listener opt in.
  normalize: !appleTouch,
  volume: DEFAULT_VOLUME,
  muted: false,
  shuffle: false,
  repeat: 'off',
  autoplay: true,
};

function loadPrefs(): Prefs {
  try {
    const raw = JSON.parse(window.localStorage.getItem(PREFS_KEY) ?? 'null') as Partial<
      Record<keyof Prefs, unknown>
    > | null;
    if (!raw) return DEFAULT_PREFS;
    const current = (raw as { version?: unknown }).version === PREFS_VERSION;
    return {
      volume:
        current && typeof raw.volume === 'number' && raw.volume >= 0 && raw.volume <= 1
          ? raw.volume
          : DEFAULT_PREFS.volume,
      muted: raw.muted === true,
      shuffle: raw.shuffle === true,
      repeat: REPEAT_ORDER.find((mode) => mode === raw.repeat) ?? DEFAULT_PREFS.repeat,
      autoplay: raw.autoplay !== false,
      normalize: typeof raw.normalize === 'boolean' ? raw.normalize : DEFAULT_PREFS.normalize,
    };
  } catch {
    return DEFAULT_PREFS;
  }
}

function loadSession() {
  try {
    return parseSession(window.localStorage.getItem(SESSION_STORAGE_KEY));
  } catch {
    return null;
  }
}

let audio: HTMLAudioElement | null = null;
/** What the listener asked for, as opposed to what the element is doing right now. */
let wantsPlayback = false;
/** The order the queue had before shuffle was switched on. */
let unshuffled: Track[] | null = null;
/** Track id already written to history for the current play-through. */
let recorded: string | null = null;
/** Track id already counted as played for the current play-through. */
let counted: string | null = null;
/** Where to jump once the track has loaded; a function is asked at that moment. */
let resumeAt: number | (() => number) = 0;
let link: SessionLink | null = null;
/** The track ended and the session, not this player, is to say what comes next. */
let awaitingSession = false;
/** The object URL the element is playing from, when the audio is a local copy. */
let localUrl: string | null = null;
/**
 * The saved copy of the next track, opened ahead. Opening one takes a moment,
 * and on iOS a moment of silence between tracks while the app is in the
 * background is the end of playback: the system takes the audio back.
 */
let nextLocal: { id: string; url: string } | null = null;
/** Track id whose saved copy is being opened ahead. */
let openingNext: string | null = null;
/** Counts loads, so a local copy that opens late does not replace a newer track. */
let loads = 0;
/** Track id whose broken stream has already been picked up again once. */
let recovered: string | null = null;
/** Track id the server has already been asked to fetch ahead of its turn. */
let warmed: string | null = null;

/** Safari's Audio Session API (iOS 17 and later), not yet in TypeScript's DOM types. */
interface AudioSessionHost {
  audioSession?: { type: string };
}

/**
 * Tells iOS this page plays music, not sound effects: it then carries on with
 * the screen locked or another app open, as a music app's would, and ignores
 * the silent switch. Elsewhere there is nothing to tell.
 */
function claimPlaybackSession(): void {
  const host = navigator as Navigator & AudioSessionHost;
  try {
    if (host.audioSession) host.audioSession.type = 'playback';
  } catch {
    // An older WebKit that knows the object but not this type.
  }
}

/** Tells the OS where playback is, so the lock screen's scrubber follows it. */
function reportPosition(el: HTMLAudioElement): void {
  if (!('mediaSession' in navigator)) return;
  const session = navigator.mediaSession;
  session.playbackState = el.paused ? 'paused' : 'playing';
  const { duration } = el;
  if (!Number.isFinite(duration) || duration <= 0 || !('setPositionState' in session)) return;
  try {
    session.setPositionState({
      duration,
      playbackRate: el.playbackRate || 1,
      position: Math.min(Math.max(0, el.currentTime), duration),
    });
  } catch {
    // Refused (a position the browser thinks impossible): the scrubber just stays.
  }
}

/**
 * Where the element fetches a track. It cannot send headers, so the session
 * rides in the query (`t`); the server never logs query strings.
 */
const streamUrl = (track: Track) => {
  const token = getAuthToken();
  const path = `/api/stream/${encodeURIComponent(track.id)}`;
  return serverUrl(token ? `${path}?t=${encodeURIComponent(token)}` : path);
};
/** Position at the last session write, to space the writes out. */
let lastSavedPosition = -1;
let sleepTimer: number | undefined;
/** Track id an autoplay lookup is running for, so it is not started twice. */
let extending: string | null = null;

export const usePlayer = create<PlayerState>((set, get) => {
  const volumeControl = new TrackVolume(() => get().volume);
  const skipped = new Set<string>();
  let cancelWarm: (() => void) | undefined;
  const savePrefs = () => {
    const { volume, muted, shuffle, repeat, autoplay, normalize } = get();
    try {
      window.localStorage.setItem(
        PREFS_KEY,
        JSON.stringify({
          version: PREFS_VERSION,
          volume,
          muted,
          shuffle,
          repeat,
          autoplay,
          normalize,
        }),
      );
    } catch {
      // Storage blocked: preferences last for this session only.
    }
  };

  const saveSession = () => {
    const { current, queue, position } = get();
    if (!current) return;
    lastSavedPosition = position;
    try {
      window.localStorage.setItem(
        SESSION_STORAGE_KEY,
        serializeSession({ current, queue, position }),
      );
    } catch {
      // Storage blocked or full: the session simply will not be restored.
    }
  };

  /**
   * Asks the server why a stream failed so the message is the real reason.
   * If it says the track can be served after all, the stream broke off mid-way
   * (a download that failed and has been started again): the music carries on
   * from where the listener was, once per play-through.
   */
  const explainFailure = async (trackId: string) => {
    const load = loads;
    // A second decode failure after a successful resolve is track-specific.
    let failure = 503;
    let message = FALLBACK_ERROR;
    let playable = false;
    if (!navigator.onLine) {
      if (get().current?.id === trackId) {
        set({ status: 'error', error: 'Đang ngoại tuyến. Bài này chưa được tải về máy.' });
      }
      return;
    }
    try {
      await api(`/resolve/${encodeURIComponent(trackId)}`);
      playable = true;
    } catch (error) {
      failure = error instanceof ApiError ? error.status : 0;
      if (error instanceof ApiError) message = error.message;
    }
    const current = get().current;
    if (current?.id !== trackId || loads !== load) return;
    if (playable && recovered !== trackId) {
      recovered = trackId;
      const el = element();
      resumeAt = get().position;
      set({ status: wantsPlayback ? 'loading' : 'paused', error: null });
      el.src = streamUrl(current);
      if (wantsPlayback) el.play().catch(onPlayRejected);
      return;
    }
    const { queue, repeat, sleep } = get();
    if (
      wantsPlayback &&
      sleep !== 'track' &&
      canSkipFailure(failure, skipped.size, repeat) &&
      !link?.intercept('advance')
    ) {
      const shared = link?.next();
      const next = shared ?? trackAfter(queue, current, repeat);
      if (next && next.id !== trackId && !skipped.has(next.id)) {
        if (shared) set({ queue: insertNext(queue, current, shared) });
        skipped.add(trackId);
        toast(`Không phát được “${current.title}”. Đã chuyển sang bài tiếp theo.`);
        start(next, 0, true, true);
        notify('track');
        return;
      }
    }
    set({ status: 'error', error: message });
  };

  const snapshot = (): PlaybackSnapshot => {
    const { current, position, status } = get();
    // Until a pending jump has been applied the element still reads 0.
    const settled = audio !== null && audio.readyState > 0 && resumeAt === 0;
    return {
      track: current,
      playing: wantsPlayback && status !== 'error',
      position: settled && audio ? audio.currentTime : position,
    };
  };

  const notify = (change: SessionChange) => link?.changed(change, snapshot());

  const pauseForSleep = () => {
    wantsPlayback = false;
    audio?.pause();
    window.clearTimeout(sleepTimer);
    set({ sleep: null, sleepTotal: 0, status: get().current ? 'paused' : 'idle' });
    toast('Đã dừng phát theo hẹn giờ');
    notify('state');
  };

  const element = () => {
    if (audio) return audio;
    claimPlaybackSession();
    audio = new Audio();
    // CORS mode, so the equalizer can read the samples when the server is on
    // another site (Pages): without it a Web Audio graph only hears silence.
    audio.crossOrigin = 'anonymous';
    audio.preload = 'auto';
    audio.volume = amplitudeFor(get().volume);
    audio.muted = get().muted;
    const el = audio;

    el.addEventListener('loadedmetadata', () => {
      const at = typeof resumeAt === 'function' ? resumeAt() : resumeAt;
      resumeAt = 0;
      if (at > 0) el.currentTime = at;
    });
    el.addEventListener('playing', () => {
      set({ status: 'playing', error: null });
      reportPosition(el);
      const { current } = get();
      if (current && recorded !== current.id) {
        recorded = current.id;
        useLibrary.getState().recordPlay(current);
        notify('started');
      }
    });
    el.addEventListener('waiting', () => set({ status: 'loading' }));
    el.addEventListener('pause', () => {
      reportPosition(el);
      // Swapping `src` also pauses the element; only a pause the listener asked for counts.
      if (!wantsPlayback && get().status !== 'error') {
        set({ status: 'paused' });
        saveSession();
      }
    });
    el.addEventListener('durationchange', () => {
      if (Number.isFinite(el.duration)) set({ duration: el.duration });
      reportPosition(el);
    });
    el.addEventListener('seeked', () => reportPosition(el));
    el.addEventListener('ratechange', () => reportPosition(el));
    el.addEventListener('timeupdate', () => {
      // The element fires ~4×/s; skip sub-quarter-second changes.
      if (Math.abs(el.currentTime - get().position) < 0.25) return;
      set({ position: el.currentTime });
      if (el.currentTime > 5 && !el.paused) skipped.clear();
      if (Math.abs(el.currentTime - lastSavedPosition) >= SESSION_SAVE_INTERVAL_SECONDS) {
        saveSession();
      }
      const { current, queue, repeat } = get();
      if (current && counted !== current.id && countsAsPlay(el.currentTime, el.duration)) {
        counted = current.id;
        usePlayStats.getState().record(current);
        for (const listener of playedListeners) listener(current);
      }
      // Have the server fetch what plays next, so the change of track is not a
      // wait. In a shared session the room decides what is next, not this queue.
      const next = link ? null : trackToWarm(queue, current, repeat, el.currentTime, el.duration);
      if (next && localAudio?.has(next.id)) openAhead(next.id);
      else if (next && next.id !== warmed && navigator.onLine) {
        warmed = next.id;
        // If it cannot be fetched, the reason is shown when its turn comes.
        cancelWarm?.();
        void api(`/resolve/${encodeURIComponent(next.id)}`)
          .then(() => {
            if (warmed === next.id && get().normalize && get().current?.id !== next.id) {
              cancelWarm = loadLevel(next.id);
            }
          })
          .catch(() => undefined);
      }
    });
    el.addEventListener('ended', () => {
      const { current, repeat, sleep } = get();
      if (sleep === 'track') pauseForSleep();
      // In a shared session someone else may decide what comes next: wait for it.
      else if (link?.intercept('advance')) {
        awaitingSession = true;
        set({ status: 'loading' });
      } else if (repeat === 'one' && current) begin(current);
      else advance();
    });
    el.addEventListener('error', () => {
      const failed = get().current;
      if (!failed) return;
      // A saved copy that will not play (damaged, or removed underneath us) is
      // not the end: the same track can still be streamed.
      if (localUrl) {
        releaseLocal();
        volumeControl.select(el, failed.id, get().normalize, false);
        el.src = streamUrl(failed);
        if (wantsPlayback) el.play().catch(onPlayRejected);
        return;
      }
      void explainFailure(failed.id);
    });

    if ('mediaSession' in navigator) {
      const session = navigator.mediaSession;
      // Separate, so a "play" the system sends while music plays does not pause it.
      session.setActionHandler('play', () => {
        if (el.paused) get().toggle();
      });
      session.setActionHandler('pause', () => {
        if (!el.paused) get().toggle();
      });
      session.setActionHandler('nexttrack', () => get().next());
      session.setActionHandler('previoustrack', () => get().previous());
      session.setActionHandler('seekto', (details) => {
        if (details.seekTime !== undefined) get().seek(details.seekTime);
      });
    }
    // The last moment to record where the listener was.
    window.addEventListener('pagehide', saveSession);
    return el;
  };

  /** Tells the OS what is playing so lock-screen and headset controls work. */
  const announce = (track: Track) => {
    if (!('mediaSession' in navigator)) return;
    navigator.mediaSession.metadata = new MediaMetadata({
      title: track.title,
      artist: track.artist,
      artwork: track.thumbnail ? [{ src: artworkSource(track.thumbnail, 'lg').src }] : [],
    });
  };

  const releaseLocal = () => {
    if (localUrl) URL.revokeObjectURL(localUrl);
    localUrl = null;
  };

  /** Opens the saved copy of the track that plays next, so starting it is instant. */
  const openAhead = (id: string) => {
    if (nextLocal?.id === id || openingNext === id || !localAudio) return;
    openingNext = id;
    void localAudio.open(id).then((url) => {
      if (openingNext === id) openingNext = null;
      if (!url) return;
      if (nextLocal) URL.revokeObjectURL(nextLocal.url);
      nextLocal = { id, url };
    });
  };

  /** The saved copy opened ahead for `id`, handed over once. Others are let go. */
  const takeOpened = (id: string): string | null => {
    const opened = nextLocal;
    nextLocal = null;
    if (opened?.id === id) return opened.url;
    if (opened) URL.revokeObjectURL(opened.url);
    return null;
  };

  /**
   * A failed load is reported by the element's `error` event, and AbortError
   * only means another track took over. What is left is the browser refusing
   * to start without a user gesture.
   */
  const onPlayRejected = (error: unknown) => {
    if (error instanceof DOMException && error.name === 'NotAllowedError') {
      wantsPlayback = false;
      set({ status: 'paused' });
    }
  };

  const start = (
    track: Track,
    from: number | (() => number) = 0,
    autoplay = true,
    skipping = false,
  ) => {
    const el = element();
    if (!skipping) skipped.clear();
    cancelWarm?.();
    warmed = null;
    recorded = null;
    counted = null;
    recovered = null;
    awaitingSession = false;
    resumeAt = from;
    set({
      current: track,
      status: autoplay ? 'loading' : 'paused',
      error: null,
      position: typeof from === 'function' ? from() : from,
      duration: track.duration ?? 0,
    });
    announce(track);
    wantsPlayback = autoplay;
    if (autoplay) resumeAudio();
    loads += 1;
    const load = loads;
    const opened = takeOpened(track.id);
    volumeControl.select(
      el,
      track.id,
      get().normalize,
      Boolean(opened || localAudio?.has(track.id)),
    );
    if (opened) {
      // Straight on, with no gap: the previous copy is let go once it is replaced.
      const previous = localUrl;
      localUrl = opened;
      el.src = opened;
      if (previous) URL.revokeObjectURL(previous);
      if (autoplay) el.play().catch(onPlayRejected);
    } else if (localAudio?.has(track.id)) {
      // Opening the saved copy takes a moment; the previous track must not play on,
      // and its object URL must not be revoked while the element still points at it.
      el.removeAttribute('src');
      el.load();
      releaseLocal();
      void localAudio.open(track.id).then((url) => {
        if (load !== loads) {
          if (url) URL.revokeObjectURL(url);
          return;
        }
        localUrl = url;
        if (!url) volumeControl.select(el, track.id, get().normalize, false);
        el.src = url ?? streamUrl(track);
        if (wantsPlayback) el.play().catch(onPlayRejected);
      });
    } else {
      el.src = streamUrl(track);
      releaseLocal();
      if (autoplay) el.play().catch(onPlayRejected);
    }
    saveSession();
  };

  /** Starts a track on the listener's behalf, and says so to a shared session. */
  const begin = (track: Track, from = 0) => {
    start(track, from);
    notify('track');
  };

  const jump = (seconds: number) => {
    const { duration } = get();
    const target = Math.max(0, Math.min(seconds, duration || seconds));
    set({ position: target });
    const el = element();
    // Before metadata arrives the element cannot seek; remember where to go instead.
    if (el.readyState > 0) el.currentTime = target;
    else resumeAt = target;
    saveSession();
  };

  const stopAtEnd = () => {
    wantsPlayback = false;
    audio?.pause();
    set({ status: 'paused', position: 0 });
    notify('state');
  };

  /** Queue ran out: fetch tracks like the last one and carry on with them. */
  const extendQueue = async (seed: Track) => {
    if (extending === seed.id) return;
    extending = seed.id;
    set({ status: 'loading' });
    try {
      const { results } = await fetchRecommendations(seed.id, AUTOPLAY_BATCH);
      const known = new Set(get().queue.map((track) => track.id));
      const fresh = results.filter((track) => !known.has(track.id));
      // The listener may have picked something else while this was loading.
      if (get().current?.id !== seed.id || get().status === 'playing') return;
      const [first] = fresh;
      if (!first) {
        stopAtEnd();
        return;
      }
      set({ queue: [...get().queue, ...fresh] });
      begin(first);
    } catch {
      if (get().current?.id === seed.id) stopAtEnd();
    } finally {
      extending = null;
    }
  };

  /** Moves to the next track; at the end of the queue, extends it or stops. */
  const advance = () => {
    const { current, queue, repeat, autoplay } = get();
    if (!current) return;
    const shared = link?.next() ?? null;
    if (shared) {
      // Slotted into the listener's own queue, which carries on after it.
      set({ queue: insertNext(queue, current, shared) });
      begin(shared);
      return;
    }
    const target = trackAfter(queue, current, repeat);
    if (target) begin(target);
    else if (autoplay) void extendQueue(current);
    else stopAtEnd();
  };

  const restored = loadSession();

  return {
    current: restored?.current ?? null,
    queue: restored?.queue ?? [],
    // A restored track is shown paused; audio is only fetched when play is pressed.
    status: restored ? 'paused' : 'idle',
    error: null,
    position: restored?.position ?? 0,
    duration: restored?.current.duration ?? 0,
    ...loadPrefs(),
    sleep: null,
    sleepTotal: 0,
    expanded: false,
    sharing: 'off',

    play: (track, queue) => {
      // Downloaded audio never touches the server: it needs no account, and it
      // has to play with no network.
      if ((!localAudio?.has(track.id) && !mayListen()) || link?.intercept('play')) return;
      if (queue) {
        // A fresh queue: keep the given order for un-shuffling, shuffle the rest if asked.
        unshuffled = get().shuffle ? queue : null;
        set({ queue: get().shuffle ? shuffleUpcoming(queue, track) : queue });
      } else if (!get().queue.some((item) => item.id === track.id)) {
        set({ queue: insertNext(get().queue, get().current, track) });
      }
      begin(track);
    },

    toggle: () => {
      const { current, status, position } = get();
      if (!current) return;
      // Pausing is always allowed; starting needs the gate.
      const local = localAudio?.has(current.id) ?? false;
      if (status !== 'playing' && status !== 'loading' && !local && !mayListen()) return;
      if (link?.intercept('toggle')) return;
      const el = element();
      // Nothing loaded yet (restored session) or the last attempt failed: load afresh.
      if (status === 'error' || !el.src) {
        begin(current, status === 'error' ? 0 : position);
        return;
      }
      wantsPlayback = el.paused;
      resumeAudio();
      if (el.paused) el.play().catch(onPlayRejected);
      else el.pause();
      notify('state');
    },

    next: () => {
      if (!link?.intercept('skip')) advance();
    },

    previous: () => {
      if (link?.intercept('skip')) return;
      const { current, queue, position } = get();
      const target = trackBefore(queue, current);
      if (position > RESTART_THRESHOLD_SECONDS || !target) get().seek(0);
      else begin(target);
    },

    seek: (seconds) => {
      if (!get().current || link?.intercept('seek')) return;
      jump(seconds);
      notify('seek');
    },

    setVolume: (volume) => {
      const clamped = Math.max(0, Math.min(1, volume));
      const el = element();
      el.muted = false;
      set({ volume: clamped, muted: false });
      volumeControl.apply(el);
      savePrefs();
    },

    toggleMuted: () => {
      const muted = !get().muted;
      element().muted = muted;
      set({ muted });
      savePrefs();
    },

    toggleShuffle: () => {
      const { shuffle, queue, current } = get();
      if (shuffle) {
        set({
          shuffle: false,
          queue: unshuffled ? restoreOrder(queue, current, unshuffled) : queue,
        });
        unshuffled = null;
      } else {
        unshuffled = queue;
        set({ shuffle: true, queue: shuffleUpcoming(queue, current) });
      }
      savePrefs();
      saveSession();
    },

    cycleRepeat: () => {
      const index = REPEAT_ORDER.indexOf(get().repeat);
      set({ repeat: REPEAT_ORDER[(index + 1) % REPEAT_ORDER.length] ?? 'off' });
      savePrefs();
    },

    setAutoplay: (autoplay) => {
      set({ autoplay });
      savePrefs();
    },

    setNormalize: (normalize) => {
      set({ normalize });
      savePrefs();
      const current = get().current;
      if (current && audio?.src) {
        volumeControl.select(audio, current.id, normalize, Boolean(localUrl), true);
      }
      if (!normalize) cancelWarm?.();
    },

    setSleep: (choice) => {
      window.clearTimeout(sleepTimer);
      if (choice === null || choice === 'track') {
        set({ sleep: choice, sleepTotal: 0 });
        return;
      }
      const milliseconds = choice * 60_000;
      sleepTimer = window.setTimeout(pauseForSleep, milliseconds);
      set({ sleep: Date.now() + milliseconds, sleepTotal: milliseconds });
    },

    extendSleep: (minutes) => {
      const { sleep, sleepTotal } = get();
      if (typeof sleep !== 'number') return;
      const until = sleep + minutes * 60_000;
      window.clearTimeout(sleepTimer);
      sleepTimer = window.setTimeout(pauseForSleep, Math.max(0, until - Date.now()));
      set({ sleep: until, sleepTotal: sleepTotal + minutes * 60_000 });
    },

    audioElement: () => element(),

    playNext: (track) => {
      const { current, queue } = get();
      if (!current) get().play(track, [track]);
      else {
        set({ queue: insertNext(queue, current, track) });
        saveSession();
      }
    },

    enqueue: (track) => {
      const { current, queue } = get();
      if (!current) get().play(track, [track]);
      else {
        set({ queue: append(queue, track) });
        saveSession();
      }
    },

    removeFromQueue: (id) => {
      set({ queue: remove(get().queue, get().current, id) });
      saveSession();
    },

    reorder: (order) => {
      set({ queue: reorderUpcoming(get().queue, get().current, order) });
      saveSession();
    },

    nudge: (id, step) => {
      set({ queue: moveUpcoming(get().queue, get().current, id, step) });
      saveSession();
    },

    clearUpcoming: () => {
      const { queue, current } = get();
      const waiting = new Set(upcoming(queue, current).map((track) => track.id));
      set({ queue: queue.filter((track) => !waiting.has(track.id)) });
      saveSession();
    },

    setExpanded: (expanded) => set({ expanded }),

    attach: (next, sharing = 'off') => {
      link = next;
      set({ sharing: next ? sharing : 'off' });
      // Left the session while waiting on it: nothing is coming, so stop waiting.
      if (!next && awaitingSession) {
        awaitingSession = false;
        stopAtEnd();
      }
    },

    carryOn: () => {
      if (!awaitingSession) return;
      awaitingSession = false;
      advance();
    },

    follow: ({ track, position, playing }) => {
      if (!track) {
        wantsPlayback = false;
        audio?.pause();
        return;
      }
      const { current, status, queue } = get();
      const el = element();
      // Another track, one never loaded (restored session), or one that failed: load it.
      if (current?.id !== track.id || !el.src || status === 'error') {
        if (current?.id !== track.id) set({ queue: insertNext(queue, current, track) });
        start(track, position ?? 0, playing);
        return;
      }
      if (position !== null) jump(typeof position === 'function' ? position() : position);
      if (playing && el.paused) {
        wantsPlayback = true;
        el.play().catch(onPlayRejected);
      } else if (!playing && !el.paused) {
        wantsPlayback = false;
        el.pause();
      }
    },

    snapshot,
  };
});
