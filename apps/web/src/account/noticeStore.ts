/**
 * Announcements waiting for the signed-in listener, and the maintenance
 * notice everyone sees.
 *
 * Unread notices are asked for once a minute while the app is in view, and
 * whenever it comes back into view. The public feed (notices for everyone,
 * readable without an account) is asked for less often: it is only read for a
 * maintenance notice, which should reach people who are signed out too.
 */

import { useEffect } from 'react';
import { create } from 'zustand';
import { api } from '@/lib/api';
import { isMaintenance, parseNotices, type Notice } from './notices';
import { useAccount } from './store';

const UNREAD_EVERY_MS = 60_000;
const PUBLIC_EVERY_MS = 5 * 60_000;

interface NoticeState {
  unread: Notice[];
  /** Put off with "Để sau": not shown again this session, still in the list. */
  snoozed: string[];
  /** The newest maintenance notice for everyone, if one is active. */
  maintenance: Notice | null;
  /** Maintenance notices hidden for this session. */
  hidden: string[];
  refresh: () => Promise<void>;
  refreshPublic: () => Promise<void>;
  markRead: (id: string) => Promise<void>;
  markAllRead: () => Promise<void>;
  snooze: (id: string) => void;
  hide: (id: string) => void;
  reset: () => void;
}

// Marked read here and not yet confirmed: a poll in flight must not bring them back.
const readHere = new Set<string>();
let inFlight: Promise<void> | null = null;

function markOnServer(id: string): Promise<unknown> {
  return api(`/announcements/${encodeURIComponent(id)}/read`, { method: 'POST' });
}

export const useNotices = create<NoticeState>((set, get) => ({
  unread: [],
  snoozed: [],
  maintenance: null,
  hidden: [],

  refresh: () => {
    if (useAccount.getState().status !== 'signed-in' || !navigator.onLine) {
      return Promise.resolve();
    }
    const asker = useAccount.getState().user?.id;
    inFlight ??= api<unknown>('/announcements/unread')
      .then((answer) => {
        // Someone else signed in meanwhile: this answer is not theirs.
        if (useAccount.getState().user?.id !== asker) return;
        set({ unread: parseNotices(answer).filter((notice) => !readHere.has(notice.id)) });
      })
      .catch(() => undefined)
      .finally(() => {
        inFlight = null;
      });
    return inFlight;
  },

  refreshPublic: async () => {
    if (!navigator.onLine) return;
    try {
      const notices = parseNotices(await api<unknown>('/announcements/public'));
      set({ maintenance: notices.find(isMaintenance) ?? null });
    } catch {
      // Keep what was shown; a failed poll says nothing about maintenance.
    }
  },

  markRead: async (id) => {
    readHere.add(id);
    set({ unread: get().unread.filter((notice) => notice.id !== id) });
    try {
      await markOnServer(id);
    } catch {
      // Hidden for this session; the server asks again next time if it did not hear.
    }
  },

  markAllRead: async () => {
    const ids = get().unread.map((notice) => notice.id);
    for (const id of ids) readHere.add(id);
    set({ unread: [] });
    await Promise.allSettled(ids.map(markOnServer));
  },

  snooze: (id) => set({ snoozed: [...get().snoozed, id] }),
  hide: (id) => set({ hidden: [...get().hidden, id] }),

  reset: () => {
    readHere.clear();
    set({ unread: [], snoozed: [] });
  },
}));

/** Mount once, in the shell: keeps both lists current. */
export function useNoticePolling(): void {
  const status = useAccount((state) => state.status);
  const userId = useAccount((state) => state.user?.id ?? null);

  useEffect(() => {
    const { refresh, reset } = useNotices.getState();
    reset();
    if (status !== 'signed-in') return;
    void refresh();
    const timer = window.setInterval(() => {
      if (document.visibilityState === 'visible') void refresh();
    }, UNREAD_EVERY_MS);
    const onWake = () => {
      if (document.visibilityState === 'visible') void refresh();
    };
    document.addEventListener('visibilitychange', onWake);
    window.addEventListener('focus', onWake);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener('visibilitychange', onWake);
      window.removeEventListener('focus', onWake);
    };
  }, [status, userId]);

  useEffect(() => {
    const { refreshPublic } = useNotices.getState();
    void refreshPublic();
    const timer = window.setInterval(() => {
      if (document.visibilityState === 'visible') void refreshPublic();
    }, PUBLIC_EVERY_MS);
    const onWake = () => {
      if (document.visibilityState === 'visible') void refreshPublic();
    };
    document.addEventListener('visibilitychange', onWake);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener('visibilitychange', onWake);
    };
  }, []);
}
