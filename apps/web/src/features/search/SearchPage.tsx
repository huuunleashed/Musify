import { keepPreviousData, useInfiniteQuery, useQuery } from '@tanstack/react-query';
import { Search, X } from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { EmptyState, ErrorNotice, Page, RowSkeletons } from '@/design/Page';
import { Glass } from '@/glass';
import { fetchSearch, fetchSuggestions, searchCollections } from '@/lib/api';
import { useLibrary } from '@/library/store';
import { ArtistChip } from '@/tracks/ArtistChip';
import { CollectionCard } from '@/tracks/CollectionCard';
import { GenreChips } from '@/tracks/GenreChips';
import { TrackRow } from '@/tracks/TrackRow';

const DEBOUNCE_MS = 320;
const SUGGEST_DEBOUNCE_MS = 150;
const MIN_QUERY_LENGTH = 2;

const FILTERS = [
  { id: 'all', label: 'Tất cả' },
  { id: 'songs', label: 'Bài hát' },
  { id: 'artists', label: 'Nghệ sĩ' },
  { id: 'playlists', label: 'Danh sách phát' },
  { id: 'albums', label: 'Album' },
] as const;
type Filter = (typeof FILTERS)[number]['id'];

const asFilter = (value: string | null): Filter =>
  FILTERS.find((filter) => filter.id === value)?.id ?? 'all';

