/**
 * The room this listener is in: the socket, what the server has said about the
 * room, and the link that keeps the player and the room in step.
 *
 * The rules of the wire are in `protocol.ts`, the arithmetic in `sync.ts` and
 * the state transitions in `state.ts` (all pure, tested). This module owns the
 * connection, timers, and the decisions about who is leading whom:
 *
 * - Members who may control the room (the host, or everyone when the host
 *   allows it) lead: what their player does is reported to the room.
 * - Everyone else follows. A follower may pause for themselves ("detached") and
 *   pressing play brings them back to where the room is now.
 * - Only the host moves the room on when a track ends, so two players never
 *   pick two different next tracks.
 */

import { create } from 'zustand';
import { displayName } from '@/account/model';
import { useAccount } from '@/account/store';
import { toast } from '@/design/toast';
import { api, ApiError, getAuthToken, type Track } from '@/lib/api';
import {
  usePlayer,
  type PlaybackSnapshot,
  type SessionAction,
  type SessionLink,
} from '@/player/store';
import { createRoom, fetchRoom } from './api';
import {
  addsDirectly,
  canControl,
  fromRoomTrack,
  MAX_CHAT_LENGTH,
  MAX_NOTE_LENGTH,
  MAX_QUEUE_LENGTH,
  MAX_ROOM_NAME_LENGTH,
  normalizeRoomCode,
  parseServerEvent,
  toRoomTrack,
  type ClientEvent,
  type RoomSettings,
  type ServerEvent,
} from './protocol';
import { fromSnapshot, reduce, type RoomState } from './state';
import {
  blendOffset,
  livePosition,
  MAX_RECONNECT_ATTEMPTS,
  measureOffset,
  planSync,
  reconnectDelay,
  seekTarget,
} from './sync';
import { socketUrl } from '@/lib/server';

export type Connection = 'idle' | 'connecting' | 'connected' | 'reconnecting';

interface RoomsState {
  connection: Connection;
  /** Why the last room ended or could not be entered; shown in the lobby. */
  error: string | null;
  live: RoomState | null;
  /** The member this client is. */
  userId: string | null;
  /** Server clock minus this device's clock, in ms. Null until measured. */
  clockOffset: number | null;
  /** This listener paused on their own; the room carries on without them. */
  detached: boolean;
  /** Chat lines from other people that arrived while the chat was off screen. */
  unread: number;

  /** Opens a new room with this listener as host. */
  open: (settings: RoomSettings) => Promise<void>;
  join: (code: string) => void;
  /** Re-enters the room this tab was in before a reload, if it is still open. */
  resume: () => Promise<void>;
  leave: () => void;
  /** Host only: closes the room for everyone. */
  end: () => void;
  /** Jumps to where the room is now. */
  resync: () => void;

  /** Queues the track, or suggests it when the room wants the host's approval. */
  addTrack: (track: Track, note?: string) => void;
  /** Sends a whole list to the shared queue, for members whose tracks need no approval. */
  addTracks: (tracks: readonly Track[], sourceName: string) => void;
  removeFromQueue: (trackId: string) => void;
  vote: (suggestionId: string) => void;
  approve: (suggestionId: string) => void;
  /** The host turns a suggestion down, or its author withdraws it. */
  dismiss: (suggestionId: string) => void;
  say: (text: string) => boolean;
  updateSettings: (patch: Partial<RoomSettings>) => void;
  transferHost: (userId: string) => void;
  setChatVisible: (visible: boolean) => void;
}

const STORAGE_KEY = 'musify.room.v1';
const PING_INTERVAL_MS = 25_000;
/** How often the host restates where the track is, so long sessions do not drift. */
const HEARTBEAT_INTERVAL_MS = 10_000;
/** Dragging the seek bar reports once it settles, not on every step. */
const SEEK_SETTLE_MS = 200;
/** The server closes with this code when the room is gone, full, or was ended. */
const CLOSE_ROOM_GONE = 4004;
const OFFLINE = 'Đang mất kết nối tới phòng. Thử lại sau giây lát.';

