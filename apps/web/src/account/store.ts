/**
 * Who is signed in.
 *
 * The access token lives in memory only. What survives a reload is an HttpOnly
 * cookie the server sets at sign-in; `restore()` trades it for a fresh token.
 * Nothing sensitive is ever written to localStorage.
 *
 * Supabase-backed accounts (the upstream deployment) are not handled yet: this
 * covers the server's own local and admin accounts.
 *
 * While signed in, each counted play is reported to the server (`/stats/play`),
 * which is what its listening statistics are built from.
 */

import { create } from 'zustand';
import { api, ApiError, setAuthToken } from '@/lib/api';
import { onPlayed } from '@/player/store';
import { avatarPath, canHaveAvatar, compressAvatar } from './avatar';
import { parseUser, type AccountUser, type RegistrationInput } from './model';
import { SERVER_CREDENTIALS } from '@/lib/server';

export type SessionStatus = 'restoring' | 'signed-out' | 'signed-in';

interface AccountState {
  status: SessionStatus;
  user: AccountUser | null;
  /** Where the signed-in person's picture is served, or null when they have none. */
  avatar: string | null;
  restore: () => Promise<void>;
  /** Throws an `ApiError` with the server's message when the credentials are refused. */
  signIn: (identifier: string, password: string) => Promise<void>;
  /** Sends a registration request for an admin to approve. Resolves to the server's note. */
  register: (input: RegistrationInput) => Promise<string>;
  signOut: () => Promise<void>;
  /** Crops, shrinks and uploads a chosen image. Rejects with a message to show. */
  setAvatar: (file: File) => Promise<void>;
  removeAvatar: () => Promise<void>;
}

const JSON_BODY = { 'Content-Type': 'application/json' };

interface AuthResult {
  token?: unknown;
  user?: unknown;
}

/** The server refuses cookie-authenticated calls without this header (its CSRF check). */
const WITH_COOKIE: RequestInit = {
  method: 'POST',
  credentials: SERVER_CREDENTIALS,
  headers: { 'Content-Type': 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
};

const post = <T>(path: string, body: unknown) =>
  api<T>(path, { ...WITH_COOKIE, body: JSON.stringify(body) });

export const useAccount = create<AccountState>((set, get) => {
  /** Asks whether this account has a picture; the profile shows initials until it answers. */
  const findAvatar = async (userId: string) => {
    if (!canHaveAvatar(userId)) return;
    try {
      const meta = await api<{ exists?: unknown }>(`/avatars/${encodeURIComponent(userId)}/meta`);
      if (meta.exists === true && get().user?.id === userId) set({ avatar: avatarPath(userId) });
    } catch {
      // No picture is a fine thing to show when the server cannot say.
    }
  };

  /** Accepts a sign-in or restore response; false if it is not a usable session. */
  const adopt = (result: AuthResult): boolean => {
    const user = parseUser(result.user);
    if (!user || typeof result.token !== 'string' || !result.token) return false;
    setAuthToken(result.token);
    set({ status: 'signed-in', user, avatar: null });
    void findAvatar(user.id);
    return true;
  };

  const clear = () => {
    setAuthToken(null);
    set({ status: 'signed-out', user: null, avatar: null });
  };

  return {
    status: 'restoring',
    user: null,
    avatar: null,

    restore: async () => {
      try {
        const result = await post<AuthResult & { authenticated?: boolean }>('/auth/restore', {});
        if (!(result.authenticated && adopt(result))) clear();
      } catch {
        // Offline or server down: carry on signed out; the library is local anyway.
        clear();
      }
    },

    signIn: async (identifier, password) => {
      const name = identifier.trim();
      // Accounts are e-mail addresses; a bare name can only be the admin account.
      const result = name.includes('@')
        ? await post<AuthResult>('/auth/login', { email: name, password })
        : await post<AuthResult>('/admin/login', { username: name, password });
      if (!adopt(result)) throw new ApiError(502, 'Máy chủ trả về phiên đăng nhập không hợp lệ.');
    },

    register: async (input) => {
      const result = await post<{ message?: unknown }>('/auth/register-request', {
        email: input.email.trim(),
        fullName: input.fullName.trim(),
        password: input.password,
        note: input.note.trim(),
      });
      return typeof result.message === 'string'
        ? result.message
        : 'Yêu cầu đăng ký đã được gửi. Bạn có thể đăng nhập sau khi được duyệt.';
    },

    signOut: async () => {
      clear();
      try {
        await post('/auth/logout', {});
      } catch {
        // Already signed out locally; the cookie expires on its own if this failed.
      }
    },

    setAvatar: async (file) => {
      const { user } = get();
      if (!user) throw new Error('Hãy đăng nhập để đặt ảnh đại diện.');
      if (!canHaveAvatar(user.id)) {
        throw new Error('Tài khoản quản trị không đặt được ảnh đại diện.');
      }
      const dataUrl = await compressAvatar(file);
      await api('/profile/avatar', {
        method: 'PUT',
        headers: JSON_BODY,
        body: JSON.stringify({ dataUrl }),
      });
      // Still the same person? A slow upload must not land on the next account.
      if (get().user?.id === user.id) set({ avatar: avatarPath(user.id, Date.now()) });
    },

    removeAvatar: async () => {
      await api('/profile/avatar', { method: 'DELETE' });
      set({ avatar: null });
    },
  };
});

// The server's listening statistics are built from these. Losing one to a network
// error is not worth a retry queue.
onPlayed((track) => {
  if (useAccount.getState().status !== 'signed-in') return;
  void api('/stats/play', {
    method: 'POST',
    headers: JSON_BODY,
    // Names go too, so the server's summaries (Wrap-Up, admin) read as songs, not ids.
    body: JSON.stringify({
      trackId: track.id,
      duration: track.duration ?? 0,
      title: track.title,
      artist: track.artist,
      thumbnail: track.thumbnail,
    }),
  }).catch(() => undefined);
});
