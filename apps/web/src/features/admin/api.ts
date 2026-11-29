/** The admin routes, all on the Rust server. Bearer token from the session. */

import { api } from '@/lib/api';
import type { NoticeLevel } from '@/account/notices';
import {
  parseAnnouncement,
  parseAnnouncements,
  parseDashboard,
  parseUser,
  parseUsers,
  type Announcement,
  type Dashboard,
  type ManagedUser,
  type UserRole,
  type UserStatus,
} from './model';

const JSON_HEADERS = { 'Content-Type': 'application/json' };

const send = <T>(path: string, method: string, body?: unknown) =>
  api<T>(path, {
    method,
    headers: JSON_HEADERS,
    body: body === undefined ? undefined : JSON.stringify(body),
  });

export async function fetchDashboard(signal?: AbortSignal): Promise<Dashboard> {
  return parseDashboard(await api<unknown>('/admin/dashboard', { signal }));
}

export async function fetchUsers(signal?: AbortSignal): Promise<ManagedUser[]> {
  return parseUsers(await api<unknown>('/admin/users', { signal }));
}

export interface NewUser {
  email: string;
  fullName: string;
  password: string;
  role: UserRole;
}

export async function createUser(input: NewUser): Promise<ManagedUser | null> {
  const answer = await send<{ user?: unknown }>('/admin/users', 'POST', input);
  return parseUser(answer.user);
}

export interface UserChanges {
  email?: string;
  fullName?: string;
  role?: UserRole;
  status?: UserStatus;
}

export async function updateUser(id: string, changes: UserChanges): Promise<void> {
  await send(`/admin/users/${encodeURIComponent(id)}`, 'PATCH', changes);
}

export async function setPassword(id: string, password: string): Promise<void> {
  await send(`/admin/users/${encodeURIComponent(id)}/password`, 'POST', { password });
}

export async function deleteUser(id: string): Promise<void> {
  await send(`/admin/users/${encodeURIComponent(id)}`, 'DELETE');
}

export async function approve(id: string): Promise<void> {
  await send(`/admin/requests/${encodeURIComponent(id)}/approve`, 'POST');
}

export async function reject(id: string, reason: string): Promise<void> {
  await send(`/admin/requests/${encodeURIComponent(id)}/reject`, 'POST', { reason });
}

export async function fetchAnnouncements(signal?: AbortSignal): Promise<Announcement[]> {
  return parseAnnouncements(await api<unknown>('/admin/announcements', { signal }));
}

export interface AnnouncementDraft {
  title: string;
  message: string;
  level: NoticeLevel;
  /** Null for everyone. */
  targetUserId: string | null;
}

export async function createAnnouncement(draft: AnnouncementDraft): Promise<Announcement | null> {
  const answer = await send<{ announcement?: unknown }>('/admin/announcements', 'POST', {
    ...draft,
    targetUserId: draft.targetUserId ?? 'all',
  });
  return parseAnnouncement(answer.announcement);
}

export async function updateAnnouncement(
  id: string,
  changes: Partial<Pick<Announcement, 'title' | 'message' | 'level' | 'isActive'>>,
): Promise<void> {
  await send(`/admin/announcements/${encodeURIComponent(id)}`, 'PATCH', changes);
}

export async function deleteAnnouncement(id: string): Promise<void> {
  await send(`/admin/announcements/${encodeURIComponent(id)}`, 'DELETE');
}

export interface ConcludeRecipient {
  id: string;
  fullName: string;
  email: string;
  totalPlays: number;
}

export interface ConcludePreview {
  /** The server's summary of the year, read by the Conclude page's admin preview. */
  report: unknown;
  recipients: ConcludeRecipient[];
}

export async function fetchConcludePreview(
  year: number | 'all',
  userId: string,
  signal?: AbortSignal,
): Promise<ConcludePreview> {
  const params = new URLSearchParams({ year: String(year), userId });
  const answer = await api<{ report?: unknown; availableUsers?: unknown }>(
    `/admin/conclude/preview?${params.toString()}`,
    { signal },
  );
  const recipients = (Array.isArray(answer.availableUsers) ? answer.availableUsers : []).flatMap(
    (raw: unknown) => {
      const user = parseUser(raw);
      return user
        ? [{ id: user.id, fullName: user.fullName, email: user.email, totalPlays: user.totalPlays }]
        : [];
    },
  );
  return { report: answer.report, recipients };
}

export async function sendConclude(year: number, targetUserId: string): Promise<number> {
  const answer = await send<{ sentCount?: unknown }>('/admin/conclude/send', 'POST', {
    year,
    targetUserId,
  });
  return typeof answer.sentCount === 'number' ? answer.sentCount : 0;
}

// --- Server ------------------------------------------------------------------

export interface HealthPoint {
  at: number;
  cpuPercent: number;
  ramPercent: number;
}

