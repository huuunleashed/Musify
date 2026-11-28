/** What a member knows about the room they are in, and how each server event changes it. */

import {
  MAX_MESSAGES,
  type ChatMessage,
  type HistoryEntry,
  type Member,
  type Playback,
  type QueuedTrack,
  type RoomInfo,
  type RoomSnapshot,
  type ServerEvent,
  type Suggestion,
} from './protocol';

export interface RoomState {
  room: RoomInfo;
  playback: Playback;
  queue: QueuedTrack[];
  history: HistoryEntry[];
  suggestions: Suggestion[];
  members: Member[];
  messages: ChatMessage[];
}

export function fromSnapshot(snapshot: RoomSnapshot): RoomState {
  const { playback, queue, history, suggestions, members, messages } = snapshot;
  const room: RoomInfo = {
    code: snapshot.code,
    name: snapshot.name,
    isPublic: snapshot.isPublic,
    allowGuestControl: snapshot.allowGuestControl,
    requireApprovalForRequests: snapshot.requireApprovalForRequests,
    hostUserId: snapshot.hostUserId,
    hostName: snapshot.hostName,
    createdAt: snapshot.createdAt,
  };
  return { room, playback, queue, history, suggestions, members, messages };
}

/** Most votes first; between equals, the one that has waited longest. */
export function rankSuggestions(suggestions: readonly Suggestion[]): Suggestion[] {
  return [...suggestions].sort(
    (a, b) => b.votes.length - a.votes.length || a.createdAt - b.createdAt,
  );
}

const LEFT = /^(.+) đã rời phòng\.$/;
/** A connection that drops and comes back within this long is not worth two chat lines. */
const BLIP_MS = 60_000;

/**
 * The conversation without reconnect noise. The server writes "A left" and
 * "A joined" every time A's connection drops and returns — a reload, a tunnel,
 * a phone waking up — which can bury what people actually said.
 */
export function withoutBlips(messages: readonly ChatMessage[]): ChatMessage[] {
  const kept: ChatMessage[] = [];
  for (const message of messages) {
    const previous = kept.at(-1);
    const name = previous?.type === 'system' ? LEFT.exec(previous.text)?.[1] : undefined;
    if (
      name !== undefined &&
      previous &&
      message.type === 'system' &&
      message.text === `${name} đã tham gia phòng.` &&
      message.createdAt - previous.createdAt < BLIP_MS
    ) {
      kept.pop();
      continue;
    }
    kept.push(message);
  }
  return kept;
}

/** Applies one event. Events that do not change the room's state return it untouched. */
export function reduce(state: RoomState, event: ServerEvent): RoomState {
  switch (event.event) {
    case 'room:state':
      return fromSnapshot(event.data);
    case 'room:sync':
      return { ...state, playback: event.data.playback };
    case 'room:queue':
      return { ...state, queue: event.data.queue };
    case 'room:history':
      return { ...state, history: event.data.history };
    case 'room:recommendations':
      return { ...state, suggestions: rankSuggestions(event.data.suggestions) };
    case 'room:members': {
      const { hostUserId, members } = event.data;
      const host = members.find((member) => member.id === hostUserId);
      return {
        ...state,
        members,
        room: { ...state.room, hostUserId, hostName: host?.name ?? state.room.hostName },
      };
    }
    case 'room:settings':
      return { ...state, room: { ...state.room, ...event.data } };
    case 'chat:new':
      // A reconnect replays the snapshot, so a line may arrive twice.
      return state.messages.some((message) => message.id === event.data.id)
        ? state
        : { ...state, messages: [...state.messages, event.data].slice(-MAX_MESSAGES) };
    case 'room:closed':
    case 'room:error':
    case 'pong':
      return state;
  }
}
