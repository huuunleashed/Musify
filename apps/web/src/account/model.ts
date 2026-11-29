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

/** What the account page shows about the signed-in person beyond who they are. */
export interface Profile {
  username: string | null;
  isOwner: boolean;
  /** The owner's password comes from the server's settings and is changed there. */
  passwordFixed: boolean;
  createdAt: number | null;
}

const timeOf = (value: unknown): number | null => {
  const parsed = typeof value === 'string' ? Date.parse(value) : Number.NaN;
  return Number.isFinite(parsed) ? parsed : null;
};

export function parseProfile(raw: unknown): Profile | null {
  if (typeof raw !== 'object' || raw === null) return null;
  const value = raw as Record<string, unknown>;
  return {
    username: typeof value.username === 'string' ? value.username : null,
    isOwner: value.isOwner === true,
    passwordFixed: value.passwordFixed === true,
    createdAt: timeOf(value.createdAt),
  };
}

/** A device signed in to the account. */
export interface DeviceSession {
  id: string;
  label: string;
  createdAt: number | null;
  lastUsedAt: number | null;
  current: boolean;
}

export function parseSessions(raw: unknown): DeviceSession[] {
  const list = (raw as Record<string, unknown> | null)?.sessions;
  if (!Array.isArray(list)) return [];
  return list.flatMap((item: unknown) => {
    if (typeof item !== 'object' || item === null) return [];
    const row = item as Record<string, unknown>;
    if (typeof row.id !== 'string' || !row.id) return [];
    return [
      {
        id: row.id,
        label: deviceLabel(typeof row.userAgent === 'string' ? row.userAgent : ''),
        createdAt: timeOf(row.createdAt),
        lastUsedAt: timeOf(row.lastUsedAt),
        current: row.current === true,
      },
    ];
  });
}

/** "Chrome trên Windows" from a browser's user agent. Order matters: Edge says it is Chrome too. */
export function deviceLabel(userAgent: string): string {
  const ua = userAgent;
  const browser = (
    [
      [/Edg(A|iOS)?\//, 'Edge'],
      [/OPR\/|Opera/, 'Opera'],
      [/SamsungBrowser\//, 'Samsung Internet'],
      [/Firefox\/|FxiOS\//, 'Firefox'],
      [/CriOS\/|Chrome\//, 'Chrome'],
      [/Safari\//, 'Safari'],
    ] as const
  ).find(([pattern]) => pattern.test(ua))?.[1];
  const system = (
    [
      [/iPhone|iPad|iPod/, 'iOS'],
      [/Android/, 'Android'],
      [/CrOS/, 'ChromeOS'],
      [/Windows/, 'Windows'],
      [/Mac OS X|Macintosh/, 'macOS'],
      [/Linux/, 'Linux'],
    ] as const
  ).find(([pattern]) => pattern.test(ua))?.[1];
  if (browser && system) return `${browser} trên ${system}`;
  return browser ?? system ?? 'Thiết bị không rõ';
}
