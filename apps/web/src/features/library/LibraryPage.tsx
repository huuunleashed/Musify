import { ArrowDownToLine, Import, ListMusic, Play, Plus, Trash2, X } from 'lucide-react';
import { useState, type SubmitEvent } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router';
import { usePageArt } from '@/design/ambient';
import { Artwork } from '@/design/Artwork';
import { EmptyState, Page, PageTitle } from '@/design/Page';
import { MenuItem } from '@/design/Popover';
import { toast } from '@/design/toast';
import { formatBytes, fraction, progressLabel } from '@/downloads/model';
import { useDownloads } from '@/downloads/store';
import { Glass } from '@/glass';
import type { Track } from '@/lib/api';
import type { Playlist } from '@/library/model';
import { useLibrary } from '@/library/store';
import { usePlayer } from '@/player/store';
import { SendListToRoom } from '@/rooms/SendListToRoom';
import { TrackRow } from '@/tracks/TrackRow';
import { ImportPlaylist } from './ImportPlaylist';

const TABS = [
  { id: 'favorites', label: 'Yêu thích' },
  { id: 'playlists', label: 'Playlist' },
  { id: 'downloads', label: 'Đã tải' },
  { id: 'history', label: 'Lịch sử' },
] as const;
type TabId = (typeof TABS)[number]['id'];

const DAY_FORMAT = new Intl.DateTimeFormat('vi-VN', {
  weekday: 'long',
  day: 'numeric',
  month: 'long',
});

function PlayAll({ tracks }: { tracks: Track[] }) {
  const play = usePlayer((state) => state.play);
  const [first] = tracks;
  if (!first) return null;
  return (
    <Glass
      as="button"
      type="button"
      variant="tinted"
      onClick={() => play(first, tracks)}
      optics={{ bezel: 12, refraction: 16 }}
      className="inline-flex items-center gap-2 rounded-full px-6 py-3 font-semibold text-on-accent transition-transform duration-150 active:scale-95"
    >
      <Play aria-hidden="true" className="size-4" fill="currentColor" />
      Phát tất cả
    </Glass>
  );
}

/** Queues every track of a list that is not on the device yet. Hidden once they all are. */
function DownloadAll({ tracks }: { tracks: Track[] }) {
  const missing = useDownloads(
    (state) =>
      tracks.filter(
        (track) =>
          !(track.id in state.saved) &&
          !(track.id in state.active) &&
          !state.waiting.some((item) => item.id === track.id),
      ).length,
  );
  const downloadAll = useDownloads((state) => state.downloadAll);
  if (missing === 0) return null;
  return (
    <button
      type="button"
      onClick={() => {
        const queued = downloadAll(tracks);
        if (queued > 0) toast(`Đang tải ${queued} bài về máy`);
      }}
      className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong"
    >
      <ArrowDownToLine aria-hidden="true" className="size-4" />
      {missing === tracks.length ? 'Tải tất cả' : `Tải ${missing} bài còn lại`}
    </button>
  );
}

