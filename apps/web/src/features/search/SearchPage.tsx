import { keepPreviousData, useInfiniteQuery } from '@tanstack/react-query';
import { Search, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { EmptyState, ErrorNotice, Page, RowSkeletons } from '@/design/Page';
import { Glass } from '@/glass';
import { fetchSearch } from '@/lib/api';
import { useLibrary } from '@/library/store';
import { ArtistChip } from '@/tracks/ArtistChip';
import { TrackRow } from '@/tracks/TrackRow';

const DEBOUNCE_MS = 320;
const MIN_QUERY_LENGTH = 2;

function SearchField({
  value,
  onChange,
  autoFocus,
}: {
  value: string;
  onChange: (value: string) => void;
  autoFocus: boolean;
}) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <Glass
      as="form"
      role="search"
      onSubmit={(event) => {
        event.preventDefault();
        input.current?.blur(); // dismiss the on-screen keyboard
      }}
      optics={{ bezel: 14, refraction: 20 }}
      // Sticky so results scroll under the field, which is what the glass is for.
      className="sticky top-[max(0.75rem,env(safe-area-inset-top))] z-20 flex h-14 items-center gap-3 rounded-full pl-5 pr-2 md:top-20"
    >
      <Search aria-hidden="true" className="size-5 shrink-0 text-ink-2" />
      <input
        ref={input}
        type="search"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        placeholder="Bài hát, nghệ sĩ…"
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
  );
}

export default function SearchPage() {
  const [params, setParams] = useSearchParams();
  const committed = params.get('q') ?? '';
  const [draft, setDraft] = useState(committed);
  const recentSearches = useLibrary((state) => state.recentSearches);
  const rememberSearch = useLibrary((state) => state.rememberSearch);
  const clearRecentSearches = useLibrary((state) => state.clearRecentSearches);

  // The URL holds the query that was actually searched; typing only updates it after a pause.
  useEffect(() => {
    const next = draft.trim();
    if (next === committed) return;
    const timer = window.setTimeout(() => {
      setParams(next ? { q: next } : {}, { replace: true });
    }, DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [draft, committed, setParams]);

  const searchable = committed.length >= MIN_QUERY_LENGTH;
  const search = useInfiniteQuery({
    queryKey: ['search', committed],
    queryFn: ({ pageParam, signal }) => fetchSearch(committed, pageParam, signal),
    initialPageParam: 0,
    getNextPageParam: (last) => (last.hasMore ? last.offset + last.results.length : undefined),
    enabled: searchable,
    placeholderData: keepPreviousData,
  });

  const first = search.data?.pages[0];
  const tracks = search.data?.pages.flatMap((page) => page.results) ?? [];
  const artists = first?.artists ?? [];
  const found = tracks.length > 0 || artists.length > 0;

  // A search counts as "made" once it returns something, not on every keystroke.
  useEffect(() => {
    if (searchable && first && first.query === committed && found) rememberSearch(committed);
  }, [searchable, first, committed, found, rememberSearch]);

  return (
    <Page title={committed ? `Tìm “${committed}”` : 'Tìm kiếm'}>
      <h1 className="sr-only">Tìm kiếm</h1>
      <SearchField value={draft} onChange={setDraft} autoFocus={!committed} />

      {!searchable &&
        (recentSearches.length > 0 ? (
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
                      setParams({ q: term }, { replace: true });
                    }}
                    className="rounded-full bg-wash px-4 py-2 text-sm font-medium transition-colors hover:bg-wash-strong"
                  >
                    {term}
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ) : (
          <EmptyState title="Tìm bài hát hoặc nghệ sĩ" hint="Gõ ít nhất hai ký tự để bắt đầu." />
        ))}

      {searchable && search.isPending && <RowSkeletons />}
      {searchable && search.isError && (
        <ErrorNotice
          title="Không tìm kiếm được."
          error={search.error}
          onRetry={() => void search.refetch()}
        />
      )}
      {searchable && first && !found && (
        <EmptyState
          title={`Không thấy kết quả cho “${committed}”`}
          hint="Thử tên bài hát ngắn hơn, hoặc tên nghệ sĩ."
        />
      )}

      {searchable && found && (
        <div
          aria-busy={search.isPlaceholderData}
          className={`transition-opacity ${search.isPlaceholderData ? 'opacity-50' : ''}`}
        >
          {artists.length > 0 && (
            <section className="mt-10">
              <h2 className="font-display text-2xl font-bold">Nghệ sĩ</h2>
              <ul className="bleed scrollbar-none mt-4 flex snap-x gap-4 overflow-x-auto">
                {artists.map((artist) => (
                  <ArtistChip key={artist.id} artist={artist} />
                ))}
              </ul>
            </section>
          )}

          {tracks.length > 0 && (
            <section className="mt-10">
              <h2 className="font-display text-2xl font-bold">Bài hát</h2>
              <ol className="track-grid mt-3">
                {tracks.map((track, index) => (
                  <TrackRow key={track.id} track={track} list={tracks} index={index} />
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
