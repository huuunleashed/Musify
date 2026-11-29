/**
 * Announcements from the admins, as listeners receive them. Pure.
 *
 * Maintenance is not a level of its own: the server only accepts four, so a
 * maintenance notice carries a tag in its title (the old app's convention,
 * kept so its notices still read correctly).
 */

export type NoticeLevel = 'info' | 'update' | 'warning' | 'urgent';

export const NOTICE_LEVELS: readonly NoticeLevel[] = ['info', 'update', 'warning', 'urgent'];

export const LEVEL_LABEL: Record<NoticeLevel, string> = {
  info: 'Thông tin',
  update: 'Cập nhật',
  warning: 'Lưu ý',
  urgent: 'Khẩn',
};

export interface Notice {
  id: string;
  title: string;
  message: string;
  level: NoticeLevel;
  /** Milliseconds, or null when the server did not say. */
  createdAt: number | null;
  /** Null for everyone. */
  targetUserId: string | null;
}

export const MAINTENANCE_TAG = '[[maintenance]]';
const TAGS = /\[\[maintenance(?::lock)?\]\]\s*/gi;

type Raw = Record<string, unknown>;

export function parseNotice(raw: unknown): Notice | null {
  if (typeof raw !== 'object' || raw === null) return null;
  const value = raw as Raw;
  if (typeof value.id !== 'string' || !value.id) return null;
  const level = NOTICE_LEVELS.find((known) => known === value.level) ?? 'info';
  const created = typeof value.createdAt === 'string' ? Date.parse(value.createdAt) : Number.NaN;
  return {
    id: value.id,
    title: typeof value.title === 'string' ? value.title : '',
    message: typeof value.message === 'string' ? value.message : '',
    level,
    createdAt: Number.isFinite(created) ? created : null,
    targetUserId: typeof value.targetUserId === 'string' ? value.targetUserId : null,
  };
}

/** The `announcements` list of a server answer; what does not parse is skipped. */
export function parseNotices(raw: unknown): Notice[] {
  const list = (raw as Raw | null)?.announcements;
  if (!Array.isArray(list)) return [];
  return list.map(parseNotice).filter((notice): notice is Notice => notice !== null);
}

export function isMaintenance(notice: Pick<Notice, 'title' | 'message'>): boolean {
  return /\[\[maintenance(?::lock)?\]\]/i.test(`${notice.title}\n${notice.message}`);
}

export function withoutTags(text: string): string {
  return text.replace(TAGS, '').trim();
}

/** The title to show: tags removed, and a fallback for a maintenance notice without one. */
export function noticeTitle(notice: Pick<Notice, 'title' | 'message'>): string {
  const title = withoutTags(notice.title);
  if (title) return title;
  return isMaintenance(notice) ? 'Hệ thống đang bảo trì' : 'Thông báo';
}

/** Marks a title as a maintenance notice (once, however often it is called). */
export function markMaintenance(title: string): string {
  return `${MAINTENANCE_TAG} ${withoutTags(title)}`.trim();
}

/**
 * The year a Conclude notice is about. The server titles them
 * "Musify Conclude · Tổng kết năm 2026 của …" ("Musify Wrap-Up · …" before the
 * rename), or "… · Hành trình âm nhạc của …" for all time, which has no page of
 * its own and so no year.
 */
export function concludeYearOf(notice: Pick<Notice, 'title'>): number | null {
  if (!/^Musify (Conclude|Wrap-Up)/.test(notice.title)) return null;
  const year = /năm (\d{4})/.exec(notice.title)?.[1];
  return year ? Number(year) : null;
}