function Transfers() {
  const active = useDownloads((state) => state.active);
  const waiting = useDownloads((state) => state.waiting);
  const cancel = useDownloads((state) => state.cancel);
  const transfers = Object.values(active);
  if (transfers.length === 0 && waiting.length === 0) return null;

  return (
    <section aria-label="Đang tải về" className="mt-8">
      <h2 className="text-sm font-semibold text-ink-2">
        Đang tải {transfers.length + waiting.length} bài
      </h2>
      <ul className="track-grid mt-2">
        {transfers.map((transfer) => {
          const done = fraction(transfer);
          return (
            <li key={transfer.track.id} className="flex items-center gap-3 px-2 py-2">
              <Artwork url={transfer.track.thumbnail} className="size-11 shrink-0 rounded-art" />
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm font-medium">{transfer.track.title}</p>
                <div
                  role="progressbar"
                  aria-label={`Tải ${transfer.track.title}`}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={done === null ? undefined : Math.floor(done * 100)}
                  className="mt-2 h-1 overflow-hidden rounded-full bg-wash"
                >
                  <div
                    className={`h-full origin-left rounded-full bg-accent transition-transform duration-200 ease-linear ${
                      done === null ? 'animate-pulse' : ''
                    }`}
                    style={{ transform: `scaleX(${done ?? 1})` }}
                  />
                </div>
              </div>
              <span className="tabular w-14 shrink-0 text-right text-xs text-ink-2">
                {progressLabel(transfer) || '…'}
              </span>
              <button
                type="button"
                onClick={() => cancel(transfer.track.id)}
                aria-label={`Hủy tải ${transfer.track.title}`}
                className="grid size-10 shrink-0 place-items-center rounded-full text-ink-3 hover:bg-wash-strong hover:text-ink"
              >
                <X aria-hidden="true" className="size-4" />
              </button>
            </li>
          );
        })}
      </ul>
      {waiting.length > 0 && (
        <p className="mt-1 px-2 text-sm text-ink-3">{waiting.length} bài nữa đang chờ lượt.</p>
      )}
    </section>
  );
}

function Downloads() {
  const ready = useDownloads((state) => state.ready);
  const supported = useDownloads((state) => state.supported);
  const saved = useDownloads((state) => state.saved);
  const busy = useDownloads((state) => Object.keys(state.active).length + state.waiting.length > 0);
  const quota = useDownloads((state) => state.quota);
  const usage = useDownloads((state) => state.usage);
  const clear = useDownloads((state) => state.clear);
  const [confirming, setConfirming] = useState(false);

  if (!supported) {
    return (
      <EmptyState
        title="Không lưu được nhạc ở đây"
        hint="Trình duyệt này không cho Musify dùng bộ nhớ (thường gặp ở chế độ ẩn danh). Mở Musify ở cửa sổ thường để tải nhạc."
      />
    );
  }
  if (!ready) {
    return <div aria-hidden="true" className="mt-8 h-16 animate-pulse rounded-2xl bg-wash" />;
  }

  const rows = Object.values(saved).sort((a, b) => b.savedAt - a.savedAt);
  const tracks = rows.map((row) => row.track);
  const total = rows.reduce((sum, row) => sum + row.size, 0);

  if (rows.length === 0 && !busy) {
    return (
      <EmptyState
        title="Chưa có bài nào trên máy"
        hint="Mở menu của một bài hát và chọn “Tải về để nghe offline”. Bài đã tải phát được cả khi không có mạng."
      />
    );
  }

  return (
    <>
      <Transfers />
      {rows.length > 0 && (
        <>
          <p className="mt-6 text-sm text-ink-2">
            {rows.length} bài · {formatBytes(total)}
            {quota !== null &&
              usage !== null &&
              ` · máy còn cho phép ${formatBytes(Math.max(0, quota - usage))}`}
          </p>
          <div className="mt-4 flex flex-wrap items-center gap-3">
            <PlayAll tracks={tracks} />
            {confirming ? (
              <span
                role="group"
                aria-label="Xác nhận xóa nhạc đã tải"
                className="inline-flex items-center gap-2"
              >
                <button
                  type="button"
                  onClick={() => {
                    setConfirming(false);
                    void clear().then(() => toast('Đã xóa toàn bộ nhạc đã tải'));
                  }}
                  className="rounded-full bg-danger px-5 py-3 font-semibold text-on-ink"
                >
                  Xóa hết
                </button>
                <button
                  type="button"
                  onClick={() => setConfirming(false)}
                  className="rounded-full bg-wash px-5 py-3 font-semibold hover:bg-wash-strong"
                >
                  Giữ lại
                </button>
              </span>
            ) : (
              <button
                type="button"
                onClick={() => setConfirming(true)}
                className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong"
              >
                <Trash2 aria-hidden="true" className="size-4" />
                Xóa tất cả
              </button>
            )}
          </div>
          <ol className="track-grid mt-6">
            {tracks.map((track, index) => (
              <TrackRow key={track.id} track={track} list={tracks} index={index} />
            ))}
          </ol>
        </>
      )}
    </>
  );
}

