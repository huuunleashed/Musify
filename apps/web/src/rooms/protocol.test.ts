import { describe, expect, it } from 'vitest';
import {
  addsDirectly,
  canControl,
  codeFromInvite,
  fromRoomTrack,
  normalizeRoomCode,
  parseServerEvent,
  parseSummary,
  toRoomTrack,
} from './protocol';

const track = {
  id: 'abc',
  title: 'Bài',
  artist: 'Ca sĩ',
  thumbnail: 'https://i/x.jpg',
  duration: 200,
};
const frame = (event: string, data: unknown) => JSON.stringify({ event, data });

describe('room codes', () => {
  it('accepts the ways people type a code', () => {
    expect(normalizeRoomCode('AUR-839')).toBe('AUR-839');
    expect(normalizeRoomCode(' aur-839 ')).toBe('AUR-839');
    expect(normalizeRoomCode('aur839')).toBe('AUR-839');
    expect(normalizeRoomCode('839')).toBe('AUR-839');
    expect(normalizeRoomCode('k7x')).toBe('AUR-K7X');
  });

  it('gives nothing for nothing', () => {
    expect(normalizeRoomCode('')).toBe('');
    expect(normalizeRoomCode(' ?! ')).toBe('');
  });

  it('reads the code out of an invite link', () => {
    expect(codeFromInvite('http://localhost:3100/rooms/AUR-123')).toBe('AUR-123');
    expect(codeFromInvite('https://example.test/rooms/aur-9k2?x=1')).toBe('AUR-9K2');
    expect(codeFromInvite('AUR-555')).toBe('AUR-555');
  });
});

describe('tracks', () => {
  it('survives the trip to the room and back', () => {
    const own = {
      id: 'abc',
      title: 'Bài',
      artist: 'Ca sĩ',
      thumbnail: 'https://i/x.jpg',
      duration: 200,
    };
    expect(fromRoomTrack(toRoomTrack(own))).toEqual(own);
  });

  it('turns unknowns into the wire form and back', () => {
    const own = { id: 'abc', title: 'Bài', artist: 'Ca sĩ', thumbnail: null, duration: null };
    expect(toRoomTrack(own)).toMatchObject({ thumbnail: '', duration: 0 });
    expect(fromRoomTrack(toRoomTrack(own))).toEqual(own);
  });
});

describe('who may do what', () => {
  const room = { hostUserId: 'host', allowGuestControl: false, requireApprovalForRequests: true };

  it('lets only the host control by default', () => {
    expect(canControl(room, 'host')).toBe(true);
    expect(canControl(room, 'guest')).toBe(false);
    expect(canControl(room, null)).toBe(false);
  });

  it('lets everyone control when the host allows it', () => {
    expect(canControl({ ...room, allowGuestControl: true }, 'guest')).toBe(true);
  });

  it('sends a guest track to the queue only when no approval is needed', () => {
    expect(addsDirectly(room, 'guest')).toBe(false);
    expect(addsDirectly(room, 'host')).toBe(true);
    expect(addsDirectly({ ...room, requireApprovalForRequests: false }, 'guest')).toBe(true);
    expect(addsDirectly({ ...room, allowGuestControl: true }, 'guest')).toBe(true);
  });
});

