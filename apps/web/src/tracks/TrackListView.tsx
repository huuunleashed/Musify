import {
  ArrowDownNarrowWide,
  ArrowUpNarrowWide,
  ChevronDown,
  LayoutGrid,
  List,
  Rows3,
  Search,
} from 'lucide-react';
import { useMemo, useState, type ReactNode } from 'react';
import { create } from 'zustand';
import { Artwork } from '@/design/Artwork';
import { useDownloads } from '@/downloads/store';
import type { Track } from '@/lib/api';
import { formatDuration } from '@/lib/format';
import {
  filterTracks,
  NATURAL_DIRECTION,
  SORT_LABELS,
  sortTracks,
  type ListView,
  type SortDirection,
  type SortKey,
} from '@/library/sorting';
import { usePlayStats } from '@/library/statsStore';
import { usePlayer } from '@/player/store';
import { TrackMenu } from './TrackMenu';
import { DownloadMark, FavoriteButton, PlayingBars, TrackRow } from './TrackRow';

interface ViewChoice {
  view: ListView;
  sort: SortKey;
  direction: SortDirection;
}

const STORAGE_KEY = 'musify.listViews.v1';
const DEFAULT_CHOICE: ViewChoice = { view: 'list', sort: 'added', direction: 'desc' };

function loadChoices(): Record<string, ViewChoice> {
  try {
    const raw = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? '{}') as unknown;
    return typeof raw === 'object' && raw !== null ? (raw as Record<string, ViewChoice>) : {};
  } catch {
    return {};
  }
}

/** How each list was last shown on this device: a view per list, not one for all. */
const useListViews = create<{
  choices: Record<string, ViewChoice>;
  choose: (list: string, change: Partial<ViewChoice>) => void;
}>((set, get) => ({
  choices: loadChoices(),
  choose: (list, change) => {
    const choices = {
      ...get().choices,
      [list]: { ...DEFAULT_CHOICE, ...get().choices[list], ...change },
    };
    set({ choices });
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(choices));
    } catch {
      // Storage blocked: the choice lasts for this visit.
    }
  },
}));

const VIEWS: { id: ListView; label: string; icon: typeof List }[] = [
  { id: 'grid', label: 'Lưới ảnh bìa', icon: LayoutGrid },
  { id: 'list', label: 'Danh sách', icon: List },
  { id: 'detail', label: 'Chi tiết', icon: Rows3 },
];

const WHEN = new Intl.DateTimeFormat('vi-VN', {
  day: '2-digit',
  month: '2-digit',
  year: 'numeric',
});

function GridTile({ track, list }: { track: Track; list: Track[] }) {
  const play = usePlayer((state) => state.play);
  const active = usePlayer((state) => state.current?.id === track.id);
  return (
    <li className="min-w-0">
      <div className="group relative">
        <button
          type="button"
          onClick={() => play(track, list)}
          aria-label={`Phát ${track.title}`}
          className="block w-full"
        >
          <Artwork
            url={track.thumbnail}
            size="lg"
            className="rounded-2xl transition-transform duration-300 group-hover:scale-[1.03]"
          />
        </button>
        <span className="absolute right-1.5 top-1.5 rounded-full bg-canvas/70 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
          <TrackMenu track={track} />
        </span>
      </div>
      <p
        className={`mt-2 flex items-center gap-1.5 truncate text-sm font-medium ${active ? 'text-accent' : ''}`}
      >
        {active && <PlayingBars />}
        <span className="truncate">{track.title}</span>
      </p>
      <p className="flex items-center gap-1.5 text-xs text-ink-2">
        <DownloadMark id={track.id} />
        <span className="truncate">{track.artist}</span>
      </p>
    </li>
  );
}