function Favorites() {
  const favorites = useLibrary((state) => state.favorites);
  if (favorites.length === 0) {
    return (
      <EmptyState
        title="Chưa có bài yêu thích"
        hint="Nhấn biểu tượng trái tim trên bất kỳ bài nào để lưu vào đây."
      />
    );
  }
  return (
    <>
      <div className="mt-6 flex flex-wrap items-center gap-3">
        <PlayAll tracks={favorites} />
        <DownloadAll tracks={favorites} />
        <SendListToRoom tracks={favorites} name="Yêu thích" />
      </div>
      <ol className="track-grid mt-6">
        {favorites.map((track, index) => (
          <TrackRow key={track.id} track={track} list={favorites} index={index} />
        ))}
      </ol>
    </>
  );
}

function PlaylistCover({ playlist }: { playlist: Playlist }) {
  const covers = playlist.tracks.slice(0, 4);
  if (covers.length < 4) {
    return covers[0] ? (
      <Artwork url={covers[0].thumbnail} size="lg" className="rounded-2xl" />
    ) : (
      <div className="grid aspect-square place-items-center rounded-2xl bg-wash text-ink-3">
        <ListMusic aria-hidden="true" className="size-10" />
      </div>
    );
  }
  return (
    <div className="grid aspect-square grid-cols-2 overflow-hidden rounded-2xl">
      {covers.map((track) => (
        <Artwork key={track.id} url={track.thumbnail} />
      ))}
    </div>
  );
}