const REFUSAL: Record<Exclude<SessionAction, 'toggle' | 'advance'>, string> = {
  play: 'Chỉ chủ phòng đổi được bài. Mở menu của bài hát để gửi nó cho phòng.',
  seek: 'Chỉ chủ phòng tua được bài.',
  skip: 'Chỉ chủ phòng chuyển được bài.',
};

let socket: WebSocket | null = null;
let attempts = 0;
let reconnectTimer: number | undefined;
let pingTimer: number | undefined;
let heartbeatTimer: number | undefined;
let seekTimer: number | undefined;
let pingSentAt = 0;
/** Whether this page has already been inside the current room (so a new snapshot is a reconnect). */
let everJoined = false;
/** Set when this client has just opened the room: its player is the room's first state. */
let announce = false;
/** Track this client started for the room and has not yet reported as audible. */
let awaitingStart: string | null = null;
let chatVisible = false;

function remember(code: string, userId: string | null): void {
  try {
    window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify({ code, userId }));
  } catch {
    // Storage blocked: the room simply is not re-entered after a reload.
  }
}

function forget(): void {
  try {
    window.sessionStorage.removeItem(STORAGE_KEY);
  } catch {
    // Nothing was stored.
  }
}

function recall(): { code: string; userId: string } | null {
  try {
    const raw = JSON.parse(window.sessionStorage.getItem(STORAGE_KEY) ?? 'null') as {
      code?: unknown;
      userId?: unknown;
    } | null;
    return raw && typeof raw.code === 'string' && typeof raw.userId === 'string'
      ? { code: raw.code, userId: raw.userId }
      : null;
  } catch {
    return null;
  }
}

function send(event: ClientEvent): boolean {
  if (socket?.readyState !== WebSocket.OPEN) return false;
  try {
    socket.send(JSON.stringify(event));
    return true;
  } catch {
    return false;
  }
}