function DetailRow({
  track,
  list,
  index,
  menuExtra,
}: {
  track: Track;
  list: Track[];
  index: number;
  menuExtra?: (track: Track) => (close: () => void) => ReactNode;
}) {
  const play = usePlayer((state) => state.play);
  const active = usePlayer((state) => state.current?.id === track.id);
  const stat = usePlayStats((state) => state.stats.find((item) => item.track.id === track.id));
  return (
    <tr className="group rounded-2xl hover:bg-wash focus-within:bg-wash">
      <td className="tabular w-10 rounded-l-2xl py-1.5 pl-3 text-center text-sm text-ink-3">
        {active ? <PlayingBars /> : index + 1}
      </td>
      <td className="max-w-0 py-1.5">
        <button
          type="button"
          onClick={() => play(track, list)}
          className="grid w-full grid-cols-[2.5rem_minmax(0,1fr)] items-center gap-3 text-left"
        >
          <Artwork url={track.thumbnail} className="rounded-art" />
          <span className="min-w-0">
            <span className={`block truncate font-medium ${active ? 'text-accent' : ''}`}>
              {track.title}
            </span>
            <span className="flex items-center gap-1.5 text-xs text-ink-2 lg:hidden">
              <DownloadMark id={track.id} />
              <span className="truncate">{track.artist}</span>
            </span>
          </span>
        </button>
      </td>
      <td className="max-w-0 truncate py-1.5 pr-4 text-sm text-ink-2 max-lg:hidden">
        {track.artist}
      </td>
      <td className="tabular py-1.5 pr-4 text-right text-sm text-ink-2 max-md:hidden">
        {stat?.count ?? 0}
      </td>
      <td className="tabular py-1.5 pr-4 text-sm text-ink-2 max-md:hidden">
        {stat ? WHEN.format(stat.lastPlayedAt) : '—'}
      </td>
      <td className="tabular py-1.5 pr-2 text-right text-sm text-ink-3">
        {formatDuration(track.duration)}
      </td>
      <td className="w-24 rounded-r-2xl py-1.5 pr-1">
        <span className="flex justify-end">
          <FavoriteButton track={track} className="max-sm:hidden" />
          <TrackMenu track={track} extra={menuExtra?.(track)} />
        </span>
      </td>
    </tr>
  );
}

interface TrackListViewProps {
  /** Remembers this list's view and order under this name. */
  name: string;
  tracks: Track[];
  /** Favourites keep the newest first; playlists the oldest first. */
  storedNewestFirst: boolean;
  /** Extra menu entries for a row (remove from this playlist…). */
  menuExtra?: (track: Track) => (close: () => void) => ReactNode;
  /** Buttons that act on the whole list, shown in the toolbar. */
  actions?: (shown: Track[]) => ReactNode;
  /** Offer "downloaded only"; pointless on the downloads list itself. */
  savedFilter?: boolean;
  className?: string;
}

/**
 * A list of the listener's own tracks with ways to look through it: as a grid
 * of covers, a list, or a detailed table; sorted by when added, name, artist,
 * last played, plays or length; filtered by text or to what is downloaded.
 * Playing a track queues the list as shown.
 */
