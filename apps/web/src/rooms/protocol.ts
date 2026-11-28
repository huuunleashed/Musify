/**
 * The Listen Together wire format (docs/api-contract.md, "Listen Together").
 *
 * Everything that arrives from the socket goes through `parseServerEvent`
 * before the app trusts it: a malformed or unknown message is dropped, never
 * half-applied.
 */

import type { Track } from '@/lib/api';

export interface RoomTrack {
  id: string;
  title: string;
  artist: string;
  /** Empty when unknown. */
  thumbnail: string;
  /** Seconds; 0 when unknown. */
  duration: number;
}

export interface Person {
  id: string;
  name: string;
  avatarUrl: string | null;
}

export interface Member extends Person {
  joinedAt: number;
  isHost: boolean;
}

export interface QueuedTrack extends RoomTrack {
  addedBy: Person | null;
  note: string;
}

export interface HistoryEntry {
  id: string;
  track: RoomTrack;
  playedBy: Person | null;
  playedAt: number;
}

/** A track a guest asked for, waiting for the host. */
export interface Suggestion {
  id: string;
  track: RoomTrack;
  note: string;
  by: Person | null;
  /** Ids of the members who voted for it. */
  votes: string[];
  createdAt: number;
}

export interface ChatMessage {
  id: string;
  /** `system` lines are written by the server ("A joined the room"). */
  type: 'system' | 'user';
  user: (Person & { isHost: boolean }) | null;
  text: string;
  /** Ids of the members the message is addressed to. */
  mentions: string[];
  createdAt: number;
}

export interface Playback {
  track: RoomTrack | null;
  isPlaying: boolean;
  /** Where the track was at `updatedAt`. */
  positionSec: number;
  /** Server clock, epoch ms. */
  updatedAt: number;
}

export interface RoomSettings {
  name: string;
  isPublic: boolean;
  /** Everyone may play, pause, seek and skip, not only the host. */
  allowGuestControl: boolean;
  /** Guests' tracks wait for the host's approval instead of joining the queue. */
  requireApprovalForRequests: boolean;
}

export interface RoomInfo extends RoomSettings {
  code: string;
  hostUserId: string;
  hostName: string;
  createdAt: number;
}

/** A room as the lobby lists it. */
export interface RoomSummary extends RoomInfo {
  memberCount: number;
  membersPreview: Person[];
  track: RoomTrack | null;
  isPlaying: boolean;
}

export interface RoomSnapshot extends RoomInfo {
  playback: Playback;
  queue: QueuedTrack[];
  history: HistoryEntry[];
  suggestions: Suggestion[];
  members: Member[];
  messages: ChatMessage[];
  serverNow: number;
}

export type ServerEvent =
  | { event: 'room:state'; data: RoomSnapshot }
  | {
      event: 'room:sync';
      data: {
        playback: Playback;
        serverNow: number;
        senderId: string;
        forceSeek: boolean;
        isHeartbeat: boolean;
      };
    }
  | { event: 'room:queue'; data: { queue: QueuedTrack[] } }
  | { event: 'room:history'; data: { history: HistoryEntry[] } }
  | { event: 'room:recommendations'; data: { suggestions: Suggestion[] } }
  | { event: 'room:members'; data: { hostUserId: string; members: Member[] } }
  | { event: 'room:settings'; data: RoomSettings }
  | { event: 'chat:new'; data: ChatMessage }
  | { event: 'room:closed'; data: { reason: string } }
  | { event: 'room:error'; data: { message: string; fatal: boolean } }
  | { event: 'pong'; data: { serverNow: number } };

interface PlaybackReport {
  track: RoomTrack | null;
  isPlaying: boolean;
  positionSec: number;
  forceSeek?: boolean;
}

export type ClientEvent =
  | { event: 'ping' }
  | { event: 'playback:update' | 'playback:heartbeat'; data: PlaybackReport }
  | { event: 'queue:add'; data: { track: RoomTrack } }
  | { event: 'queue:addBatch'; data: { tracks: RoomTrack[]; sourceName: string; replace: boolean } }
  | { event: 'queue:remove'; data: { trackId: string } }
  | { event: 'recommend:add'; data: { track: RoomTrack; note: string } }
  | {
      event: 'recommend:vote' | 'recommend:approve' | 'recommend:reject';
      data: { recommendId: string };
    }
  | { event: 'chat:send'; data: { text: string } }
  | { event: 'room:settings'; data: Partial<RoomSettings> }
  | { event: 'host:transfer'; data: { targetUserId: string } }
  | { event: 'room:close' };

export const MAX_CHAT_LENGTH = 300;
export const MAX_NOTE_LENGTH = 120;
export const MAX_ROOM_NAME_LENGTH = 80;
/** The shared queue holds this many tracks; a longer list is cut to fit. */
export const MAX_QUEUE_LENGTH = 500;
/** The server keeps this many chat lines; so does the client. */
export const MAX_MESSAGES = 80;

// --- Tracks ------------------------------------------------------------------

