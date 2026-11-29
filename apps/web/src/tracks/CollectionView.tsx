import { ListPlus, Play, Shuffle } from 'lucide-react';
import type { ReactNode } from 'react';
import { usePageArt } from '@/design/ambient';
import { Artwork } from '@/design/Artwork';
import { toast } from '@/design/toast';
import { Glass } from '@/glass';
import type { Track } from '@/lib/api';
import { useLibrary } from '@/library/store';
import { usePlayer } from '@/player/store';
import { TrackRow } from './TrackRow';

/** Total length in words: "1 giờ 12 phút", "34 phút". */
export function totalLength(tracks: readonly Track[]): string {
  const seconds = tracks.reduce((sum, track) => sum + (track.duration ?? 0), 0);
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.round((seconds % 3600) / 60);
  if (hours > 0) return `${hours} giờ ${minutes} phút`;
  return `${minutes} phút`;
}

/** Four covers in a square, for a list made of many tracks. */
export function Mosaic({ tracks }: { tracks: readonly Track[] }) {
  const covers = tracks.filter((track) => track.thumbnail).slice(0, 4);
  if (covers.length < 4)
    return <Artwork url={covers[0]?.thumbnail ?? null} size="lg" className="w-full" />;
  return (
    <div className="grid aspect-square grid-cols-2 overflow-hidden">
      {covers.map((track) => (
        <Artwork key={track.id} url={track.thumbnail} size="lg" />
      ))}
    </div>
  );
}

interface CollectionViewProps {
  /** "Album", "Danh sách phát", "Mix". */
  eyebrow: string;
  title: string;
  /** Who made it, or what it is built from. */
  byline?: string;
  description?: string | null;
  /** The cover; a mosaic of the tracks when absent. */
  art?: string | null;
  tracks: Track[];
  /** Number the rows (an album), rather than leaving them bare. */
  numbered?: boolean;
  /** More below the list: related playlists, other versions. */
  children?: ReactNode;
}

/**
 * A list of tracks opened as a page: a big cover beside the title and the
 * actions (play, shuffle, keep it in the library), then the tracks.
 */
export function CollectionView({
  eyebrow,
  title,
  byline,
  description,
  art,
  tracks,
  numbered = false,
  children,
}: CollectionViewProps) {
  const play = usePlayer((state) => state.play);
  const shuffleOn = usePlayer((state) => state.shuffle);
  const toggleShuffle = usePlayer((state) => state.toggleShuffle);
  const createPlaylist = useLibrary((state) => state.createPlaylist);
  const addAll = useLibrary((state) => state.addAllToPlaylist);
  usePageArt(art ?? tracks[0]?.thumbnail ?? null);

  const first = tracks[0];
  const playAll = () => {
    if (!first) return;
    if (shuffleOn) toggleShuffle();
    play(first, tracks);
  };
  const shuffleAll = () => {
    const start = tracks[Math.floor(Math.random() * tracks.length)];
    if (!start) return;
    if (!shuffleOn) toggleShuffle();
    play(start, tracks);
  };
  const save = () => {
    const id = createPlaylist(title);
    if (!id) return;
    addAll(id, tracks);
    toast(`Đã lưu "${title}" vào thư viện`);
  };

  return (
    <>
      <header className="grid items-end gap-6 sm:grid-cols-[minmax(0,15rem)_minmax(0,1fr)] lg:grid-cols-[minmax(0,19rem)_minmax(0,1fr)] lg:gap-10">
        <div className="mx-auto w-56 overflow-hidden rounded-[1.75rem] shadow-[0_30px_80px_-30px_rgb(0_0_0/0.8)] sm:mx-0 sm:w-full">
          {art ? <Artwork url={art} size="lg" className="w-full" /> : <Mosaic tracks={tracks} />}
        </div>
        <div className="min-w-0">
          <p className="text-sm font-semibold uppercase tracking-wide text-ink-2">{eyebrow}</p>
          <h1 className="mt-1 font-display text-4xl font-bold leading-tight text-balance sm:text-5xl xl:text-6xl">
            {title}
          </h1>
          {byline && <p className="mt-2 text-lg text-ink-2">{byline}</p>}
          <p className="mt-1 text-sm text-ink-3">
            {tracks.length} bài · {totalLength(tracks)}
          </p>
          {description && (
            <p className="mt-3 line-clamp-3 max-w-3xl text-sm text-ink-2">{description}</p>
          )}
          <div className="mt-5 flex flex-wrap items-center gap-2">
            <Glass
              as="button"
              type="button"
              variant="tinted"
              onClick={playAll}
              disabled={!first}
              optics={{ bezel: 14, refraction: 20 }}
              className="inline-flex min-h-12 items-center gap-2 rounded-full px-6 font-semibold text-on-accent disabled:opacity-50"
            >
              <Play aria-hidden="true" className="size-5" fill="currentColor" />
              Phát
            </Glass>
            <button
              type="button"
              onClick={shuffleAll}
              disabled={!first}
              className="inline-flex min-h-12 items-center gap-2 rounded-full bg-wash px-5 font-semibold transition-colors hover:bg-wash-strong disabled:opacity-50"
            >
              <Shuffle aria-hidden="true" className="size-5" />
              Trộn bài
            </button>
            <button
              type="button"
              onClick={save}
              disabled={!first}
              className="inline-flex min-h-12 items-center gap-2 rounded-full bg-wash px-5 font-semibold transition-colors hover:bg-wash-strong disabled:opacity-50"
            >
              <ListPlus aria-hidden="true" className="size-5" />
              Lưu vào thư viện
            </button>
          </div>
        </div>
      </header>

      <ol className="mt-10">
        {tracks.map((track, index) => (
          <TrackRow
            key={track.id}
            track={track}
            list={tracks}
            index={index}
            lead={numbered ? index + 1 : undefined}
          />
        ))}
      </ol>
      {tracks.length === 0 && (
        <p className="mt-10 text-ink-2">Danh sách này chưa có bài nào phát được.</p>
      )}
      {children}
    </>
  );
}
