/**
 * The listener's library, kept on this device.
 *
 * It lives in localStorage: it is small (track metadata only) and works
 * without an account. Signed in, `sync/` keeps it in step with the account's
 * copy through `adoptSynced`.
 */

import { create } from 'zustand';
import type { Track } from '@/lib/api';
import { mergeLibraries } from './transfer';
import {
  addAllToPlaylist,
  addToPlaylist,
  cleanPlaylistName,
  EMPTY_LIBRARY,
  recordPlay,
  rememberSearch,
  removeFromPlaylist,
  sanitizeLibrary,
  toggleFavorite,
  type LibraryData,
} from './model';

const STORAGE_KEY = 'musify.library.v1';

interface LibraryState extends LibraryData {
  toggleFavorite: (track: Track) => void;
  recordPlay: (track: Track) => void;
  clearHistory: () => void;
  /** Returns the new playlist's id, or null if the name is empty. */
  createPlaylist: (name: string, first?: Track) => string | null;
  renamePlaylist: (id: string, name: string) => void;
  deletePlaylist: (id: string) => void;
  addToPlaylist: (id: string, track: Track) => void;
  /** Adds many tracks with one write, for imports. */
  addAllToPlaylist: (id: string, tracks: readonly Track[]) => void;
  removeFromPlaylist: (id: string, trackId: string) => void;
  rememberSearch: (term: string) => void;
  clearRecentSearches: () => void;
  /** Merges an exported library into this one. Nothing already here is lost. */
  importData: (incoming: LibraryData) => void;
  /** Takes the library as merged with the account's copy. Recent searches stay as they are. */
  adoptSynced: (data: Pick<LibraryData, 'favorites' | 'history' | 'playlists'>) => void;
}

function load(): LibraryData {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    return raw ? sanitizeLibrary(JSON.parse(raw)) : EMPTY_LIBRARY;
  } catch {
    return EMPTY_LIBRARY; // storage blocked or corrupt
  }
}

function save(data: LibraryData): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
  } catch {
    // Quota exceeded or storage blocked: the library still works for this session.
  }
}

export const useLibrary = create<LibraryState>((set, get) => {
  /** Applies a change and writes the result through to storage. */
  const commit = (patch: Partial<LibraryData>) => {
    set(patch);
    const { favorites, history, playlists, recentSearches } = get();
    save({ favorites, history, playlists, recentSearches });
  };

  return {
    ...load(),

    toggleFavorite: (track) => commit({ favorites: toggleFavorite(get().favorites, track) }),
    recordPlay: (track) => commit({ history: recordPlay(get().history, track, Date.now()) }),
    clearHistory: () => commit({ history: [] }),

    createPlaylist: (name, first) => {
      const clean = cleanPlaylistName(name);
      if (!clean) return null;
      const id = crypto.randomUUID();
      const playlist = { id, name: clean, createdAt: Date.now(), tracks: [] };
      const playlists = [playlist, ...get().playlists];
      commit({ playlists: first ? addToPlaylist(playlists, id, first) : playlists });
      return id;
    },

    renamePlaylist: (id, name) => {
      const clean = cleanPlaylistName(name);
      if (!clean) return;
      commit({
        playlists: get().playlists.map((playlist) =>
          playlist.id === id ? { ...playlist, name: clean } : playlist,
        ),
      });
    },

    deletePlaylist: (id) =>
      commit({ playlists: get().playlists.filter((playlist) => playlist.id !== id) }),
    addToPlaylist: (id, track) => commit({ playlists: addToPlaylist(get().playlists, id, track) }),
    addAllToPlaylist: (id, tracks) =>
      commit({ playlists: addAllToPlaylist(get().playlists, id, tracks) }),
    removeFromPlaylist: (id, trackId) =>
      commit({ playlists: removeFromPlaylist(get().playlists, id, trackId) }),

    rememberSearch: (term) =>
      commit({ recentSearches: rememberSearch(get().recentSearches, term) }),
    clearRecentSearches: () => commit({ recentSearches: [] }),

    importData: (incoming) => {
      const { favorites, history, playlists, recentSearches } = get();
      commit(mergeLibraries({ favorites, history, playlists, recentSearches }, incoming));
    },

    adoptSynced: ({ favorites, history, playlists }) => commit({ favorites, history, playlists }),
  };
});

// Another tab changed the library: adopt it so the two do not overwrite each other.
if (typeof window !== 'undefined') {
  window.addEventListener('storage', (event) => {
    if (event.key === STORAGE_KEY) useLibrary.setState(load());
  });
}

/** Whether a track is a favourite, as a stable selector for `useLibrary`. */
export const isFavorite = (id: string | undefined) => (state: LibraryState) =>
  id !== undefined && state.favorites.some((track) => track.id === id);
