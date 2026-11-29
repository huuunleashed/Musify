import { describe, expect, it } from 'vitest';
import {
  deviceLabel,
  displayName,
  initials,
  parseSessions,
  parseUser,
  registrationProblem,
} from './model';

describe('displayName', () => {
  it('prefers full name, then username, then the e-mail prefix', () => {
    expect(displayName({ id: '1', full_name: ' Nguyễn Văn A ', user_name: 'nva' })).toBe(
      'Nguyễn Văn A',
    );
    expect(displayName({ id: '1', full_name: '  ', user_name: 'nva' })).toBe('nva');
    expect(displayName({ id: '1', email: 'someone@example.test' })).toBe('someone');
    expect(displayName({ id: '1' })).toBe('Người dùng Musify');
  });
});

describe('initials', () => {
  it('takes the first letters of the first and last words', () => {
    expect(initials('Nguyễn Văn An')).toBe('NA');
    expect(initials('đen')).toBe('Đ');
    expect(initials('  ')).toBe('?');
  });
});

describe('parseUser', () => {
  it('keeps known string fields and drops everything else', () => {
    expect(
      parseUser({ id: 'admin:owner', user_name: 'owner', role: 'admin', email: 5, secret: 'x' }),
    ).toEqual({
      id: 'admin:owner',
      user_name: 'owner',
      role: 'admin',
      email: null,
      full_name: null,
    });
  });

  it('rejects anything without a string id', () => {
    expect(parseUser(null)).toBeNull();
    expect(parseUser('user')).toBeNull();
    expect(parseUser({ id: 7 })).toBeNull();
    expect(parseUser({ id: '' })).toBeNull();
  });
});

describe('registrationProblem', () => {
  const valid = { email: 'a@b.vn', fullName: 'An', password: '12345678', note: '' };

  it('accepts a complete form', () => {
    expect(registrationProblem(valid)).toBeNull();
  });

  it('reports the first problem in field order', () => {
    expect(registrationProblem({ ...valid, fullName: ' ', email: 'nope' })).toContain('tên');
    expect(registrationProblem({ ...valid, email: 'nope' })).toContain('e-mail');
    expect(registrationProblem({ ...valid, password: 'short' })).toContain('8');
  });
});

describe('deviceLabel', () => {
  it('names the browser and the system, Edge before the Chrome it claims to be', () => {
    expect(
      deviceLabel(
        'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0 Safari/537.36 Edg/141.0',
      ),
    ).toBe('Edge trên Windows');
    expect(
      deviceLabel(
        'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1',
      ),
    ).toBe('Safari trên iOS');
    expect(
      deviceLabel(
        'Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 Chrome/141.0 Mobile Safari/537.36',
      ),
    ).toBe('Chrome trên Android');
    expect(deviceLabel('')).toBe('Thiết bị không rõ');
  });
});

describe('parseSessions', () => {
  it('reads devices and marks this one', () => {
    const [current, other] = parseSessions({
      sessions: [
        {
          id: 'a',
          userAgent: 'Firefox/140.0 (X11; Linux x86_64)',
          current: true,
          lastUsedAt: '2026-11-29T01:00:00.000Z',
        },
        { id: 'b', userAgent: '' },
        { userAgent: 'no id' },
      ],
    });
    expect(current).toMatchObject({ id: 'a', label: 'Firefox trên Linux', current: true });
    expect(current?.lastUsedAt).toBe(Date.parse('2026-11-29T01:00:00.000Z'));
    expect(other?.current).toBe(false);
    expect(parseSessions(null)).toEqual([]);
  });
});