describe('parseServerEvent', () => {
  const snapshot = {
    code: 'AUR-123',
    name: 'Phòng thử',
    isPublic: true,
    allowGuestControl: false,
    requireApprovalForRequests: true,
    hostUserId: 'host',
    hostName: 'Chủ',
    hostAvatarUrl: null,
    createdAt: 1000,
    playback: { track, isPlaying: true, positionSec: 12.5, updatedAt: 2000 },
    queue: [
      { ...track, id: 'q1', addedBy: { id: 'g', name: 'Khách', avatarUrl: null }, addedAt: 1 },
    ],
    history: [{ id: 'h1', track, playedBy: { id: 'host', name: 'Chủ' }, playedAt: 5 }],
    recommendations: [
      {
        id: 'r1',
        track,
        note: 'nghe thử',
        by: { id: 'g', name: 'Khách' },
        votes: ['g', 7],
        voteCount: 1,
        createdAt: 9,
      },
    ],
    members: [{ id: 'host', name: 'Chủ', avatarUrl: null, joinedAt: 1, isHost: true }],
    messages: [{ id: 'm1', type: 'system', user: null, text: 'Chủ đã tạo phòng.', createdAt: 1 }],
    serverNow: 3000,
  };

  it('reads a full snapshot', () => {
    const event = parseServerEvent(frame('room:state', snapshot));
    expect(event?.event).toBe('room:state');
    if (event?.event !== 'room:state') return;
    expect(event.data.code).toBe('AUR-123');
    expect(event.data.playback).toEqual({
      track,
      isPlaying: true,
      positionSec: 12.5,
      updatedAt: 2000,
    });
    expect(event.data.queue[0]).toMatchObject({ id: 'q1', note: '', addedBy: { id: 'g' } });
    expect(event.data.suggestions[0]?.votes).toEqual(['g']);
    expect(event.data.members[0]?.isHost).toBe(true);
    expect(event.data.serverNow).toBe(3000);
  });

  it('refuses a snapshot without the essentials', () => {
    expect(parseServerEvent(frame('room:state', { ...snapshot, code: undefined }))).toBeNull();
    expect(parseServerEvent(frame('room:state', { ...snapshot, playback: 'x' }))).toBeNull();
  });

  it('drops list items that do not hold up and keeps the rest', () => {
    const event = parseServerEvent(
      frame('room:queue', { queue: [{ title: 'no id' }, null, { ...track, id: 'ok' }] }),
    );
    expect(event).toMatchObject({ event: 'room:queue', data: { queue: [{ id: 'ok' }] } });
  });

  it('reads a sync and defaults its flags', () => {
    const event = parseServerEvent(
      frame('room:sync', {
        playback: { track: null, isPlaying: false, positionSec: -4 },
        senderId: 'host',
      }),
    );
    expect(event).toEqual({
      event: 'room:sync',
      data: {
        playback: { track: null, isPlaying: false, positionSec: 0, updatedAt: 0 },
        serverNow: 0,
        senderId: 'host',
        forceSeek: false,
        isHeartbeat: false,
      },
    });
  });

  it('keeps who a chat line is addressed to', () => {
    const event = parseServerEvent(
      frame('chat:new', {
        id: 'm2',
        type: 'user',
        user: { id: 'g', name: 'Khách', avatarUrl: null, isHost: false },
        text: '@Chủ ơi',
        mentions: [{ id: 'host', name: 'Chủ' }],
        createdAt: 4,
      }),
    );
    expect(event).toMatchObject({ event: 'chat:new', data: { type: 'user', mentions: ['host'] } });
  });

  it('treats a user line with no author as a system line', () => {
    const event = parseServerEvent(
      frame('chat:new', { id: 'm3', type: 'user', text: 'x', createdAt: 1 }),
    );
    expect(event).toMatchObject({ data: { type: 'system', user: null } });
  });

  it('marks only an explicit fatal error as fatal', () => {
    expect(parseServerEvent(frame('room:error', { message: 'Đầy', fatal: true }))).toMatchObject({
      data: { message: 'Đầy', fatal: true },
    });
    expect(parseServerEvent(frame('room:error', { message: 'Chậm lại' }))).toMatchObject({
      data: { fatal: false },
    });
  });

  it('ignores what it does not understand', () => {
    expect(parseServerEvent('not json')).toBeNull();
    expect(parseServerEvent('42')).toBeNull();
    expect(parseServerEvent(frame('room:fireworks', {}))).toBeNull();
    expect(parseServerEvent(frame('room:members', { members: [] }))).toBeNull();
  });
});

describe('parseSummary', () => {
  it('reads a lobby row', () => {
    const summary = parseSummary({
      code: 'AUR-777',
      name: 'Tối thứ sáu',
      isPublic: true,
      allowGuestControl: true,
      requireApprovalForRequests: false,
      hostUserId: 'host',
      hostName: 'Chủ',
      memberCount: 3,
      membersPreview: [{ id: 'host', name: 'Chủ', avatarUrl: null }],
      track: null,
      isPlaying: false,
      createdAt: 1,
    });
    expect(summary).toMatchObject({ code: 'AUR-777', memberCount: 3, track: null });
  });

  it('refuses something that is not a room', () => {
    expect(parseSummary(null)).toBeNull();
    expect(parseSummary({ name: 'x' })).toBeNull();
  });
});