/** The field, with what YouTube Music would complete it to underneath while typing. */
function SearchField({
  value,
  onChange,
  onPick,
  autoFocus,
}: {
  value: string;
  onChange: (value: string) => void;
  /** A suggestion was chosen: search for it now. */
  onPick: (term: string) => void;
  autoFocus: boolean;
}) {
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const listId = useId();
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState(value.trim());

  useEffect(() => {
    const timer = window.setTimeout(() => setTyped(value.trim()), SUGGEST_DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [value]);

  const suggestions = useQuery({
    queryKey: ['suggest', typed.toLowerCase()],
    queryFn: ({ signal }) => fetchSuggestions(typed, signal),
    enabled: open && typed.length >= MIN_QUERY_LENGTH,
    staleTime: 10 * 60 * 1000,
    placeholderData: keepPreviousData,
  });
  const terms = (suggestions.data?.suggestions ?? []).filter(
    (term) => term.toLowerCase() !== value.trim().toLowerCase(),
  );
  const showing = open && terms.length > 0 && value.trim().length >= MIN_QUERY_LENGTH;

  const pick = (term: string) => {
    setOpen(false);
    onPick(term);
    input.current?.blur();
  };

  return (
    <div
      className="sticky top-[max(0.75rem,env(safe-area-inset-top))] z-20 md:top-20"
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
    >
      <Glass
        as="form"
        role="search"
        onSubmit={(event) => {
          event.preventDefault();
          setOpen(false);
          input.current?.blur(); // dismiss the on-screen keyboard
        }}
        optics={{ bezel: 14, refraction: 20 }}
        // Sticky so results scroll under the field, which is what the glass is for.
        className="flex h-14 items-center gap-3 rounded-full pl-5 pr-2"
      >
        <Search aria-hidden="true" className="size-5 shrink-0 text-ink-2" />
        <input
          ref={input}
          type="search"
          role="combobox"
          aria-expanded={showing}
          aria-controls={listId}
          aria-autocomplete="list"
          value={value}
          onChange={(event) => {
            onChange(event.target.value);
            setOpen(true);
          }}
          onFocus={() => setOpen(true)}
          onKeyDown={(event) => {
            if (event.key === 'ArrowDown' && showing) {
              event.preventDefault();
              list.current?.querySelector<HTMLElement>('button')?.focus();
            } else if (event.key === 'Escape') setOpen(false);
          }}
          placeholder="Bài hát, nghệ sĩ, album, danh sách phát…"
          aria-label="Tìm kiếm"
          autoFocus={autoFocus}
          autoComplete="off"
          enterKeyHint="search"
          className="min-w-0 flex-1 bg-transparent text-lg outline-none placeholder:text-ink-3 [&::-webkit-search-cancel-button]:hidden"
        />
        {value && (
          <button
            type="button"
            onClick={() => {
              onChange('');
              input.current?.focus();
            }}
            aria-label="Xóa nội dung tìm kiếm"
            className="grid size-10 place-items-center rounded-full text-ink-2 hover:bg-wash-strong hover:text-ink"
          >
            <X aria-hidden="true" className="size-5" />
          </button>
        )}
      </Glass>
      {showing && (
        <Glass variant="panel" className="absolute inset-x-0 top-16 rounded-3xl p-2">
          <ul
            ref={list}
            id={listId}
            role="listbox"
            aria-label="Gợi ý"
            onKeyDown={(event) => {
              const items = [...(list.current?.querySelectorAll<HTMLElement>('button') ?? [])];
              const index = items.indexOf(document.activeElement as HTMLElement);
              if (event.key === 'ArrowDown') {
                event.preventDefault();
                items[Math.min(items.length - 1, index + 1)]?.focus();
              } else if (event.key === 'ArrowUp') {
                event.preventDefault();
                if (index <= 0) input.current?.focus();
                else items[index - 1]?.focus();
              } else if (event.key === 'Escape') {
                setOpen(false);
                input.current?.focus();
              }
            }}
          >
            {terms.map((term) => (
              <li key={term} role="option" aria-selected="false">
                <button
                  type="button"
                  onClick={() => pick(term)}
                  className="flex min-h-11 w-full items-center gap-3 rounded-2xl px-3 text-left font-medium transition-colors hover:bg-wash-strong focus-visible:bg-wash-strong"
                >
                  <Search aria-hidden="true" className="size-4 shrink-0 text-ink-3" />
                  <span className="truncate">{term}</span>
                </button>
              </li>
            ))}
          </ul>
        </Glass>
      )}
    </div>
  );
}

export default function SearchPage() {
  const [params, setParams] = useSearchParams();
  const committed = params.get('q') ?? '';
  const filter = asFilter(params.get('type'));
  const [draft, setDraft] = useState(committed);
  const recentSearches = useLibrary((state) => state.recentSearches);
  const rememberSearch = useLibrary((state) => state.rememberSearch);
  const clearRecentSearches = useLibrary((state) => state.clearRecentSearches);

  const go = (q: string, type: Filter = filter) => {
    const next: Record<string, string> = {};
    if (q) next.q = q;
    if (type !== 'all') next.type = type;
    setParams(next, { replace: true });
  };

  // The URL holds the query that was actually searched; typing only updates it after a pause.
  const typed = draft.trim();
  useEffect(() => {
    if (typed === committed) return;
    const timer = window.setTimeout(() => {
      setParams(
        (current) => {
          const next = new URLSearchParams(current);
          if (typed) next.set('q', typed);
          else next.delete('q');
          return next;
        },
        { replace: true },
      );
    }, DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [typed, committed, setParams]);

  const searchable = committed.length >= MIN_QUERY_LENGTH;
  const wantsTracks = filter === 'all' || filter === 'songs' || filter === 'artists';
  const wantsPlaylists = filter === 'all' || filter === 'playlists';
  const wantsAlbums = filter === 'all' || filter === 'albums';
  const search = useInfiniteQuery({
    queryKey: ['search', committed],
    queryFn: ({ pageParam, signal }) => fetchSearch(committed, pageParam, signal),
    initialPageParam: 0,
    getNextPageParam: (last) => (last.hasMore ? last.offset + last.results.length : undefined),
    enabled: searchable && wantsTracks,
    placeholderData: keepPreviousData,
  });
  const playlists = useQuery({
    queryKey: ['search', 'playlists', committed],
    queryFn: ({ signal }) => searchCollections(committed, 'playlists', signal),
    enabled: searchable && wantsPlaylists,
    placeholderData: keepPreviousData,
  });
  const albums = useQuery({
    queryKey: ['search', 'albums', committed],
    queryFn: ({ signal }) => searchCollections(committed, 'albums', signal),
    enabled: searchable && wantsAlbums,
    placeholderData: keepPreviousData,
  });

  const first = search.data?.pages[0];
  const tracks = search.data?.pages.flatMap((page) => page.results) ?? [];
  const shown = {
    songs: filter === 'all' || filter === 'songs' ? tracks : [],
    artists: filter === 'all' || filter === 'artists' ? (first?.artists ?? []) : [],
    playlists: wantsPlaylists ? (playlists.data?.results ?? []) : [],
    albums: wantsAlbums ? (albums.data?.results ?? []) : [],
  };
  const found =
    shown.songs.length + shown.artists.length + shown.playlists.length + shown.albums.length > 0;
  const pending =
    (wantsTracks && search.isPending) ||
    (wantsPlaylists && playlists.isPending) ||
    (wantsAlbums && albums.isPending);
  const failed =
    (wantsTracks && search.isError) ||
    (wantsPlaylists && playlists.isError) ||
    (wantsAlbums && albums.isError);
  const stale = search.isPlaceholderData || playlists.isPlaceholderData || albums.isPlaceholderData;

  // A search counts as "made" once it returns something, not on every keystroke.
  useEffect(() => {
    if (searchable && first && first.query === committed && tracks.length > 0) {
      rememberSearch(committed);
    }
  }, [searchable, first, committed, tracks.length, rememberSearch]);

  const grid =
    'mt-3 grid grid-cols-2 gap-x-4 gap-y-6 sm:grid-cols-3 lg:grid-cols-5 2xl:grid-cols-7';
  const preview = filter === 'all' ? 5 : undefined;

  return (
    <Page title={committed ? `Tìm “${committed}”` : 'Tìm kiếm'}>
      <h1 className="sr-only">Tìm kiếm</h1>
      <SearchField
        value={draft}
        onChange={setDraft}
        onPick={(term) => {
          setDraft(term);
          go(term);
        }}
        autoFocus={!committed}
      />

      <div
        role="group"
        aria-label="Loại kết quả"
        className="scrollbar-none mt-4 flex gap-1.5 overflow-x-auto"
      >
        {FILTERS.map((item) => (
          <button
            key={item.id}
            type="button"
            aria-pressed={filter === item.id}
            onClick={() => go(committed, item.id)}
            className="shrink-0 rounded-full bg-wash px-4 py-2 text-sm font-medium transition-colors hover:bg-wash-strong aria-pressed:bg-ink aria-pressed:text-on-ink"
          >
            {item.label}
          </button>
        ))}
      </div>

      {!searchable && (
        <>
          {recentSearches.length > 0 && (
            <section className="mt-10">
              <div className="flex items-baseline justify-between">
                <h2 className="font-display text-2xl font-bold">Tìm gần đây</h2>
                <button
                  type="button"
                  onClick={clearRecentSearches}
                  className="text-sm font-medium text-ink-2 hover:text-ink"
                >
                  Xóa
                </button>
              </div>
              <ul className="mt-4 flex flex-wrap gap-2">
                {recentSearches.map((term) => (
                  <li key={term}>
                    <button
                      type="button"
                      onClick={() => {
                        setDraft(term);
                        go(term);
                      }}
                      className="rounded-full bg-wash px-4 py-2 text-sm font-medium transition-colors hover:bg-wash-strong"
                    >
                      {term}
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          )}
          <section className="mt-10">
            <h2 className="font-display text-2xl font-bold">Khám phá</h2>
            <GenreChips />
          </section>
        </>
      )}

      {searchable && pending && !found && <RowSkeletons />}
      {searchable && !pending && failed && !found && (
        <ErrorNotice
          title="Không tìm kiếm được."
          error={search.error ?? playlists.error ?? albums.error}
          onRetry={() => {
            void search.refetch();
            void playlists.refetch();
            void albums.refetch();
          }}
        />
      )}
      {searchable && !pending && !failed && !found && (
        <EmptyState
          title={`Không thấy kết quả cho “${committed}”`}
          hint="Thử từ khóa ngắn hơn, hoặc đổi loại kết quả."
        />
      )}

      {searchable && found && (
        <div aria-busy={stale} className={`transition-opacity ${stale ? 'opacity-50' : ''}`}>
          {shown.artists.length > 0 && (
            <section className="mt-10">
              <h2 className="font-display text-2xl font-bold">Nghệ sĩ</h2>
              <ul
                className={
                  filter === 'artists'
                    ? 'mt-3 flex flex-wrap gap-4'
                    : 'bleed scrollbar-none mt-2 flex snap-x gap-4 overflow-x-auto py-2'
                }
              >
                {shown.artists.map((artist) => (
                  <ArtistChip key={artist.id} artist={artist} />
                ))}
              </ul>
            </section>
          )}

          {shown.playlists.length > 0 && (
            <section className="mt-10">
              <h2 className="font-display text-2xl font-bold">Danh sách phát</h2>
              <ul className={grid}>
                {shown.playlists.slice(0, preview).map((collection) => (
                  <CollectionCard key={collection.id} collection={collection} wide />
                ))}
              </ul>
            </section>
          )}

          {shown.albums.length > 0 && (
            <section className="mt-10">
              <h2 className="font-display text-2xl font-bold">Album</h2>
              <ul className={grid}>
                {shown.albums.slice(0, preview).map((collection) => (
                  <CollectionCard key={collection.id} collection={collection} wide />
                ))}
              </ul>
            </section>
          )}

          {shown.songs.length > 0 && (
            <section className="mt-10">
              <h2 className="font-display text-2xl font-bold">Bài hát</h2>
              <ol className="track-grid mt-3">
                {shown.songs.map((track, index) => (
                  <TrackRow key={track.id} track={track} list={shown.songs} index={index} />
                ))}
              </ol>
              {search.hasNextPage && (
                <button
                  type="button"
                  onClick={() => void search.fetchNextPage()}
                  disabled={search.isFetchingNextPage}
                  className="mt-6 rounded-full bg-wash px-5 py-2.5 text-sm font-semibold transition-colors hover:bg-wash-strong disabled:opacity-60"
                >
                  {search.isFetchingNextPage ? 'Đang tải…' : 'Xem thêm kết quả'}
                </button>
              )}
            </section>
          )}
        </div>
      )}
    </Page>
  );
}
