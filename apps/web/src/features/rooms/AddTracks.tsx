import { useQuery } from '@tanstack/react-query';
import { Check, Plus, Search } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Artwork } from '@/design/Artwork';
import { fetchSearch } from '@/lib/api';
import { addsDirectly, MAX_NOTE_LENGTH, type QueuedTrack, type Suggestion } from '@/rooms/protocol';
import { useRooms } from '@/rooms/store';

const DEBOUNCE_MS = 320;
const MIN_QUERY_LENGTH = 2;
/** A handful is enough to pick from; the search page has the rest. */
const RESULT_COUNT = 6;
const NO_QUEUE: QueuedTrack[] = [];
const NO_SUGGESTIONS: Suggestion[] = [];

/** Find a track without leaving the room, and send it to the queue (or to the host). */
export function AddTracks() {
  const direct = useRooms(
    (state) => state.live !== null && addsDirectly(state.live.room, state.userId),
  );
  const queue = useRooms((state) => state.live?.queue ?? NO_QUEUE);
  const suggestions = useRooms((state) => state.live?.suggestions ?? NO_SUGGESTIONS);
  const addTrack = useRooms((state) => state.addTrack);
  const [draft, setDraft] = useState('');
  const [query, setQuery] = useState('');
  const [note, setNote] = useState('');

  useEffect(() => {
    const timer = window.setTimeout(() => setQuery(draft.trim()), DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [draft]);

  const enabled = query.length >= MIN_QUERY_LENGTH;
  const search = useQuery({
    queryKey: ['room-search', query],
    queryFn: ({ signal }) => fetchSearch(query, 0, signal),
    enabled,
  });
  const results = enabled ? (search.data?.results.slice(0, RESULT_COUNT) ?? []) : [];
  const sent = new Set([
    ...queue.map((track) => track.id),
    ...suggestions.map((suggestion) => suggestion.track.id),
  ]);
  const verb = direct ? 'Thêm vào hàng chờ chung' : 'Đề xuất cho phòng';

  return (
    <div>
      <label className="flex h-12 items-center gap-3 rounded-full bg-wash pl-5 pr-4 focus-within:bg-wash-strong">
        <Search aria-hidden="true" className="size-4 shrink-0 text-ink-2" />
        <input
          type="search"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          placeholder={direct ? 'Tìm bài để thêm vào hàng chờ' : 'Tìm bài để đề xuất'}
          aria-label={
            direct ? 'Tìm bài để thêm vào hàng chờ chung' : 'Tìm bài để đề xuất cho phòng'
          }
          autoComplete="off"
          enterKeyHint="search"
          className="min-w-0 flex-1 bg-transparent outline-none placeholder:text-ink-3 [&::-webkit-search-cancel-button]:hidden"
        />
      </label>

      {enabled && search.isPending && (
        <div aria-hidden="true" className="mt-2 space-y-1">
          {Array.from({ length: 3 }, (_, index) => (
            <div key={index} className="h-14 animate-pulse rounded-xl bg-wash" />
          ))}
        </div>
      )}
      {enabled && search.isError && (
        <p role="alert" className="mt-3 text-sm text-warn">
          Không tìm được lúc này. Thử lại sau giây lát.
        </p>
      )}
      {enabled && search.isSuccess && results.length === 0 && (
        <p className="mt-3 text-sm text-ink-2">Không thấy bài nào cho “{query}”.</p>
      )}
      {results.length > 0 && (
        <>
          {/* A suggestion goes to the host, who may like to know why. */}
          {!direct && (
            <input
              value={note}
              onChange={(event) => setNote(event.target.value)}
              placeholder="Lời nhắn kèm đề xuất (không bắt buộc)"
              aria-label="Lời nhắn kèm đề xuất"
              maxLength={MAX_NOTE_LENGTH}
              autoComplete="off"
              className="mt-2 w-full rounded-full bg-wash px-5 py-2.5 text-sm placeholder:text-ink-3 focus:bg-wash-strong"
            />
          )}
          <ul className="track-grid mt-2" aria-label="Kết quả tìm kiếm">
            {results.map((track) => {
              const done = sent.has(track.id);
              return (
                <li key={track.id} className="flex items-center gap-1 rounded-xl">
                  <div className="grid min-w-0 flex-1 grid-cols-[2.75rem_minmax(0,1fr)] items-center gap-3 px-2 py-1.5">
                    <Artwork url={track.thumbnail} className="rounded-art" />
                    <span className="min-w-0">
                      <span className="block truncate text-sm font-medium">{track.title}</span>
                      <span className="block truncate text-xs text-ink-2">{track.artist}</span>
                    </span>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      addTrack(track, note);
                      setNote('');
                    }}
                    disabled={done}
                    aria-label={done ? `${track.title} đã được gửi` : `${verb}: ${track.title}`}
                    className="grid size-10 shrink-0 place-items-center rounded-full bg-wash transition-colors hover:bg-wash-strong disabled:bg-transparent disabled:text-ink-3"
                  >
                    {done ? (
                      <Check aria-hidden="true" className="size-4" />
                    ) : (
                      <Plus aria-hidden="true" className="size-4" />
                    )}
                  </button>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}
