import { describe, expect, it } from 'vitest';
import { displayName, initials, parseUser, registrationProblem } from './model';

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
