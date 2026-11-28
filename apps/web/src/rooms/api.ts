/** The HTTP side of Listen Together. Everything live goes over the socket (`store.ts`). */

import { api } from '@/lib/api';
import {
  parseSummaries,
  parseSummary,
  type RoomSettings,
  type RoomSummary,
  type RoomTrack,
} from './protocol';

/** Public rooms, busiest first. */
export async function fetchRooms(signal?: AbortSignal): Promise<RoomSummary[]> {
  const body = await api<{ rooms?: unknown }>('/rooms', { signal });
  return parseSummaries(body.rooms);
}

/** One room by code, public or not. Rejects with the server's 404 when it has closed. */
export async function fetchRoom(code: string, signal?: AbortSignal): Promise<RoomSummary> {
  const body = await api<{ room?: unknown }>(`/rooms/${encodeURIComponent(code)}`, { signal });
  const room = parseSummary(body.room);
  if (!room) throw new Error('Máy chủ trả về thông tin phòng không hợp lệ.');
  return room;
}

export interface NewRoom extends RoomSettings {
  /** The name the host goes by in the room. */
  displayName: string;
  /** The host's picture on this server, if they have one. */
  avatarUrl: string | null;
  /** What the host is listening to, so the room does not open silent. */
  initialTrack: RoomTrack | null;
}

/** Opens a room and resolves to its code. A host can only have one room at a time. */
export async function createRoom(room: NewRoom): Promise<string> {
  const body = await api<{ code?: unknown }>('/rooms', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(room),
  });
  if (typeof body.code !== 'string') throw new Error('Máy chủ không trả về mã phòng.');
  return body.code;
}
