import { describe, expect, it } from 'vitest';
import { completeMention, mentionAt, mentionCandidates } from './mentions';
import type { Member } from './protocol';

const member = (id: string, name: string): Member => ({
  id,
  name,
  avatarUrl: null,
  joinedAt: 0,
  isHost: false,
});

const room = [
  member('me', 'Hữu'),
  member('a', 'Người Nghe Thử'),
  member('b', 'Khách Thử'),
  member('c', 'Nga'),
];

describe('mentionAt', () => {
  it('finds a mention being typed at the caret', () => {
    expect(mentionAt('@Ng', 3)).toEqual({ start: 0, query: 'Ng' });
    expect(mentionAt('chào @Kh', 8)).toEqual({ start: 5, query: 'Kh' });
    expect(mentionAt('@', 1)).toEqual({ start: 0, query: '' });
  });

  it('follows a name with spaces in it', () => {
    expect(mentionAt('ơi @Người Nghe', 14)).toEqual({ start: 3, query: 'Người Nghe' });
  });

  it('only looks at what is before the caret', () => {
    expect(mentionAt('@Nga ơi', 2)).toEqual({ start: 0, query: 'N' });
    expect(mentionAt('xin chào @Nga', 4)).toBeNull();
  });

  it('leaves e-mail addresses and stray signs alone', () => {
    expect(mentionAt('gửi a@b.c', 9)).toBeNull();
    expect(mentionAt('giá 5@ nhé', 6)).toBeNull();
    expect(mentionAt('@ rồi sao', 9)).toBeNull();
    expect(mentionAt('không có gì', 5)).toBeNull();
  });
});

describe('mentionCandidates', () => {
  it('offers everyone else before anything is typed', () => {
    expect(mentionCandidates(room, '', 'me').map((item) => item.id)).toEqual(['a', 'b', 'c']);
  });

  it('ignores tone marks and case, and puts names that start with it first', () => {
    expect(mentionCandidates(room, 'ng', 'me').map((item) => item.id)).toEqual(['a', 'c']);
    expect(mentionCandidates(room, 'THU', 'me').map((item) => item.id)).toEqual(['a', 'b']);
    expect(mentionCandidates(room, 'khach', 'me').map((item) => item.id)).toEqual(['b']);
  });

  it('never offers the listener themself', () => {
    expect(mentionCandidates(room, 'huu', 'me')).toEqual([]);
  });

  it('offers nothing once a name is written out and followed by a space', () => {
    expect(mentionCandidates(room, 'Khách Thử ', 'me')).toEqual([]);
    expect(mentionCandidates(room, 'nga ', 'me')).toEqual([]);
    // Still typing a name that happens to be complete: keep offering it.
    expect(mentionCandidates(room, 'Nga', 'me').map((item) => item.id)).toEqual(['c']);
    // A space inside a longer name is not the end of it.
    expect(mentionCandidates(room, 'Người ', 'me').map((item) => item.id)).toEqual(['a']);
  });

  it('keeps the list short', () => {
    expect(mentionCandidates(room, '', 'me', 2)).toHaveLength(2);
  });
});

describe('completeMention', () => {
  it('writes the whole name and puts the caret after it', () => {
    const draft = { start: 5, query: 'Kh' };
    expect(completeMention('chào @Kh', draft, 8, 'Khách Thử')).toEqual({
      text: 'chào @Khách Thử ',
      caret: 16,
    });
  });

  it('keeps what came after the caret, without doubling the space', () => {
    const draft = { start: 0, query: 'Ng' };
    expect(completeMention('@Ng ơi mở nhạc đi', draft, 3, 'Nga')).toEqual({
      text: '@Nga ơi mở nhạc đi',
      caret: 5,
    });
  });
});
