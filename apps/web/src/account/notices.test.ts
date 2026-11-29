import { describe, expect, it } from 'vitest';
import {
  isMaintenance,
  markMaintenance,
  noticeTitle,
  parseNotice,
  parseNotices,
  withoutTags,
  concludeYearOf,
} from './notices';

describe('parseNotice', () => {
  it('reads a server row and falls back to info for an unknown level', () => {
    expect(
      parseNotice({
        id: 'n1',
        title: 'Xin chào',
        message: 'Nội dung',
        level: 'maintenance',
        createdAt: '2026-11-28T08:00:00.000Z',
        targetUserId: null,
      }),
    ).toEqual({
      id: 'n1',
      title: 'Xin chào',
      message: 'Nội dung',
      level: 'info',
      createdAt: Date.parse('2026-11-28T08:00:00.000Z'),
      targetUserId: null,
    });
  });

  it('skips rows without an id', () => {
    expect(parseNotices({ announcements: [{ title: 'x' }, { id: 'a', level: 'urgent' }] })).toEqual(
      [{ id: 'a', title: '', message: '', level: 'urgent', createdAt: null, targetUserId: null }],
    );
    expect(parseNotices(null)).toEqual([]);
  });
});

describe('maintenance', () => {
  it('is recognised by its tag, with or without the old lock variant', () => {
    expect(isMaintenance({ title: '[[maintenance]] Nâng cấp', message: '' })).toBe(true);
    expect(isMaintenance({ title: 'Nâng cấp', message: '[[maintenance:lock]]' })).toBe(true);
    expect(isMaintenance({ title: 'Nâng cấp', message: '' })).toBe(false);
  });

  it('shows without its tags, and with a title even when it had none', () => {
    expect(withoutTags('[[maintenance:lock]] Bảo trì tối nay')).toBe('Bảo trì tối nay');
    expect(noticeTitle({ title: '[[maintenance]]', message: '' })).toBe('Hệ thống đang bảo trì');
  });

  it('is tagged once', () => {
    expect(markMaintenance(markMaintenance('Bảo trì'))).toBe('[[maintenance]] Bảo trì');
  });
});

describe('concludeYearOf', () => {
  it('finds the year of a Conclude notice, old titles included', () => {
    expect(concludeYearOf({ title: 'Musify Conclude · Tổng kết năm 2026 của Hữu' })).toBe(2026);
    expect(concludeYearOf({ title: 'Musify Wrap-Up · Tổng kết năm 2025 của Hữu' })).toBe(2025);
    expect(concludeYearOf({ title: 'Musify Wrap-Up · Hành trình âm nhạc của Hữu' })).toBeNull();
    expect(concludeYearOf({ title: 'Cập nhật năm 2026' })).toBeNull();
  });
});
