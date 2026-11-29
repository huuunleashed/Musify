/** The account page's own calls: what the server offers, the profile, devices, password reset. */

import { api } from '@/lib/api';
import { parseProfile, parseSessions, type DeviceSession, type Profile } from '@/account/model';

const JSON_BODY = { 'Content-Type': 'application/json' };

export interface ServerOptions {
  /** The server can send reset codes by e-mail. */
  passwordReset: boolean;
}

export async function fetchOptions(signal?: AbortSignal): Promise<ServerOptions> {
  const answer = await api<{ passwordReset?: unknown }>('/auth/options', { signal });
  return { passwordReset: answer.passwordReset === true };
}

export async function fetchProfile(signal?: AbortSignal): Promise<Profile | null> {
  return parseProfile((await api<{ profile?: unknown }>('/me', { signal })).profile);
}

export async function fetchSessions(signal?: AbortSignal): Promise<DeviceSession[]> {
  return parseSessions(await api<unknown>('/me/sessions', { signal }));
}

export async function endSession(id: string): Promise<void> {
  await api(`/me/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export async function endOtherSessions(): Promise<number> {
  const answer = await api<{ ended?: unknown }>('/me/sessions', { method: 'DELETE' });
  return typeof answer.ended === 'number' ? answer.ended : 0;
}

/** Resolves to the server's note (it never says whether the address has an account). */
export async function requestResetCode(email: string): Promise<string> {
  const answer = await api<{ message?: unknown }>('/auth/forgot-password', {
    method: 'POST',
    headers: JSON_BODY,
    body: JSON.stringify({ email }),
  });
  return typeof answer.message === 'string' ? answer.message : 'Đã gửi mã xác nhận.';
}

export async function resetPassword(email: string, code: string, newPassword: string) {
  const answer = await api<{ message?: unknown }>('/auth/reset-password', {
    method: 'POST',
    headers: JSON_BODY,
    body: JSON.stringify({ email, code, newPassword }),
  });
  return typeof answer.message === 'string' ? answer.message : 'Đã đặt lại mật khẩu.';
}