export interface Health {
  status: 'healthy' | 'warning' | 'critical';
  warnings: string[];
  collectedAt: number | null;
  host: { platform: string; release: string; runtime: string; uptimeSec: number };
  cpu: { model: string; cores: number; usagePercent: number };
  memory: { totalBytes: number; usedBytes: number; usedPercent: number };
  disks: { mount: string; totalBytes: number; usedBytes: number; usedPercent: number }[];
  temperatureC: number | null;
  /** How late the server's runtime wakes a timer: high when it is overloaded. */
  process: { uptimeSec: number; rssBytes: number; schedulerLagMs: number };
  history: HealthPoint[];
  rooms: { totalRooms: number; publicRooms: number; totalListeners: number } | null;
}

type Raw = Record<string, unknown>;
const object = (value: unknown): Raw =>
  typeof value === 'object' && value !== null ? (value as Raw) : {};
const num = (value: unknown): number =>
  typeof value === 'number' && Number.isFinite(value) ? value : 0;
const str = (value: unknown): string => (typeof value === 'string' ? value : '');
const maybe = (value: unknown): number | null =>
  typeof value === 'number' && Number.isFinite(value) ? value : null;

export async function fetchHealth(signal?: AbortSignal): Promise<Health> {
  const raw = object(await api<unknown>('/admin/server-health', { signal }));
  const host = object(raw.host);
  const cpu = object(raw.cpu);
  const memory = object(raw.memory);
  const thermals = object(raw.thermals);
  const process = object(raw.process);
  const services = object(raw.services);
  const rooms = object(services.rooms);
  const collected = Date.parse(str(raw.collectedAt));
  return {
    status: raw.status === 'critical' || raw.status === 'warning' ? raw.status : 'healthy',
    warnings: (Array.isArray(raw.warnings) ? raw.warnings : []).filter(
      (item): item is string => typeof item === 'string',
    ),
    collectedAt: Number.isFinite(collected) ? collected : null,
    host: {
      platform: str(host.platform),
      release: str(host.release),
      runtime: str(host.runtime),
      uptimeSec: num(host.uptimeSec),
    },
    cpu: { model: str(cpu.model), cores: num(cpu.cores), usagePercent: num(cpu.usagePercent) },
    memory: {
      totalBytes: num(memory.totalBytes),
      usedBytes: num(memory.usedBytes),
      usedPercent: num(memory.usedPercent),
    },
    disks: (Array.isArray(raw.disks) ? raw.disks : []).map((item: unknown) => {
      const disk = object(item);
      return {
        mount: str(disk.mount),
        totalBytes: num(disk.totalBytes),
        usedBytes: num(disk.usedBytes),
        usedPercent: num(disk.usedPercent),
      };
    }),
    temperatureC: thermals.available === true ? maybe(thermals.primaryTempC) : null,
    process: {
      uptimeSec: num(process.uptimeSec),
      rssBytes: num(process.rssBytes),
      schedulerLagMs: num(process.schedulerLagMs),
    },
    history: (Array.isArray(raw.history) ? raw.history : []).map((item: unknown) => {
      const point = object(item);
      return {
        at: num(point.at),
        cpuPercent: num(point.cpuPercent),
        ramPercent: num(point.ramPercent),
      };
    }),
    rooms:
      'totalRooms' in rooms
        ? {
            totalRooms: num(rooms.totalRooms),
            publicRooms: num(rooms.publicRooms),
            totalListeners: num(rooms.totalListeners),
          }
        : null,
  };
}

export interface AudioFigures {
  tracks: number;
  bytes: number;
  maxBytes: number;
  downloading: number;
  ytDlp: { found: boolean; path: string | null; version: string | null };
  dataDir: string;
  uptimeSeconds: number;
}

export async function fetchAudio(signal?: AbortSignal): Promise<AudioFigures> {
  const raw = object(await api<unknown>('/admin/audio', { signal }));
  const cache = object(raw.cache);
  const ytDlp = object(raw.ytDlp);
  return {
    tracks: num(cache.tracks),
    bytes: num(cache.bytes),
    maxBytes: num(cache.maxBytes),
    downloading: num(cache.downloading),
    ytDlp: {
      found: ytDlp.found === true,
      path: str(ytDlp.path) || null,
      version: str(ytDlp.version) || null,
    },
    dataDir: str(raw.dataDir),
    uptimeSeconds: num(raw.uptimeSeconds),
  };
}

export interface ServerSettings {
  /** Audio only for signed-in listeners. */
  listenRequiresAccount: boolean;
}

export async function fetchSettings(signal?: AbortSignal): Promise<ServerSettings> {
  const raw = object(await api<unknown>('/admin/settings', { signal }));
  return { listenRequiresAccount: raw.listenRequiresAccount !== false };
}

export async function saveSettings(changes: Partial<ServerSettings>): Promise<ServerSettings> {
  const raw = object(
    await api<unknown>('/admin/settings', {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(changes),
    }),
  );
  return { listenRequiresAccount: raw.listenRequiresAccount !== false };
}