export function TrackListView({
  name,
  tracks,
  storedNewestFirst,
  menuExtra,
  actions,
  savedFilter = true,
  className = '',
}: TrackListViewProps) {
  const stored = useListViews((state) => state.choices[name]);
  const choice = { ...DEFAULT_CHOICE, ...stored };
  const choose = useListViews((state) => state.choose);
  const statList = usePlayStats((state) => state.stats);
  const saved = useDownloads((state) => state.saved);
  const [text, setText] = useState('');
  const [onlySaved, setOnlySaved] = useState(false);

  const stats = useMemo(() => new Map(statList.map((stat) => [stat.track.id, stat])), [statList]);
  const shown = useMemo(() => {
    const sorted = sortTracks({ tracks, stats, storedNewestFirst }, choice.sort, choice.direction);
    const kept = onlySaved ? sorted.filter((track) => track.id in saved) : sorted;
    return filterTracks(kept, text);
  }, [tracks, stats, storedNewestFirst, choice.sort, choice.direction, onlySaved, saved, text]);

  const sortBy = (sort: SortKey) =>
    choose(name, {
      sort,
      direction:
        sort === choice.sort
          ? choice.direction === 'asc'
            ? 'desc'
            : 'asc'
          : NATURAL_DIRECTION[sort],
    });
  const header = (key: SortKey, label: string, className = '') => (
    <th scope="col" className={`py-2 pr-4 text-left text-xs font-semibold text-ink-2 ${className}`}>
      <button
        type="button"
        onClick={() => sortBy(key)}
        aria-sort={
          choice.sort === key
            ? choice.direction === 'asc'
              ? 'ascending'
              : 'descending'
            : undefined
        }
        className="inline-flex items-center gap-1 hover:text-ink"
      >
        {label}
        {choice.sort === key &&
          (choice.direction === 'asc' ? (
            <ArrowUpNarrowWide aria-hidden="true" className="size-3.5" />
          ) : (
            <ArrowDownNarrowWide aria-hidden="true" className="size-3.5" />
          ))}
      </button>
    </th>
  );

  return (
    <div className={className}>
      <div className="mt-6 flex flex-wrap items-center gap-2">
        {actions?.(shown)}
        <span className="flex-1" />
        <label className="flex h-10 min-w-40 flex-1 items-center gap-2 rounded-full bg-wash px-4 sm:max-w-xs">
          <Search aria-hidden="true" className="size-4 shrink-0 text-ink-3" />
          <input
            type="search"
            value={text}
            onChange={(event) => setText(event.target.value)}
            placeholder="Lọc theo tên, nghệ sĩ"
            aria-label="Lọc danh sách"
            className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-ink-3"
          />
        </label>
        {savedFilter && (
          <button
            type="button"
            aria-pressed={onlySaved}
            onClick={() => setOnlySaved(!onlySaved)}
            className="h-10 rounded-full bg-wash px-4 text-sm font-medium transition-colors hover:bg-wash-strong aria-pressed:bg-ink aria-pressed:text-on-ink"
          >
            Đã tải về
          </button>
        )}
        <label className="relative inline-flex items-center">
          <span className="sr-only">Sắp xếp theo</span>
          <select
            value={choice.sort}
            onChange={(event) => {
              const sort = event.target.value as SortKey;
              choose(name, { sort, direction: NATURAL_DIRECTION[sort] });
            }}
            className="h-10 appearance-none rounded-full bg-wash pl-4 pr-9 text-sm font-medium transition-colors hover:bg-wash-strong"
          >
            {(Object.keys(SORT_LABELS) as SortKey[]).map((key) => (
              <option key={key} value={key}>
                {SORT_LABELS[key]}
              </option>
            ))}
          </select>
          <ChevronDown
            aria-hidden="true"
            className="pointer-events-none absolute right-3 size-4 text-ink-2"
          />
        </label>
        <button
          type="button"
          onClick={() => choose(name, { direction: choice.direction === 'asc' ? 'desc' : 'asc' })}
          aria-label={
            choice.direction === 'asc'
              ? 'Đang xếp tăng dần; đổi sang giảm dần'
              : 'Đang xếp giảm dần; đổi sang tăng dần'
          }
          className="grid size-10 place-items-center rounded-full bg-wash text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink"
        >
          {choice.direction === 'asc' ? (
            <ArrowUpNarrowWide aria-hidden="true" className="size-4" />
          ) : (
            <ArrowDownNarrowWide aria-hidden="true" className="size-4" />
          )}
        </button>
        <div
          role="group"
          aria-label="Kiểu hiển thị"
          className="inline-flex gap-0.5 rounded-full bg-wash p-1"
        >
          {VIEWS.map((item) => (
            <button
              key={item.id}
              type="button"
              aria-pressed={choice.view === item.id}
              aria-label={item.label}
              title={item.label}
              onClick={() => choose(name, { view: item.id })}
              className="grid size-8 place-items-center rounded-full text-ink-2 transition-colors hover:text-ink aria-pressed:bg-ink aria-pressed:text-on-ink"
            >
              <item.icon aria-hidden="true" className="size-4" />
            </button>
          ))}
        </div>
      </div>

      {shown.length === 0 ? (
        <p className="mt-8 text-ink-2">Không có bài nào khớp bộ lọc.</p>
      ) : choice.view === 'grid' ? (
        <ul className="mt-6 grid grid-cols-2 gap-x-4 gap-y-6 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-8">
          {shown.map((track) => (
            <GridTile key={track.id} track={track} list={shown} />
          ))}
        </ul>
      ) : choice.view === 'detail' ? (
        <table className="mt-6 w-full table-fixed border-separate border-spacing-0">
          <thead>
            <tr>
              <th scope="col" className="w-10 py-2 text-xs font-semibold text-ink-3">
                #
              </th>
              {header('title', 'Tiêu đề')}
              {header('artist', 'Nghệ sĩ', 'max-lg:hidden')}
              {header('plays', 'Lượt nghe', 'w-24 text-right max-md:hidden')}
              {header('recent', 'Nghe gần nhất', 'w-36 max-md:hidden')}
              {header('length', 'Thời lượng', 'w-24')}
              <th scope="col" className="w-24">
                <span className="sr-only">Thao tác</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {shown.map((track, index) => (
              <DetailRow
                key={track.id}
                track={track}
                list={shown}
                index={index}
                menuExtra={menuExtra}
              />
            ))}
          </tbody>
        </table>
      ) : (
        <ol className="track-grid mt-6">
          {shown.map((track, index) => (
            <TrackRow
              key={track.id}
              track={track}
              list={shown}
              index={index}
              menuExtra={menuExtra?.(track)}
            />
          ))}
        </ol>
      )}
    </div>
  );
}