export const useRooms = create<RoomsState>((set, get) => {
  const stopTimers = () => {
    window.clearTimeout(reconnectTimer);
    window.clearTimeout(seekTimer);
    window.clearInterval(pingTimer);
    window.clearInterval(heartbeatTimer);
  };

  /** Leaves whatever room this client is in and returns to the lobby. */
  const teardown = (error: string | null) => {
    stopTimers();
    const closing = socket;
    socket = null;
    closing?.close(1000);
    everJoined = false;
    announce = false;
    awaitingStart = null;
    forget();
    usePlayer.getState().attach(null);
    set({
      connection: 'idle',
      error,
      live: null,
      userId: null,
      clockOffset: null,
      detached: false,
      unread: 0,
    });
  };

  const roomPosition = () => {
    const { live, clockOffset } = get();
    return live ? livePosition(live.playback, Date.now(), clockOffset ?? 0) : 0;
  };

  /** Tells the room what this client's player is doing, and records it locally at once. */
  const report = (
    event: 'playback:update' | 'playback:heartbeat',
    now: PlaybackSnapshot,
    forceSeek: boolean,
  ) => {
    const { live, clockOffset } = get();
    if (!live) return;
    const track = now.track ? toRoomTrack(now.track) : null;
    const positionSec = Math.max(0, now.position);
    if (!send({ event, data: { track, isPlaying: now.playing, positionSec, forceSeek } })) return;
    set({
      live: {
        ...live,
        playback: {
          track,
          isPlaying: now.playing,
          positionSec,
          updatedAt: Date.now() + (clockOffset ?? 0),
        },
      },
    });
  };

  /** Brings this client's player to where the room is, if it is not there already. */
  const follow = (force: boolean) => {
    const { live, detached } = get();
    if (!live || detached) return;
    const player = usePlayer.getState();
    const local = player.snapshot();
    const { playback } = live;
    const step = planSync(
      { trackId: local.track?.id ?? null, position: local.position, playing: local.playing },
      playback,
      roomPosition(),
      force,
    );
    if (!step) return;
    player.follow({
      track: playback.track ? fromRoomTrack(playback.track) : null,
      // A track takes a moment to load; ask where the room is when it has.
      position: step.load ? () => seekTarget(playback, roomPosition()) : step.seekTo,
      playing: step.playing,
    });
  };

  const link: SessionLink = {
    intercept: (action) => {
      const { live, userId } = get();
      if (!live) return false;
      if (action === 'advance') return live.room.hostUserId !== userId;

      const control = canControl(live.room, userId);
      if (action === 'toggle') {
        const local = usePlayer.getState().snapshot();
        // Paused while the room plays: pressing play means "take me back to the room",
        // never "move the room to where I stopped".
        if (!local.playing && live.playback.track && live.playback.isPlaying) {
          get().resync();
          return true;
        }
        if (control || local.playing) return false;
        toast('Phòng đang tạm dừng. Chủ phòng sẽ phát tiếp.');
        return true;
      }
      if (control) return false;
      toast(REFUSAL[action]);
      return true;
    },

    next: () => {
      const { live, userId } = get();
      const [head] = live?.queue ?? [];
      return live && head && canControl(live.room, userId) ? fromRoomTrack(head) : null;
    },

    changed: (change, now) => {
      const { live, userId, detached } = get();
      if (!live) return;
      if (now.playing && detached) set({ detached: false });
      if (!canControl(live.room, userId)) {
        if (change === 'state' && !now.playing) set({ detached: true });
        return;
      }
      if (change === 'started') {
        // The track was announced when it was chosen; now say exactly where it is.
        if (awaitingStart === now.track?.id) {
          awaitingStart = null;
          report('playback:update', now, false);
        }
        return;
      }
      if (change === 'seek') {
        window.clearTimeout(seekTimer);
        seekTimer = window.setTimeout(
          () => report('playback:update', usePlayer.getState().snapshot(), true),
          SEEK_SETTLE_MS,
        );
        return;
      }
      if (change === 'track') awaitingStart = now.track?.id ?? null;
      report('playback:update', now, change === 'track');
    },
  };

  /** Control rights can change while in the room (settings, a new host). */
  const relink = () => {
    const { live, userId } = get();
    if (!live) return;
    const player = usePlayer.getState();
    player.attach(link, canControl(live.room, userId) ? 'leading' : 'following');
    // A new host whose track already ended was waiting for the old host to move on.
    if (live.room.hostUserId === userId) player.carryOn();
  };

  const ping = () => {
    pingSentAt = Date.now();
    send({ event: 'ping' });
  };

  const handle = (event: ServerEvent) => {
    const state = get();
    switch (event.event) {
      case 'pong':
        set({
          clockOffset: blendOffset(
            state.clockOffset,
            measureOffset(pingSentAt, Date.now(), event.data.serverNow),
          ),
        });
        return;

      case 'room:state': {
        const live = fromSnapshot(event.data);
        const rejoining = everJoined;
        everJoined = true;
        // A rough clock until the first ping comes back.
        set({ live, clockOffset: state.clockOffset ?? event.data.serverNow - Date.now() });
        remember(live.room.code, state.userId);
        relink();
        const leads = live.room.hostUserId === state.userId && (announce || rejoining);
        announce = false;
        const player = usePlayer.getState();
        // A host opening the room, or back after a dropped connection, is what the
        // room is listening to: say so instead of jumping to the room's stale reading.
        if (leads && player.current) report('playback:update', player.snapshot(), false);
        else follow(true);
        return;
      }

      case 'room:sync':
        if (!state.live) return;
        set({ live: reduce(state.live, event) });
        follow(event.data.forceSeek);
        return;

      case 'room:closed':
        teardown(null);
        toast(event.data.reason);
        return;

      case 'room:error':
        if (event.data.fatal) teardown(event.data.message);
        else toast(event.data.message);
        return;

      case 'chat:new': {
        if (!state.live) return;
        const message = event.data;
        const fromOther = message.type === 'user' && message.user?.id !== state.userId;
        set({
          live: reduce(state.live, event),
          unread: fromOther && !chatVisible ? state.unread + 1 : state.unread,
        });
        if (fromOther && state.userId && message.mentions.includes(state.userId)) {
          toast(`${message.user?.name ?? 'Ai đó'} nhắc đến bạn trong phòng`);
        }
        return;
      }

      case 'room:members':
      case 'room:settings':
        if (!state.live) return;
        set({ live: reduce(state.live, event) });
        relink();
        return;

      case 'room:queue':
      case 'room:history':
      case 'room:recommendations':
        if (state.live) set({ live: reduce(state.live, event) });
    }
  };

  const connect = (code: string) => {
    const token = getAuthToken();
    const { user } = useAccount.getState();
    if (!token || !user) {
      teardown('Hãy đăng nhập để vào phòng.');
      return;
    }
    // The server reads the session from the query string; a browser cannot set
    // headers on a WebSocket handshake.
    const params = new URLSearchParams({ code, token, name: displayName(user) });
    const { avatar } = useAccount.getState();
    if (avatar) params.set('avatar', avatar);
    const ws = new WebSocket(socketUrl(`/ws/rooms?${params.toString()}`));
    socket = ws;
    let opened = false;

    ws.onopen = () => {
      if (socket !== ws) return;
      opened = true;
      attempts = 0;
      set({ connection: 'connected', error: null });
      ping();
      pingTimer = window.setInterval(ping, PING_INTERVAL_MS);
      heartbeatTimer = window.setInterval(() => {
        const { live, userId } = get();
        if (live?.room.hostUserId !== userId) return;
        const now = usePlayer.getState().snapshot();
        if (now.track) report('playback:heartbeat', now, false);
      }, HEARTBEAT_INTERVAL_MS);
    };

    ws.onmessage = (message) => {
      if (socket !== ws || typeof message.data !== 'string') return;
      const event = parseServerEvent(message.data);
      if (event) handle(event);
    };

    ws.onclose = (closed) => {
      if (socket !== ws) return;
      socket = null;
      stopTimers();
      if (closed.code === CLOSE_ROOM_GONE) {
        teardown('Phòng đã đóng.');
        return;
      }
      // Refused before it ever opened: the session or the code is not accepted.
      if (!opened && !everJoined) {
        teardown('Không vào được phòng. Hãy thử đăng nhập lại.');
        return;
      }
      attempts += 1;
      if (attempts > MAX_RECONNECT_ATTEMPTS) {
        teardown('Mất kết nối tới phòng. Hãy vào lại.');
        return;
      }
      set({ connection: 'reconnecting' });
      reconnectTimer = window.setTimeout(() => connect(code), reconnectDelay(attempts));
    };
  };

  const enter = (code: string) => {
    const { user } = useAccount.getState();
    if (!code) {
      set({ error: 'Nhập mã phòng hợp lệ, ví dụ AUR-123.' });
      return;
    }
    if (!user) {
      set({ error: 'Hãy đăng nhập để vào phòng.' });
      return;
    }
    const opening = announce;
    teardown(null);
    announce = opening;
    attempts = 0;
    // Noted before the room answers, so a reload while connecting still comes back here.
    remember(code, user.id);
    set({ connection: 'connecting', userId: user.id });
    connect(code);
  };

  /** Sends, or says why it could not. */
  const sendOrWarn = (event: ClientEvent): boolean => {
    const sent = send(event);
    if (!sent) toast(OFFLINE);
    return sent;
  };

  // Coming back to a backgrounded tab: timers were throttled, so re-measure and catch up.
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState !== 'visible' || get().connection !== 'connected') return;
    ping();
    follow(false);
  });

  return {
    connection: 'idle',
    error: null,
    live: null,
    userId: null,
    clockOffset: null,
    detached: false,
    unread: 0,

    open: async (settings) => {
      const { user } = useAccount.getState();
      if (!user) {
        set({ error: 'Hãy đăng nhập để mở phòng.' });
        return;
      }
      set({ connection: 'connecting', error: null });
      const { current } = usePlayer.getState();
      try {
        const code = await createRoom({
          ...settings,
          displayName: displayName(user),
          avatarUrl: useAccount.getState().avatar,
          initialTrack: current ? toRoomTrack(current) : null,
        });
        announce = true;
        enter(code);
      } catch (failure) {
        // One room per host: the server names the room that is already open.
        const body = failure instanceof ApiError ? failure.body : null;
        const existing =
          typeof body === 'object' && body !== null && 'existingCode' in body
            ? body.existingCode
            : null;
        if (typeof existing === 'string') {
          toast('Bạn đang có một phòng mở — đã đưa bạn về phòng đó.');
          enter(existing);
          return;
        }
        set({
          connection: 'idle',
          error: failure instanceof Error ? failure.message : 'Không mở được phòng lúc này.',
        });
      }
    },

    join: (code) => enter(normalizeRoomCode(code)),

    resume: async () => {
      const saved = recall();
      if (!saved || get().connection !== 'idle') return;
      if (useAccount.getState().user?.id !== saved.userId) {
        forget();
        return;
      }
      try {
        await fetchRoom(saved.code);
      } catch (failure) {
        // Closed while this tab was away. A network failure keeps the note for next time.
        if (failure instanceof ApiError && failure.status === 404) forget();
        return;
      }
      if (get().connection === 'idle') enter(saved.code);
    },

    leave: () => teardown(null),

    end: () => {
      const code = get().live?.room.code;
      if (!code) return;
      // Over the socket the server confirms with `room:closed`. Without one, ask over HTTP.
      if (send({ event: 'room:close' })) return;
      api(`/rooms/${encodeURIComponent(code)}`, { method: 'DELETE' }).then(
        () => {
          teardown(null);
          toast('Đã kết thúc phòng.');
        },
        () => toast('Không kết thúc được phòng lúc này.'),
      );
    },

    resync: () => {
      const { live } = get();
      if (!live) return;
      set({ detached: false });
      if (live.playback.track) follow(true);
      else toast('Phòng chưa phát bài nào.');
    },

    addTrack: (track, note = '') => {
      const { live, userId } = get();
      if (!live) return;
      const item = toRoomTrack(track);
      const direct = addsDirectly(live.room, userId);
      const sent = sendOrWarn(
        direct
          ? { event: 'queue:add', data: { track: item } }
          : {
              event: 'recommend:add',
              data: { track: item, note: note.trim().slice(0, MAX_NOTE_LENGTH) },
            },
      );
      // The server announces a queued track in the chat; a suggestion needs saying here.
      if (sent && !direct) toast('Đã gửi đề xuất cho chủ phòng');
    },

    addTracks: (tracks, sourceName) => {
      const { live, userId } = get();
      if (!live || !addsDirectly(live.room, userId)) return;
      const taken = new Set(live.queue.map((track) => track.id));
      const fresh = tracks.filter((track) => {
        if (taken.has(track.id)) return false;
        taken.add(track.id);
        return true;
      });
      if (fresh.length === 0) {
        toast('Những bài này đã có trong hàng chờ phòng');
        return;
      }
      const room = MAX_QUEUE_LENGTH - live.queue.length;
      if (room <= 0) {
        toast('Hàng chờ phòng đã đầy');
        return;
      }
      const batch = fresh.slice(0, room).map(toRoomTrack);
      const sent = sendOrWarn({
        event: 'queue:addBatch',
        data: {
          tracks: batch,
          sourceName: sourceName.trim().slice(0, MAX_ROOM_NAME_LENGTH) || 'Danh sách',
          replace: false,
        },
      });
      if (sent) toast(`Đã gửi ${batch.length} bài vào hàng chờ phòng`);
    },

    removeFromQueue: (trackId) => {
      sendOrWarn({ event: 'queue:remove', data: { trackId } });
    },
    vote: (recommendId) => {
      sendOrWarn({ event: 'recommend:vote', data: { recommendId } });
    },
    approve: (recommendId) => {
      sendOrWarn({ event: 'recommend:approve', data: { recommendId } });
    },
    dismiss: (recommendId) => {
      sendOrWarn({ event: 'recommend:reject', data: { recommendId } });
    },

    say: (text) => {
      const clean = text.trim().slice(0, MAX_CHAT_LENGTH);
      return clean !== '' && sendOrWarn({ event: 'chat:send', data: { text: clean } });
    },

    updateSettings: (patch) => {
      sendOrWarn({ event: 'room:settings', data: patch });
    },
    transferHost: (targetUserId) => {
      sendOrWarn({ event: 'host:transfer', data: { targetUserId } });
    },

    setChatVisible: (visible) => {
      chatVisible = visible;
      if (visible && get().unread > 0) set({ unread: 0 });
    },
  };
});

// Signing out ends the session the room knows this member by.
useAccount.subscribe((account) => {
  if (account.status === 'signed-out' && useRooms.getState().connection !== 'idle') {
    useRooms.getState().leave();
  }
});