function Playlists() {
  const playlists = useLibrary((state) => state.playlists);
  const createPlaylist = useLibrary((state) => state.createPlaylist);
  const navigate = useNavigate();
  const [name, setName] = useState('');
  const [importing, setImporting] = useState(false);

  const create = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    const id = createPlaylist(name);
    if (id) void navigate(`/library/playlist/${id}`);
  };

  return (
    <>
      <div className="mt-6 flex flex-col gap-2 sm:flex-row sm:items-center">
        <form onSubmit={create} className="flex gap-2 sm:flex-1 lg:max-w-xl">
          <input
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="Tên playlist mới"
            aria-label="Tên playlist mới"
            maxLength={80}
            className="min-w-0 flex-1 rounded-full bg-wash px-5 py-3 placeholder:text-ink-3"
          />
          <button
            type="submit"
            disabled={!name.trim()}
            className="inline-flex shrink-0 items-center gap-2 rounded-full bg-ink px-5 py-3 font-semibold text-on-ink disabled:opacity-40"
          >
            <Plus aria-hidden="true" className="size-4" />
            Tạo
          </button>
        </form>
        {!importing && (
          <button
            type="button"
            onClick={() => setImporting(true)}
            className="inline-flex shrink-0 items-center justify-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong"
          >
            <Import aria-hidden="true" className="size-4" />
            Nhập playlist
          </button>
        )}
      </div>
      {importing && <ImportPlaylist onClose={() => setImporting(false)} />}

      {playlists.length === 0 ? (
        <EmptyState
          title="Chưa có playlist"
          hint="Đặt tên ở trên để tạo, nhập từ YouTube hay Spotify, hoặc chọn “Thêm vào playlist” từ menu của một bài hát."
        />
      ) : (
        <ul className="card-grid mt-8">
          {playlists.map((playlist) => (
            <li key={playlist.id}>
              <Link to={`/library/playlist/${playlist.id}`} className="group block">
                <span className="block transition-transform duration-300 group-hover:scale-[1.03]">
                  <PlaylistCover playlist={playlist} />
                </span>
                <span className="mt-2 block truncate font-medium">{playlist.name}</span>
                <span className="block text-sm text-ink-2">{playlist.tracks.length} bài</span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

function History() {
  const history = useLibrary((state) => state.history);
  const clearHistory = useLibrary((state) => state.clearHistory);
  if (history.length === 0) {
    return (
      <EmptyState title="Chưa có lịch sử nghe" hint="Những bài bạn phát sẽ xuất hiện ở đây." />
    );
  }

  // Group consecutive entries by calendar day.
  const tracks = history.map((entry) => entry.track);
  const days: { label: string; entries: { track: Track; index: number }[] }[] = [];
  history.forEach((entry, index) => {
    const label = DAY_FORMAT.format(entry.playedAt);
    const last = days.at(-1);
    if (last?.label === label) last.entries.push({ track: entry.track, index });
    else days.push({ label, entries: [{ track: entry.track, index }] });
  });

  return (
    <>
      <button
        type="button"
        onClick={() => {
          clearHistory();
          toast('Đã xóa lịch sử nghe');
        }}
        className="mt-6 inline-flex items-center gap-2 rounded-full bg-wash px-4 py-2 text-sm font-semibold transition-colors hover:bg-wash-strong"
      >
        <Trash2 aria-hidden="true" className="size-4" />
        Xóa lịch sử
      </button>
      {days.map((day) => (
        <section key={day.label} className="mt-8">
          <h2 className="text-sm font-semibold text-ink-2 first-letter:uppercase">{day.label}</h2>
          <ol className="track-grid mt-2">
            {day.entries.map(({ track, index }) => (
              <TrackRow key={track.id} track={track} list={tracks} index={index} />
            ))}
          </ol>
        </section>
      ))}
    </>
  );
}

export default function LibraryPage() {
  const [params, setParams] = useSearchParams();
  const requested = params.get('tab');
  const tab: TabId = TABS.find((item) => item.id === requested)?.id ?? 'favorites';
  const lead = useLibrary((state) => state.favorites[0]?.thumbnail ?? null);
  usePageArt(lead);

  return (
    <Page title="Thư viện">
      <PageTitle>Thư viện</PageTitle>
      <div
        role="group"
        aria-label="Mục thư viện"
        className="scrollbar-none mt-6 inline-flex max-w-full gap-1 overflow-x-auto rounded-full bg-wash p-1"
      >
        {TABS.map((item) => (
          <button
            key={item.id}
            type="button"
            aria-pressed={tab === item.id}
            onClick={() =>
              setParams(item.id === 'favorites' ? {} : { tab: item.id }, { replace: true })
            }
            className={`whitespace-nowrap rounded-full px-3 py-2 text-sm font-medium transition-colors sm:px-4 ${
              tab === item.id ? 'bg-ink text-on-ink' : 'text-ink-2 hover:text-ink'
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>

      <div>
        {tab === 'favorites' && <Favorites />}
        {tab === 'playlists' && <Playlists />}
        {tab === 'downloads' && <Downloads />}
        {tab === 'history' && <History />}
      </div>
    </Page>
  );
}

/** `/library/playlist/:id` */
export function PlaylistPage() {
  const { id = '' } = useParams();
  const navigate = useNavigate();
  const playlist = useLibrary((state) => state.playlists.find((item) => item.id === id));
  const renamePlaylist = useLibrary((state) => state.renamePlaylist);
  const deletePlaylist = useLibrary((state) => state.deletePlaylist);
  const removeFromPlaylist = useLibrary((state) => state.removeFromPlaylist);
  const [confirming, setConfirming] = useState(false);
  usePageArt(playlist?.tracks[0]?.thumbnail ?? null);

  if (!playlist) {
    return (
      <Page>
        <EmptyState
          title="Không tìm thấy playlist"
          hint="Playlist này có thể đã bị xóa."
          action={
            <Link to="/library?tab=playlists" className="font-semibold underline">
              Về Thư viện
            </Link>
          }
        />
      </Page>
    );
  }

  return (
    <Page title={playlist.name}>
      {/* Wide screens: what the playlist is stays on the left; its tracks fill the rest. */}
      <div className="lg:grid lg:grid-cols-[minmax(0,18rem)_minmax(0,1fr)] lg:gap-x-12 2xl:grid-cols-[minmax(0,24rem)_minmax(0,1fr)]">
        <div className="lg:sticky lg:top-24 lg:self-start">
          <div className="mb-6 hidden lg:block">
            <PlaylistCover playlist={playlist} />
          </div>
          <p className="text-sm font-medium text-ink-2">Playlist · {playlist.tracks.length} bài</p>
          <h1 className="mt-1">
            <input
              key={playlist.id}
              defaultValue={playlist.name}
              aria-label="Tên playlist"
              maxLength={80}
              onBlur={(event) => {
                renamePlaylist(playlist.id, event.target.value);
                // An emptied name is rejected by the store; show what was kept.
                event.target.value =
                  useLibrary.getState().playlists.find((item) => item.id === id)?.name ?? '';
              }}
              onKeyDown={(event) => {
                if (event.key === 'Enter') event.currentTarget.blur();
              }}
              className="font-display w-full rounded-2xl bg-transparent text-[clamp(2.25rem,6vw,4.5rem)] font-extrabold leading-none hover:bg-wash focus:bg-wash lg:text-4xl 2xl:text-5xl"
            />
          </h1>

          <div className="mt-6 flex flex-wrap items-center gap-3">
            <PlayAll tracks={playlist.tracks} />
            <DownloadAll tracks={playlist.tracks} />
            <SendListToRoom tracks={playlist.tracks} name={playlist.name} />
            {confirming ? (
              <span
                role="group"
                aria-label="Xác nhận xóa playlist"
                className="inline-flex items-center gap-2"
              >
                <button
                  type="button"
                  onClick={() => {
                    deletePlaylist(playlist.id);
                    toast(`Đã xóa “${playlist.name}”`);
                    void navigate('/library?tab=playlists', { replace: true });
                  }}
                  className="rounded-full bg-danger px-5 py-3 font-semibold text-on-ink"
                >
                  Xóa hẳn
                </button>
                <button
                  type="button"
                  onClick={() => setConfirming(false)}
                  className="rounded-full bg-wash px-5 py-3 font-semibold hover:bg-wash-strong"
                >
                  Giữ lại
                </button>
              </span>
            ) : (
              <button
                type="button"
                onClick={() => setConfirming(true)}
                className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong"
              >
                <Trash2 aria-hidden="true" className="size-4" />
                Xóa playlist
              </button>
            )}
          </div>
        </div>

        <div className="min-w-0">
          {playlist.tracks.length === 0 ? (
            <EmptyState
              title="Playlist còn trống"
              hint="Mở menu của một bài hát và chọn “Thêm vào playlist”."
              action={
                <Link to="/search" className="font-semibold underline">
                  Tìm bài hát
                </Link>
              }
            />
          ) : (
            <ol className="track-grid mt-6 lg:mt-0">
              {playlist.tracks.map((track, index) => (
                <TrackRow
                  key={track.id}
                  track={track}
                  list={playlist.tracks}
                  index={index}
                  lead={index + 1}
                  menuExtra={(close) => (
                    <MenuItem
                      danger
                      icon={<Trash2 className="size-4" />}
                      onSelect={() => {
                        removeFromPlaylist(playlist.id, track.id);
                        toast('Đã xóa khỏi playlist');
                        close();
                      }}
                    >
                      Xóa khỏi playlist này
                    </MenuItem>
                  )}
                />
              ))}
            </ol>
          )}
        </div>
      </div>
    </Page>
  );
}