export function toRoomTrack(track: Track): RoomTrack {
  return {
    id: track.id,
    title: track.title,
    artist: track.artist,
    thumbnail: track.thumbnail ?? '',
    duration: track.duration ?? 0,
  };
}

export function fromRoomTrack(track: RoomTrack): Track {
  return {
    id: track.id,
    title: track.title,
    artist: track.artist,
    thumbnail: track.thumbnail || null,
    duration: track.duration > 0 ? track.duration : null,
  };
}

// --- Room codes --------------------------------------------------------------

/**
 * Brings what someone typed or pasted to the server's form, `AUR-123`:
 * "aur123", "123" and " AUR-123 " all name the same room. Empty when there is
 * nothing usable.
 */
export function normalizeRoomCode(raw: string): string {
  const cleaned = raw.toUpperCase().replace(/[^A-Z0-9-]/g, '');
  if (!cleaned) return '';
  if (cleaned.startsWith('AUR-')) return cleaned.slice(0, 10);
  if (cleaned.startsWith('AUR') && cleaned.length === 6) return `AUR-${cleaned.slice(3)}`;
  if (/^[A-Z0-9]{3}$/.test(cleaned)) return `AUR-${cleaned}`;
  return cleaned.slice(0, 10);
}

/** The code out of an invite link, or the text itself when it is not a link. */
export function codeFromInvite(text: string): string {
  const match = /\/rooms\/([A-Za-z0-9-]+)/.exec(text);
  return normalizeRoomCode(match?.[1] ?? text);
}

// --- Who may do what ---------------------------------------------------------

type Rules = Pick<RoomInfo, 'hostUserId' | 'allowGuestControl' | 'requireApprovalForRequests'>;

/** May this member play, pause, seek and skip for the whole room? */
export function canControl(room: Rules, userId: string | null): boolean {
  return userId !== null && (room.hostUserId === userId || room.allowGuestControl);
}

/** Does a track this member adds go straight into the queue, or wait for approval? */
export function addsDirectly(room: Rules, userId: string | null): boolean {
  return canControl(room, userId) || !room.requireApprovalForRequests;
}

// --- Reading what the server sent --------------------------------------------

type Json = Record<string, unknown>;

const isObject = (value: unknown): value is Json => typeof value === 'object' && value !== null;
const text = (value: unknown, fallback = ''): string =>
  typeof value === 'string' ? value : fallback;
const number = (value: unknown, fallback = 0): number =>
  typeof value === 'number' && Number.isFinite(value) ? value : fallback;
const flag = (value: unknown): boolean => value === true;

/** Parses each item, dropping the ones that do not hold up. */
function list<T>(value: unknown, parse: (item: unknown) => T | null): T[] {
  if (!Array.isArray(value)) return [];
  const items: T[] = [];
  for (const raw of value) {
    const item = parse(raw);
    if (item !== null) items.push(item);
  }
  return items;
}

function parseTrack(raw: unknown): RoomTrack | null {
  if (!isObject(raw) || typeof raw.id !== 'string' || !raw.id) return null;
  return {
    id: raw.id,
    title: text(raw.title, 'Không rõ tên bài hát'),
    artist: text(raw.artist, 'Không rõ nghệ sĩ'),
    thumbnail: text(raw.thumbnail),
    duration: Math.max(0, number(raw.duration)),
  };
}

function parsePerson(raw: unknown): Person | null {
  if (!isObject(raw) || typeof raw.id !== 'string' || !raw.id) return null;
  return {
    id: raw.id,
    name: text(raw.name, 'Người dùng Musify'),
    avatarUrl: typeof raw.avatarUrl === 'string' && raw.avatarUrl ? raw.avatarUrl : null,
  };
}

function parseMember(raw: unknown): Member | null {
  const person = parsePerson(raw);
  if (!person || !isObject(raw)) return null;
  return { ...person, joinedAt: number(raw.joinedAt), isHost: flag(raw.isHost) };
}

function parseQueued(raw: unknown): QueuedTrack | null {
  const track = parseTrack(raw);
  if (!track || !isObject(raw)) return null;
  return { ...track, addedBy: parsePerson(raw.addedBy), note: text(raw.note) };
}

function parseHistory(raw: unknown): HistoryEntry | null {
  if (!isObject(raw) || typeof raw.id !== 'string') return null;
  const track = parseTrack(raw.track);
  if (!track) return null;
  return {
    id: raw.id,
    track,
    playedBy: parsePerson(raw.playedBy),
    playedAt: number(raw.playedAt),
  };
}

function parseSuggestion(raw: unknown): Suggestion | null {
  if (!isObject(raw) || typeof raw.id !== 'string') return null;
  const track = parseTrack(raw.track);
  if (!track) return null;
  return {
    id: raw.id,
    track,
    note: text(raw.note),
    by: parsePerson(raw.by),
    votes: list(raw.votes, (vote) => (typeof vote === 'string' ? vote : null)),
    createdAt: number(raw.createdAt),
  };
}

