import { Play } from 'lucide-react';
import type { ReactNode } from 'react';
import { Artwork } from '@/design/Artwork';
import type { Track } from '@/lib/api';
import { usePlayer } from '@/player/store';

/** A titled row that scrolls sideways, snapping card by card. */
export function Shelf({
  title,
  subtitle,
  action,
  children,
}: {
  title: string;
  /** One line under the title, such as what a shelf is based on. */
  subtitle?: string;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="mt-12">
      <div className="flex items-baseline justify-between gap-4">
        <div className="min-w-0">
          <h2 className="font-display text-2xl font-bold sm:text-3xl">{title}</h2>
          {subtitle && <p className="mt-1 truncate text-sm text-ink-2">{subtitle}</p>}
        </div>
        {action}
      </div>
      {/*
        Bleeds to the page edge so cards scroll under the gutter instead of being clipped
        by it, with room above and below: a scroller clips both ways, and covers grow on hover.
      */}
      <ul className="bleed scrollbar-none mt-2 flex snap-x snap-mandatory gap-4 overflow-x-auto py-2 xl:gap-5">
        {children}
      </ul>
    </section>
  );
}

/** A track as a card on a shelf. Playing it queues the rest of the shelf. */
export function TrackCard({ track, list }: { track: Track; list: Track[] }) {
  const play = usePlayer((state) => state.play);
  const active = usePlayer((state) => state.current?.id === track.id);
  return (
    <li className="w-36 shrink-0 snap-start sm:w-44 xl:w-52 2xl:w-60">
      <button
        type="button"
        onClick={() => play(track, list)}
        className="group block w-full text-left"
      >
        <span className="relative block">
          <Artwork
            url={track.thumbnail}
            size="lg"
            className="rounded-2xl transition-transform duration-300 ease-(--ease-out-soft) group-hover:scale-[1.03] group-active:scale-[0.98]"
          />
          <span
            aria-hidden="true"
            className="absolute bottom-2 right-2 grid size-10 translate-y-1 place-items-center rounded-full bg-ink text-on-ink opacity-0 shadow-lg transition-[opacity,transform] duration-200 group-hover:translate-y-0 group-hover:opacity-100 group-focus-visible:translate-y-0 group-focus-visible:opacity-100"
          >
            <Play className="size-4 translate-x-px" fill="currentColor" />
          </span>
        </span>
        <span className={`mt-2 block truncate text-sm font-medium ${active ? 'text-accent' : ''}`}>
          {track.title}
        </span>
        <span className="block truncate text-xs text-ink-2">{track.artist}</span>
      </button>
    </li>
  );
}
