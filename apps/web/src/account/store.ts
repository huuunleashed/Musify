/**
 * Who is signed in.
 *
 * The access token lives in memory only. What survives a reload is an HttpOnly
 * cookie the server sets at sign-in; `restore()` trades it for a fresh token,
 * and so does `renew()` before the token runs out (a day) or whenever the
 * server refuses it. Nothing sensitive is ever written to localStorage: only a
 * mark that this device holds a session, so that opening the app with no
 * network does not look like being signed out (`offline`), and the session is
 * picked up again once the server can be reached.
 *
 * While signed in, each counted play is reported to the server (`/stats/play`),
 * which is what its listening statistics are built from.
 */

import { create } from 'zustand';
import { api, ApiError, getAuthToken, setAuthToken, setSessionRefresher } from '@/lib/api';
import { SERVER_CREDENTIALS } from '@/lib/server';
import { setListenGate } from '@/player/gate';
import { onPlayed } from '@/player/store';
import { compressAvatar, pictureUrl } from './avatar';
import { parseUser, type AccountUser, type RegistrationInput } from './model';
import { useServerOptions } from './serverOptions';

/** `offline`: this device was signed in, and the server cannot be reached to say so. */
export type SessionStatus = 'restoring' | 'signed-out' | 'signed-in' | 'offline';

interface AccountState {
  status: SessionStatus;
  user: AccountUser | null;
  /** Where the signed-in person's picture is served, or null when they have none. */
  avatar: string | null;
  restore: () => Promise<void>;
  /** Swaps the device cookie for a new token. False when the session is over. */
  renew: () => Promise<boolean>;
  /** Throws an `ApiError` with the server's message when the credentials are refused. */
  signIn: (identifier: string, password: string) => Promise<void>;
  /** Sends a registration request for an admin to approve. Resolves to the server's note. */
  register: (input: RegistrationInput) => Promise<string>;
  signOut: () => Promise<void>;
  /** Crops, shrinks and uploads a chosen image. Rejects with a message to show. */
  setAvatar: (file: File) => Promise<void>;
  removeAvatar: () => Promise<void>;
  /** Saves a new display name. */
  rename: (fullName: string) => Promise<void>;
  /** Resolves to how many other devices were signed out. */
  changePassword: (current: string, next: string) => Promise<number>;
  /** Deletes the account and everything the server keeps for it, then signs out here. */
  deleteAccount: (password: string) => Promise<void>;
}

const JSON_BODY = { 'Content-Type': 'application/json' };

interface AuthResult {
  token?: unknown;
  user?: unknown;
}

/** The server refuses cookie-authenticated calls without this header (its CSRF check). */
const COOKIE_HEADERS: Record<string, string> = {
  'Content-Type': 'application/json',
  'X-Requested-With': 'XMLHttpRequest',
};

const WITH_COOKIE: RequestInit = {
  method: 'POST',
  credentials: SERVER_CREDENTIALS,
  headers: COOKIE_HEADERS,
};

const post = <T>(path: string, body: unknown) =>
  api<T>(path, { ...WITH_COOKIE, body: JSON.stringify(body) });

/** Tokens last a day; a new one is fetched well before. */
const RENEW_AFTER_MS = 20 * 60 * 60 * 1000;
let renewTimer: number | undefined;

const SESSION_MARK = 'musify.session.v1';

/** Whether this device held a session when it last spoke to the server. */
function markSession(held: boolean): void {
  try {
    if (held) window.localStorage.setItem(SESSION_MARK, '1');
    else window.localStorage.removeItem(SESSION_MARK);
  } catch {
    // Storage blocked: an offline start then shows signed out, as before.
  }
}

function heldSession(): boolean {
  try {
    return window.localStorage.getItem(SESSION_MARK) === '1';
  } catch {
    return false;
  }
}

/** Hooks run before signing out, such as sending unsaved library changes. */
const beforeSignOut = new Set<() => Promise<void>>();

/** Registers work to finish while the session is still valid; returns its removal. */
export function onBeforeSignOut(work: () => Promise<void>): () => void {
  beforeSignOut.add(work);
  return () => beforeSignOut.delete(work);
}

