/** The signed-in person, as the server describes them. */
export interface AccountUser {
  id: string;
  email?: string | null;
  user_name?: string | null;
  full_name?: string | null;
  role?: string | null;
}

/** The name to show: full name, then username, then the part of the e-mail before the @. */
export function displayName(user: AccountUser): string {
  const pick = (value: string | null | undefined) => value?.trim() ?? '';
  return (
    pick(user.full_name) ||
    pick(user.user_name) ||
    pick(user.email).split('@')[0] ||
    'Người dùng Musify'
  );
}

/** Up to two letters for an avatar: first letters of the first and last word. */
export function initials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  // By grapheme, so a letter with combining marks stays one letter.
  const segmenter = new Intl.Segmenter('vi', { granularity: 'grapheme' });
  const firstLetter = (word: string | undefined) =>
    word ? (segmenter.segment(word)[Symbol.iterator]().next().value?.segment ?? '') : '';
  const last = words.length > 1 ? firstLetter(words.at(-1)) : '';
  return (firstLetter(words[0]) + last).toLocaleUpperCase('vi') || '?';
}

/**
 * Checks a server response before trusting it as a user. Anything that does
 * not at least carry a string id is rejected.
 */
export function parseUser(raw: unknown): AccountUser | null {
  if (typeof raw !== 'object' || raw === null) return null;
  const value = raw as Record<string, unknown>;
  if (typeof value.id !== 'string' || !value.id) return null;
  const text = (field: unknown) => (typeof field === 'string' ? field : null);
  return {
    id: value.id,
    email: text(value.email),
    user_name: text(value.user_name),
    full_name: text(value.full_name),
    role: text(value.role),
  };
}

export interface RegistrationInput {
  email: string;
  fullName: string;
  password: string;
  note: string;
}

export const MIN_PASSWORD_LENGTH = 8;

/** First problem with a registration form, in the order the fields appear, or null. */
export function registrationProblem(input: RegistrationInput): string | null {
  if (input.fullName.trim().length < 2) return 'Nhập tên hiển thị của bạn.';
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(input.email.trim()))
    return 'Nhập một địa chỉ e-mail hợp lệ.';
  if (input.password.length < MIN_PASSWORD_LENGTH) {
    return `Mật khẩu cần ít nhất ${MIN_PASSWORD_LENGTH} ký tự.`;
  }
  return null;
}
