import { describe, expect, it } from 'vitest';
import {
  addressOf,
  changesFrom,
  formatBytes,
  formatHours,
  formatUptime,
  matchesSearch,
  nameOf,
  parseAnnouncements,
  parseDashboard,
  parseUsers,
} from './model';

describe('editing', () => {
  it('sends only what changed', () => {
    const before = { fullName: 'A', email: 'a@x.vn', role: 'user', status: 'approved' };
    expect(changesFrom(before, { ...before, fullName: 'B' })).toEqual({ fullName: 'B' });
    expect(changesFrom(before, before)).toEqual({});
  });

  it('shows the owner by its sign-in name, others by address', () => {
    expect(addressOf({ email: '', username: 'admin' })).toBe('Đăng nhập bằng tên: admin');
    expect(addressOf({ email: 'a@x.vn', username: '' })).toBe('a@x.vn');
  });
});

describe('parsing', () => {
  it('reads users and drops rows without an id', () => {
    const users = parseUsers({
      users: [
        {
          id: 'u1',
          email: 'huu@example.com',
          fullName: 'Hữu',
          role: 'admin',
          status: 'suspended',
          createdAt: '2026-11-01T00:00:00.000Z',
          totalPlays: 12,
          totalHours: 0.5,
        },
        { email: 'nobody@example.com' },
      ],
    });
    expect(users).toHaveLength(1);
    expect(users[0]).toMatchObject({
      id: 'u1',
      role: 'admin',
      status: 'suspended',
      totalPlays: 12,
      createdAt: Date.parse('2026-11-01T00:00:00.000Z'),
      avatarUrl: null,
    });
  });

  it('reads the dashboard, whose rows name the user `userId`', () => {
    const dashboard = parseDashboard({
      syncedAt: '2026-11-28T09:00:00.000Z',
      summary: { totalUsers: 2, pendingRequests: 1, totalPlays: -3 },
      perUserStats: [{ userId: 'u1', fullName: 'A', status: 'approved', totalPlays: 4 }],
    });
    expect(dashboard.summary.totalUsers).toBe(2);
    expect(dashboard.summary.totalPlays).toBe(0);
    expect(dashboard.listeners[0]?.id).toBe('u1');
    expect(dashboard.syncedAt).toBe(Date.parse('2026-11-28T09:00:00.000Z'));
  });

  it('marks the owner and keeps only the server’s own picture addresses', () => {
    const [owner, member] = parseUsers({
      users: [
        { id: 'o', username: 'admin', isOwner: true, avatarUrl: '/api/avatars/o?v=5' },
        { id: 'm', email: 'm@example.com', avatarUrl: 'https://evil.example/x.png' },
      ],
    });
    expect(owner).toMatchObject({ isOwner: true, username: 'admin', email: '' });
    expect(owner?.avatarUrl).toBe('/api/avatars/o?v=5');
    expect(member?.isOwner).toBe(false);
    expect(member?.avatarUrl).toBeNull();
  });

  it('reads announcements and treats a missing flag as active', () => {
    expect(
      parseAnnouncements({
        announcements: [{ id: 'a', title: 'T', message: 'M', level: 'nope', readCount: 3 }],
      }),
    ).toEqual([
      {
        id: 'a',
        title: 'T',
        message: 'M',
        level: 'info',
        targetUserId: null,
        isActive: true,
        createdBy: '',
        createdAt: null,
        readCount: 3,
      },
    ]);
  });
});

describe('search and names', () => {
  it('ignores case and accents', () => {
    const user = { fullName: 'Huỳnh Quốc Hữu', email: 'huu@example.com' };
    expect(matchesSearch(user, 'quoc huu')).toBe(true);
    expect(matchesSearch(user, 'HUYNH')).toBe(true);
    expect(matchesSearch(user, 'đen')).toBe(false);
    expect(matchesSearch({ fullName: 'Đen Vâu', email: '' }, 'den')).toBe(true);
    expect(matchesSearch(user, '   ')).toBe(true);
  });

  it('falls back to the e-mail for a nameless account', () => {
    expect(nameOf({ fullName: ' ', email: 'minh@example.com' })).toBe('minh');
  });
});

describe('formatting', () => {
  it('says hours and minutes the way people do', () => {
    expect(formatHours(0)).toBe('0 phút');
    expect(formatHours(0.25)).toBe('15 phút');
    expect(formatHours(12.46)).toBe('12,5 giờ');
  });

  it('sizes in binary units', () => {
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1536)).toBe('1,5 KB');
    expect(formatBytes(2 * 1024 ** 3)).toBe('2 GB');
  });

  it('reads an uptime', () => {
    expect(formatUptime(59)).toBe('0 phút');
    expect(formatUptime(3 * 3600 + 120)).toBe('3 giờ 2 phút');
    expect(formatUptime(2 * 86400 + 3600)).toBe('2 ngày 1 giờ');
  });
});