export const useAccount = create<AccountState>((set, get) => {
  /** Asks whether this account has a picture; the profile shows initials until it answers. */
  const findAvatar = async (userId: string) => {
    try {
      const meta = await api<{ avatarUrl?: unknown }>(
        `/avatars/${encodeURIComponent(userId)}/meta`,
      );
      if (get().user?.id === userId) set({ avatar: pictureUrl(meta.avatarUrl) });
    } catch {
      // No picture is a fine thing to show when the server cannot say.
    }
  };

  const scheduleRenewal = () => {
    window.clearTimeout(renewTimer);
    renewTimer = window.setTimeout(() => void get().renew(), RENEW_AFTER_MS);
  };

  /** Accepts a sign-in or restore response; false if it is not a usable session. */
  const adopt = (result: AuthResult): boolean => {
    const user = parseUser(result.user);
    if (!user || typeof result.token !== 'string' || !result.token) return false;
    const sameUser = get().user?.id === user.id;
    setAuthToken(result.token);
    set({ status: 'signed-in', user, avatar: sameUser ? get().avatar : null });
    markSession(true);
    scheduleRenewal();
    if (!sameUser) void findAvatar(user.id);
    return true;
  };

  const clear = () => {
    window.clearTimeout(renewTimer);
    setAuthToken(null);
    markSession(false);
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
        // Offline or the server is down: nothing is known to have ended. A device
        // that was signed in waits to ask again (below); the library and the
        // downloads are on the device either way.
        if (heldSession()) set({ status: 'offline' });
        else clear();
      }
    },

    renew: async () => {
      if (get().status !== 'signed-in') return false;
      try {
        const result = await post<AuthResult & { authenticated?: boolean }>('/auth/restore', {});
        if (result.authenticated && adopt(result)) return true;
        // The session was ended elsewhere (signed out, password changed, suspended).
        clear();
        return false;
      } catch {
        // Could not ask: keep what there is and try again later.
        return false;
      }
    },

    signIn: async (identifier, password) => {
      const name = identifier.trim();
      // Accounts are e-mail addresses; a bare name can only be the owner account.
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
      // Unsaved work goes up first, but never holds the sign-out for long.
      const pending = [...beforeSignOut].map((work) => work().catch(() => undefined));
      await Promise.race([
        Promise.all(pending),
        new Promise((resolve) => window.setTimeout(resolve, 3000)),
      ]);
      const token = getAuthToken();
      clear();
      try {
        // Ends the session on the server too, by its cookie or, where the
        // browser keeps no cookie for the server's site, by its token.
        await api('/auth/logout', {
          ...WITH_COOKIE,
          headers: {
            ...COOKIE_HEADERS,
            ...(token ? { Authorization: `Bearer ${token}` } : {}),
          },
          body: '{}',
        });
      } catch {
        // Already signed out here; the session ends on its own if this failed.
      }
    },

    setAvatar: async (file) => {
      const { user } = get();
      if (!user) throw new Error('Hãy đăng nhập để đặt ảnh đại diện.');
      const dataUrl = await compressAvatar(file);
      const answer = await api<{ avatarUrl?: unknown }>('/profile/avatar', {
        method: 'PUT',
        headers: JSON_BODY,
        body: JSON.stringify({ dataUrl }),
      });
      // Still the same person? A slow upload must not land on the next account.
      if (get().user?.id === user.id) set({ avatar: pictureUrl(answer.avatarUrl) });
    },

    removeAvatar: async () => {
      await api('/profile/avatar', { method: 'DELETE' });
      set({ avatar: null });
    },

    rename: async (fullName) => {
      const answer = await api<{ user?: unknown }>('/me', {
        method: 'PATCH',
        headers: JSON_BODY,
        body: JSON.stringify({ fullName }),
      });
      const user = parseUser(answer.user);
      if (user && get().user?.id === user.id) set({ user });
    },

    changePassword: async (current, next) => {
      const answer = await api<{ endedSessions?: unknown }>('/me/password', {
        method: 'POST',
        headers: JSON_BODY,
        body: JSON.stringify({ currentPassword: current, newPassword: next }),
      });
      return typeof answer.endedSessions === 'number' ? answer.endedSessions : 0;
    },

    deleteAccount: async (password) => {
      await api('/me', {
        method: 'DELETE',
        credentials: SERVER_CREDENTIALS,
        headers: JSON_BODY,
        body: JSON.stringify({ password }),
      });
      clear();
    },
  };
});

// Back online, or back in the app: try again to pick up the session. While
// the server stays out of reach, ask once a minute.
const retryOffline = () => {
  if (useAccount.getState().status === 'offline' && navigator.onLine) {
    void useAccount.getState().restore();
  }
};
window.addEventListener('online', retryOffline);
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible') retryOffline();
});
window.setInterval(retryOffline, 60_000);

// A token that ran out while the device slept is renewed by the API client on
// the first request it is refused for.
setSessionRefresher(() => useAccount.getState().renew());

// While the session is still being restored, or cannot be reached, let play
// through: the server has the final say, and refusing a listener who is about to
// be signed in again would be wrong.
setListenGate(() => {
  const { status } = useAccount.getState();
  return status !== 'signed-out' || !useServerOptions.getState().listenRequiresAccount;
});

// The server's listening statistics are built from these. Losing one to a network
// error is not worth a retry queue.
onPlayed((track) => {
  if (useAccount.getState().status !== 'signed-in') return;
  void api('/stats/play', {
    method: 'POST',
    headers: JSON_BODY,
    // Names go too, so the server's summaries (Conclude, admin) read as songs, not ids.
    body: JSON.stringify({
      trackId: track.id,
      duration: track.duration ?? 0,
      title: track.title,
      artist: track.artist,
      thumbnail: track.thumbnail,
    }),
  }).catch(() => undefined);
});
