/**
 * What the admin pages show, read defensively from the server's answers.
 * Pure. Shapes are in docs/api-contract.md (Admin).
 */

import { NOTICE_LEVELS, type NoticeLevel } from '@/account/notices';
import { pictureUrl } from '@/account/avatar';

export type UserStatus = 'approved' | 'pending' | 'rejected' | 'suspended';
export type UserRole = 'admin' | 'user';

export const STATUS_LABEL: Record<UserStatus, string> = {
  approved: 'Hoạt động',
  pending: 'Chờ duyệt',
  rejected: 'Đã từ chối',
  suspended: 'Tạm khóa',
};

const STATUSES = Object.keys(STATUS_LABEL) as UserStatus[];

export interface ManagedUser {
  id: string;
  /** Empty for the owner, who signs in with a name instead. */
  email: string;
  username: string;
  /** The account named by ADMIN_USERNAME: cannot be deleted, demoted or suspended. */
  isOwner: boolean;
  fullName: string;
  role: UserRole;
  status: UserStatus;
  /** What they wrote when asking for an account. */
  note: string;
  rejectReason: string;
  createdAt: number | null;
  lastSignInAt: number | null;
  avatarUrl: string | null;
  totalPlays: number;
  distinctSongs: number;
  totalHours: number;
  lastPlayedAt: number | null;
}

export interface Summary {
  totalUsers: number;
  approvedUsers: number;
  pendingRequests: number;
  rejectedRequests: number;
  totalPlays: number;
  distinctSongs: number;
  totalHours: number;
}

export interface Dashboard {
  syncedAt: number | null;
  summary: Summary;
  /** Most plays first. */
  listeners: ManagedUser[];
}

export interface Announcement {
  id: string;
  title: string;
  message: string;
  level: NoticeLevel;
  targetUserId: string | null;
  isActive: boolean;
  createdBy: string;
  createdAt: number | null;
  readCount: number;
}

type Raw = Record<string, unknown>;

const object = (value: unknown): Raw =>
  typeof value === 'object' && value !== null ? (value as Raw) : {};
const text = (value: unknown): string => (typeof value === 'string' ? value : '');
const count = (value: unknown): number =>
  typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : 0;
const time = (value: unknown): number | null => {
  const parsed = typeof value === 'string' ? Date.parse(value) : Number.NaN;
  return Number.isFinite(parsed) ? parsed : null;
};

/** A user row from `/admin/users`, or a per-user row from `/admin/dashboard`. */
export function parseUser(raw: unknown): ManagedUser | null {
  const row = object(raw);
  const id = text(row.id) || text(row.userId);
  if (!id) return null;
  const status = STATUSES.find((known) => known === row.status) ?? 'pending';
  return {
    id,
    email: text(row.email),
    username: text(row.username),
    isOwner: row.isOwner === true,
    fullName: text(row.fullName),
    role: row.role === 'admin' ? 'admin' : 'user',
    status,
    note: text(row.note),
    rejectReason: text(row.rejectReason),
    createdAt: time(row.createdAt),
    lastSignInAt: time(row.lastSignInAt),
    // The server answers with its own path; the app may be served from another site.
    avatarUrl: pictureUrl(row.avatarUrl),
    totalPlays: count(row.totalPlays),
    distinctSongs: count(row.distinctSongs),
    totalHours: count(row.totalHours),
    lastPlayedAt: time(row.lastPlayedAt),
  };
}

export function parseUsers(raw: unknown): ManagedUser[] {
  const list = object(raw).users;
  return (Array.isArray(list) ? list : [])
    .map(parseUser)
    .filter((user): user is ManagedUser => user !== null);
}

