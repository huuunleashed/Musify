import { ArrowDownToLine, Heart, LoaderCircle } from 'lucide-react';
import type { ReactNode } from 'react';
import { Artwork } from '@/design/Artwork';
import { useDownloads } from '@/downloads/store';
import type { Track } from '@/lib/api';
import { formatDuration } from '@/lib/format';
import { isFavorite, useLibrary } from '@/library/store';
import { usePlayer } from '@/player/store';
import { TrackMenu } from './TrackMenu';

export function PlayingBars() {
  return (
    <span className="eq-bars" aria-hidden="true">
      <span />
      <span />
      <span />
    </span>
  );
}

export function FavoriteButton({ track, className = '' }: { track: Track; className?: string }) {
  const favorite = useLibrary(isFavorite(track.id));
  const toggleFavorite = useLibrary((state) => state.toggleFavorite);
  return (
    <button
      type="button"
      onClick={() => toggleFavorite(track)}
      aria-pressed={favorite}
      aria-label={favorite ? `Bỏ yêu thích ${track.title}` : `Yêu thích ${track.title}`}
      className={`grid size-10 shrink-0 place-items-center rounded-full transition-[color,background-color,transform] duration-150 hover:bg-wash-strong active:scale-90 ${
        favorite ? 'text-accent' : 'text-ink-3 hover:text-ink'
      } ${className}`}
    >
      <Heart aria-hidden="true" className="size-5" fill={favorite ? 'currentColor' : 'none'} />
    </button>
  );
}

/** A small mark before the artist: on this device, or on its way. */
export function DownloadMark({ id }: { id: string }) {
  const state = useDownloads((downloads) =>
    id in downloads.saved
      ? 'saved'
      : id in downloads.active || downloads.waiting.some((track) => track.id === id)
        ? 'loading'
        : null,
  );
  if (!state) return null;
  return (
    <>
      {state === 'saved' ? (
        <ArrowDownToLine aria-hidden="true" className="size-3.5 shrink-0" />
      ) : (
        <LoaderCircle aria-hidden="true" className="size-3.5 shrink-0 animate-spin" />
      )}
      <span className="sr-only">{state === 'saved' ? 'Đã tải về máy.' : 'Đang tải về.'}</span>
    </>
  );
}

interface TrackRowProps {
  track: Track;
  /** The list this row belongs to; playing the row queues the whole list. */
  list: Track[];
  /** Position in the list, used to stagger the entrance. */
  index: number;
  /** Shown before the artwork: a chart rank or track number. */
  lead?: ReactNode;
  menuExtra?: (close: () => void) => ReactNode;
}

/** One track in a list: tap to play, heart to favourite, menu for the rest. */
export function TrackRow({ track, list, index, lead, menuExtra }: TrackRowProps) {
  const active = usePlayer((state) => state.current?.id === track.id);
  const play = usePlayer((state) => state.play);

  return (
    <li
      className="track-row group flex items-center gap-1 rounded-2xl transition-colors hover:bg-wash focus-within:bg-wash"
      style={{ animationDelay: `${Math.min(index, 14) * 22}ms` }}
    >
      <button
        type="button"
        onClick={() => play(track, list)}
        aria-current={active ? 'true' : undefined}
        className={`grid min-w-0 flex-1 items-center gap-3 rounded-2xl py-2 pl-2 text-left sm:gap-4 sm:pl-3 ${
          lead === undefined
            ? 'grid-cols-[3rem_minmax(0,1fr)_auto]'
            : 'grid-cols-[2.25rem_3rem_minmax(0,1fr)_auto]'
        }`}
      >
        {lead !== undefined && (
          <span className="font-display tabular text-center text-lg font-semibold text-ink-3 group-hover:text-ink">
            {active ? <PlayingBars /> : lead}
          </span>
        )}
        <Artwork url={track.thumbnail} className="rounded-art" />
        <span className="min-w-0">
          <span className={`block truncate font-medium ${active ? 'text-accent' : ''}`}>
            {track.title}
          </span>
          <span className="flex items-center gap-1.5 text-sm text-ink-2">
            <DownloadMark id={track.id} />
            <span className="truncate">{track.artist}</span>
          </span>
        </span>
        <span className="tabular text-sm text-ink-3 max-sm:hidden">
          {formatDuration(track.duration)}
        </span>
      </button>
      <FavoriteButton track={track} className="max-sm:hidden" />
      <TrackMenu track={track} extra={menuExtra} />
    </li>
  );
}