function parseMessage(raw: unknown): ChatMessage | null {
  if (!isObject(raw) || typeof raw.id !== 'string' || typeof raw.text !== 'string') return null;
  const person = parsePerson(raw.user);
  return {
    id: raw.id,
    type: raw.type === 'user' && person ? 'user' : 'system',
    user: person && isObject(raw.user) ? { ...person, isHost: flag(raw.user.isHost) } : null,
    text: raw.text,
    mentions: list(raw.mentions, (mention) =>
      isObject(mention) && typeof mention.id === 'string' ? mention.id : null,
    ),
    createdAt: number(raw.createdAt),
  };
}

function parsePlayback(raw: unknown): Playback | null {
  if (!isObject(raw)) return null;
  return {
    track: parseTrack(raw.track),
    isPlaying: flag(raw.isPlaying),
    positionSec: Math.max(0, number(raw.positionSec)),
    updatedAt: number(raw.updatedAt),
  };
}

function parseSettings(raw: Json): RoomSettings | null {
  if (typeof raw.name !== 'string') return null;
  return {
    name: raw.name,
    isPublic: flag(raw.isPublic),
    allowGuestControl: flag(raw.allowGuestControl),
    requireApprovalForRequests: flag(raw.requireApprovalForRequests),
  };
}

function parseInfo(raw: Json): RoomInfo | null {
  const settings = parseSettings(raw);
  if (!settings || typeof raw.code !== 'string' || typeof raw.hostUserId !== 'string') return null;
  return {
    ...settings,
    code: raw.code,
    hostUserId: raw.hostUserId,
    hostName: text(raw.hostName, 'Người dùng Musify'),
    createdAt: number(raw.createdAt),
  };
}

/** A room from `GET /rooms` or `GET /rooms/:code`. */
export function parseSummary(raw: unknown): RoomSummary | null {
  if (!isObject(raw)) return null;
  const info = parseInfo(raw);
  if (!info) return null;
  return {
    ...info,
    memberCount: Math.max(0, number(raw.memberCount)),
    membersPreview: list(raw.membersPreview, parsePerson),
    track: parseTrack(raw.track),
    isPlaying: flag(raw.isPlaying),
  };
}

export function parseSummaries(raw: unknown): RoomSummary[] {
  return list(raw, parseSummary);
}

function parseSnapshot(raw: Json): RoomSnapshot | null {
  const info = parseInfo(raw);
  const playback = parsePlayback(raw.playback);
  if (!info || !playback) return null;
  return {
    ...info,
    playback,
    queue: list(raw.queue, parseQueued),
    history: list(raw.history, parseHistory),
    suggestions: list(raw.recommendations, parseSuggestion),
    members: list(raw.members, parseMember),
    messages: list(raw.messages, parseMessage),
    serverNow: number(raw.serverNow),
  };
}

/** One frame from the socket, or null when it is not something this client understands. */
export function parseServerEvent(frame: string): ServerEvent | null {
  let message: unknown;
  try {
    message = JSON.parse(frame);
  } catch {
    return null;
  }
  if (!isObject(message) || typeof message.event !== 'string') return null;
  const data = isObject(message.data) ? message.data : {};

  switch (message.event) {
    case 'room:state': {
      const snapshot = parseSnapshot(data);
      return snapshot && { event: 'room:state', data: snapshot };
    }
    case 'room:sync': {
      const playback = parsePlayback(data.playback);
      return (
        playback && {
          event: 'room:sync',
          data: {
            playback,
            serverNow: number(data.serverNow),
            senderId: text(data.senderId),
            forceSeek: flag(data.forceSeek),
            isHeartbeat: flag(data.isHeartbeat),
          },
        }
      );
    }
    case 'room:queue':
      return { event: 'room:queue', data: { queue: list(data.queue, parseQueued) } };
    case 'room:history':
      return { event: 'room:history', data: { history: list(data.history, parseHistory) } };
    case 'room:recommendations':
      return {
        event: 'room:recommendations',
        data: { suggestions: list(data.recommendations, parseSuggestion) },
      };
    case 'room:members':
      return typeof data.hostUserId === 'string'
        ? {
            event: 'room:members',
            data: { hostUserId: data.hostUserId, members: list(data.members, parseMember) },
          }
        : null;
    case 'room:settings': {
      const settings = parseSettings(data);
      return settings && { event: 'room:settings', data: settings };
    }
    case 'chat:new': {
      const chat = parseMessage(data);
      return chat && { event: 'chat:new', data: chat };
    }
    case 'room:closed':
      return {
        event: 'room:closed',
        data: { reason: text(data.reason, 'Chủ phòng đã kết thúc phòng.') },
      };
    case 'room:error':
      return {
        event: 'room:error',
        data: {
          message: text(data.message, 'Đã xảy ra lỗi trong phòng.'),
          fatal: flag(data.fatal),
        },
      };
    case 'pong':
      return { event: 'pong', data: { serverNow: number(data.serverNow) } };
    default:
      return null;
  }
}