export function parseDashboard(raw: unknown): Dashboard {
  const value = object(raw);
  const summary = object(value.summary);
  const listeners = Array.isArray(value.perUserStats) ? value.perUserStats : [];
  return {
    syncedAt: time(value.syncedAt),
    summary: {
      totalUsers: count(summary.totalUsers),
      approvedUsers: count(summary.approvedUsers),
      pendingRequests: count(summary.pendingRequests),
      rejectedRequests: count(summary.rejectedRequests),
      totalPlays: count(summary.totalPlays),
      distinctSongs: count(summary.distinctSongs),
      totalHours: count(summary.totalHours),
    },
    listeners: listeners.map(parseUser).filter((user): user is ManagedUser => user !== null),
  };
}

export function parseAnnouncement(raw: unknown): Announcement | null {
  const row = object(raw);
  const id = text(row.id);
  if (!id) return null;
  return {
    id,
    title: text(row.title),
    message: text(row.message),
    level: NOTICE_LEVELS.find((known) => known === row.level) ?? 'info',
    targetUserId: text(row.targetUserId) || null,
    isActive: row.isActive !== false,
    createdBy: text(row.createdBy),
    createdAt: time(row.createdAt),
    readCount: count(row.readCount),
  };
}

export function parseAnnouncements(raw: unknown): Announcement[] {
  const list = object(raw).announcements;
  return (Array.isArray(list) ? list : [])
    .map(parseAnnouncement)
    .filter((item): item is Announcement => item !== null);
}

/** Name to show for an account: the full name, else the start of the e-mail address. */
export function nameOf(user: Pick<ManagedUser, 'fullName' | 'email'>): string {
  return user.fullName.trim() || user.email.split('@')[0] || 'Chưa đặt tên';
}

/** The line under the name: the address, or the sign-in name of the owner. */
export function addressOf(user: Pick<ManagedUser, 'email' | 'username'>): string {
  return user.email || (user.username ? `Đăng nhập bằng tên: ${user.username}` : '');
}

/** Only what differs from the account as it is: the owner has no address to send back. */
export function changesFrom<T extends Record<string, unknown>>(before: T, after: T): Partial<T> {
  const changed: Partial<T> = {};
  for (const key of Object.keys(after) as (keyof T)[]) {
    if (after[key] !== before[key]) changed[key] = after[key];
  }
  return changed;
}

const plain = (value: string) =>
  value.normalize('NFD').replace(/\p{M}/gu, '').replace(/đ/gi, 'd').toLowerCase();

/** Whether a user matches what was typed, ignoring case and accents ("huu" finds "Hữu"). */
export function matchesSearch(
  user: Pick<ManagedUser, 'fullName' | 'email'> & Partial<Pick<ManagedUser, 'username'>>,
  query: string,
): boolean {
  const wanted = plain(query.trim());
  if (!wanted) return true;
  return plain(`${user.fullName} ${user.email} ${user.username ?? ''}`).includes(wanted);
}

const DECIMAL = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 1 });
export const COUNT = new Intl.NumberFormat('vi-VN');

/** "45 phút" under an hour, "12,5 giờ" above. */
export function formatHours(hours: number): string {
  if (hours <= 0) return '0 phút';
  if (hours < 1) return `${Math.max(1, Math.round(hours * 60))} phút`;
  return `${DECIMAL.format(hours)} giờ`;
}

/** "512 MB", "1,8 GB". Binary units, as file managers show them. */
export function formatBytes(bytes: number): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 ? value : DECIMAL.format(value)} ${units[unit] ?? 'B'}`;
}

/** "3 ngày 4 giờ", "2 giờ 5 phút", "40 phút". */
export function formatUptime(seconds: number): string {
  const minutes = Math.floor(Math.max(0, seconds) / 60);
  const days = Math.floor(minutes / 1440);
  const hours = Math.floor((minutes % 1440) / 60);
  if (days > 0) return hours > 0 ? `${days} ngày ${hours} giờ` : `${days} ngày`;
  if (hours > 0) return `${hours} giờ ${minutes % 60} phút`;
  return `${minutes} phút`;
}

const DATE_TIME = new Intl.DateTimeFormat('vi-VN', {
  day: 'numeric',
  month: 'numeric',
  year: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
});

export function formatWhen(at: number | null): string {
  return at === null ? '—' : DATE_TIME.format(at);
}
