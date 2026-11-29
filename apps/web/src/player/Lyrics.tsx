import { useQuery } from '@tanstack/react-query';
import { useEffect, useMemo, useRef } from 'react';
import { motionIsReduced } from '@/design/motion';
import { savedLyrics } from '@/downloads/store';
import { fetchLyrics, type Track } from '@/lib/api';
import { activeLineIndex, parseLrc, type LyricLine } from '@/lib/lrc';
import { lyricFace, useLyricFont, type LyricFace, type LyricFont } from './lyricFont';
import { usePlayer } from './store';

/** After the listener scrolls the lyrics by hand, leave them alone for this long. */
const MANUAL_SCROLL_GRACE_MS = 4000;
/** Lines light up slightly early so the eye arrives with the voice. */
const LEAD_SECONDS = 0.25;

function SyncedLyrics({ lines, face }: { lines: LyricLine[]; face: LyricFace }) {
  // Selecting the index (not the position) re-renders once per line, not four times a second.
  const active = usePlayer((state) => activeLineIndex(lines, state.position + LEAD_SECONDS));
  const seek = usePlayer((state) => state.seek);
  const list = useRef<HTMLOListElement | null>(null);
  const current = useRef<HTMLLIElement | null>(null);
  const lastManualScroll = useRef(0);

  // Scroll the lyrics column itself. `scrollIntoView` would also scroll every
  // ancestor, dragging the whole player away from its controls.
  useEffect(() => {
    const line = current.current;
    const scroller = list.current?.parentElement;
    if (!line || !scroller) return;
    if (performance.now() - lastManualScroll.current < MANUAL_SCROLL_GRACE_MS) return;

    const lineBox = line.getBoundingClientRect();
    const scrollerBox = scroller.getBoundingClientRect();
    const offset = lineBox.top - scrollerBox.top - (scrollerBox.height - lineBox.height) / 2;
    const reduced = motionIsReduced();
    scroller.scrollBy({ top: offset, behavior: reduced ? 'auto' : 'smooth' });
  }, [active]);

  useEffect(() => {
    const scroller = list.current?.parentElement;
    if (!scroller) return;
    const mark = () => {
      lastManualScroll.current = performance.now();
    };
    scroller.addEventListener('wheel', mark, { passive: true });
    scroller.addEventListener('touchmove', mark, { passive: true });
    return () => {
      scroller.removeEventListener('wheel', mark);
      scroller.removeEventListener('touchmove', mark);
    };
  }, []);

  return (
    // Padding lets the first and last lines reach the middle of the column.
    <ol
      ref={list}
      className="space-y-3 py-[26dvh]"
      style={{
        fontFamily: face.family,
        fontWeight: face.weight,
        fontSize: face.sizeAdjust ? `${face.sizeAdjust}em` : undefined,
      }}
    >
      {lines.map((line, index) => (
        <li key={`${line.time}-${index}`} ref={index === active ? current : undefined}>
          <button
            type="button"
            onClick={() => seek(line.time)}
            tabIndex={-1}
            aria-current={index === active ? 'true' : undefined}
            className="lyric-line block w-full text-left text-[1.5em] leading-snug sm:text-[1.875em]"
          >
            {line.text || '♪'}
          </button>
        </li>
      ))}
    </ol>
  );
}

/**
 * Lyrics for the playing track: timed and tappable when the server has them,
 * plain otherwise. In the listener's lyric font unless `font` says otherwise.
 */
export function Lyrics({ track, font }: { track: Track; font?: LyricFont }) {
  const chosen = useLyricFont((state) => state.font);
  const face = lyricFace(font ?? chosen);
  const lyrics = useQuery({
    queryKey: ['lyrics', track.id],
    queryFn: ({ signal }) => {
      // A downloaded track brings its lyrics along: no request, and they work offline.
      const kept = savedLyrics(track.id);
      return kept === undefined ? fetchLyrics(track, signal) : kept;
    },
    staleTime: Infinity,
  });
  const synced = lyrics.data?.synced;
  const lines = useMemo(() => (synced ? parseLrc(synced) : []), [synced]);

  if (lyrics.isPending) {
    return (
      <div aria-hidden="true" className="space-y-4 pt-6">
        {[80, 60, 72, 48, 66].map((width) => (
          <div
            key={width}
            className="h-7 animate-pulse rounded-full bg-wash"
            style={{ width: `${width}%` }}
          />
        ))}
      </div>
    );
  }
  if (lyrics.isError) {
    return (
      <p className="pt-6 text-ink-2">
        Không tải được lời bài hát.{' '}
        <button
          type="button"
          onClick={() => void lyrics.refetch()}
          className="font-semibold text-ink underline"
        >
          Thử lại
        </button>
      </p>
    );
  }
  if (lyrics.data?.instrumental) return <p className="pt-6 text-ink-2">Bản nhạc không lời.</p>;
  if (lines.length > 0) return <SyncedLyrics lines={lines} face={face} />;
  if (lyrics.data?.plain) {
    return (
      <p
        className="whitespace-pre-line py-6 text-lg leading-relaxed text-ink-2"
        style={{ fontFamily: face.family }}
      >
        {lyrics.data.plain}
      </p>
    );
  }
  return <p className="pt-6 text-ink-2">Chưa có lời cho bài này.</p>;
}
