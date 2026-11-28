import { describe, expect, it } from 'vitest';
import { MAX_MESSAGES, type ChatMessage, type RoomSnapshot, type Suggestion } from './protocol';
import { fromSnapshot, rankSuggestions, reduce, withoutBlips } from './state';

const track = { id: 'a', title: 'T', artist: 'A', thumbnail: '', duration: 200 };
const person = (id: string) => ({ id, name: id.toUpperCase(), avatarUrl: null });
const member = (id: string, isHost = false) => ({ ...person(id), joinedAt: 1, isHost });
const line = (id: string): ChatMessage => ({
  id,
  type: 'system',
  user: null,
  text: id,
  mentions: [],
  createdAt: 1,
});
const suggestion = (id: string, votes: string[], createdAt: number): Suggestion => ({
  id,
  track: { ...track, id },
  note: '',
  by: person('g'),
  votes,
  createdAt,
});

const snapshot: RoomSnapshot = {
  code: 'AUR-123',
  name: 'Phòng thử',
  isPublic: true,
  allowGuestControl: false,
  requireApprovalForRequests: true,
  hostUserId: 'host',
  hostName: 'HOST',
  createdAt: 1,
  playback: { track, isPlaying: true, positionSec: 0, updatedAt: 1 },
  queue: [],
  history: [],
  suggestions: [],
  members: [member('host', true), member('g')],
  messages: [line('m1')],
  serverNow: 5,
};

describe('fromSnapshot', () => {
  it('separates what the room is from what is in it', () => {
    const state = fromSnapshot(snapshot);
    expect(state.room).toEqual({
      code: 'AUR-123',
      name: 'Phòng thử',
      isPublic: true,
      allowGuestControl: false,
      requireApprovalForRequests: true,
      hostUserId: 'host',
      hostName: 'HOST',
      createdAt: 1,
    });
    expect(state.members).toHaveLength(2);
  });
});

describe('reduce', () => {
  const state = fromSnapshot(snapshot);

  it('moves the host when the members list says so', () => {
    const next = reduce(state, {
      event: 'room:members',
      data: { hostUserId: 'g', members: [member('g', true)] },
    });
    expect(next.room.hostUserId).toBe('g');
    expect(next.room.hostName).toBe('G');
    expect(next.members).toHaveLength(1);
  });

  it('applies settings without touching who the host is', () => {
    const next = reduce(state, {
      event: 'room:settings',
      data: {
        name: 'Mới',
        isPublic: false,
        allowGuestControl: true,
        requireApprovalForRequests: false,
      },
    });
    expect(next.room).toMatchObject({
      name: 'Mới',
      isPublic: false,
      hostUserId: 'host',
      code: 'AUR-123',
    });
  });

  it('takes the room’s playback from a sync', () => {
    const playback = { track: null, isPlaying: false, positionSec: 0, updatedAt: 9 };
    const next = reduce(state, {
      event: 'room:sync',
      data: { playback, serverNow: 9, senderId: 'host', forceSeek: false, isHeartbeat: true },
    });
    expect(next.playback).toBe(playback);
  });

  it('appends a chat line once', () => {
    const once = reduce(state, { event: 'chat:new', data: line('m2') });
    expect(once.messages.map((message) => message.id)).toEqual(['m1', 'm2']);
    expect(reduce(once, { event: 'chat:new', data: line('m2') })).toBe(once);
  });

  it('keeps only the latest lines', () => {
    let next = state;
    for (let index = 0; index < MAX_MESSAGES + 10; index += 1) {
      next = reduce(next, { event: 'chat:new', data: line(`x${index}`) });
    }
    expect(next.messages).toHaveLength(MAX_MESSAGES);
    expect(next.messages.at(-1)?.id).toBe(`x${MAX_MESSAGES + 9}`);
  });

  it('leaves the room alone for events that are not about its state', () => {
    expect(reduce(state, { event: 'pong', data: { serverNow: 1 } })).toBe(state);
    expect(reduce(state, { event: 'room:error', data: { message: 'x', fatal: false } })).toBe(
      state,
    );
  });
});

describe('withoutBlips', () => {
  const system = (id: string, text: string, createdAt: number): ChatMessage => ({
    ...line(id),
    text,
    createdAt,
  });

  it('drops a member leaving and coming straight back', () => {
    const shown = withoutBlips([
      system('1', 'An đã tham gia phòng.', 0),
      system('2', 'An đã rời phòng.', 10_000),
      system('3', 'An đã tham gia phòng.', 12_000),
      system('4', 'An đã rời phòng.', 20_000),
      system('5', 'An đã tham gia phòng.', 21_000),
    ]);
    expect(shown.map((message) => message.id)).toEqual(['1']);
  });

  it('keeps a real departure', () => {
    const messages = [
      system('1', 'An đã rời phòng.', 0),
      system('2', 'Bình đã tham gia phòng.', 1000),
      system('3', 'An đã tham gia phòng.', 2000),
    ];
    expect(withoutBlips(messages)).toEqual(messages);
  });

  it('keeps a return after a long absence', () => {
    const messages = [
      system('1', 'An đã rời phòng.', 0),
      system('2', 'An đã tham gia phòng.', 600_000),
    ];
    expect(withoutBlips(messages)).toEqual(messages);
  });

  it('never touches what people wrote', () => {
    const said: ChatMessage = {
      id: '2',
      type: 'user',
      user: { id: 'a', name: 'An', avatarUrl: null, isHost: false },
      text: 'An đã tham gia phòng.',
      mentions: [],
      createdAt: 1000,
    };
    const messages = [system('1', 'An đã rời phòng.', 0), said];
    expect(withoutBlips(messages)).toEqual(messages);
  });
});

describe('rankSuggestions', () => {
  it('puts the most wanted first and the longest waiting ahead among equals', () => {
    const ranked = rankSuggestions([
      suggestion('late', ['a'], 30),
      suggestion('popular', ['a', 'b'], 20),
      suggestion('early', ['a'], 10),
    ]);
    expect(ranked.map((item) => item.id)).toEqual(['popular', 'early', 'late']);
  });
});
