import { Maximize2, Pause, Play, SkipBack, SkipForward } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Artwork } from '@/design/Artwork';
import { motionIsReduced } from '@/design/motion';
import { readPlays } from '@/library/playLog';
import { useLibrary } from '@/library/store';
import { requestAnalyser } from '@/player/equalizerStore';
import { Lyrics } from '@/player/Lyrics';
import { upcoming } from '@/player/queue';
import { Scrubber } from '@/player/Scrubber';
import { usePlayer } from '@/player/store';
import type { Track } from '@/lib/api';
import { leadArtist } from '@/tracks/TrackMenu';
import { FavoriteButton, PlayingBars } from '@/tracks/TrackRow';
import { optionValue } from './layout';
import { fluid, Quiet, useNow, type WidgetProps } from './widgetKit';

function Controls({ size, track }: { size: 'sm' | 'lg'; track: Track }) {
  const setExpanded = usePlayer((state) => state.setExpanded);
  const status = usePlayer((state) => state.status);
  const toggle = usePlayer((state) => state.toggle);
  const next = usePlayer((state) => state.next);
  const previous = usePlayer((state) => state.previous);
  const big = size === 'lg' ? 'size-14' : 'size-12';
  const small = 'grid size-11 shrink-0 place-items-center rounded-full text-ink hover:bg-wash';
  return (
    <div className="flex items-center justify-between gap-1">
      <FavoriteButton track={track} />
      <button type="button" onClick={previous} aria-label="Bài trước" className={small}>
        <SkipBack aria-hidden="true" className="size-5" fill="currentColor" />
      </button>
      <button
        type="button"
        onClick={toggle}
        aria-label={status === 'playing' ? 'Tạm dừng' : 'Phát'}
        className={`grid ${big} shrink-0 place-items-center rounded-full bg-ink text-on-ink transition-transform active:scale-95`}
      >
        {status === 'playing' ? (
          <Pause aria-hidden="true" className="size-6" fill="currentColor" />
        ) : (
          <Play aria-hidden="true" className="ml-0.5 size-6" fill="currentColor" />
        )}
      </button>
      <button type="button" onClick={next} aria-label="Bài tiếp theo" className={small}>
        <SkipForward aria-hidden="true" className="size-5" fill="currentColor" />
      </button>
      <button
        type="button"
        onClick={() => setExpanded(true)}
        aria-label="Mở trình phát"
        className="grid size-10 shrink-0 place-items-center rounded-full text-ink-2 hover:bg-wash hover:text-ink"
      >
        <Maximize2 aria-hidden="true" className="size-4" />
      </button>
    </div>
  );
}

/** The playing track with its controls. Lays itself out across or down, by its shape. */
export function PlayerWidget({ box }: WidgetProps) {
  const current = usePlayer((state) => state.current);
  const play = usePlayer((state) => state.play);
  const favorites = useLibrary((state) => state.favorites);

  if (!current) {
    const [first] = favorites;
    return (
      <div className="grid h-full place-items-center p-4 text-center">
        <div>
          <p className="text-sm text-ink-2">Chưa phát bài nào.</p>
          {first && (
            <button
              type="button"
              onClick={() => play(first, favorites)}
              className="mt-3 inline-flex items-center gap-2 rounded-full bg-ink px-4 py-2 text-sm font-semibold text-on-ink"
            >
              <Play aria-hidden="true" className="size-4" fill="currentColor" />
              Phát Yêu thích
            </button>
          )}
        </div>
      </div>
    );
  }

  const across = box.width >= box.height * 1.7;
  const art = across
    ? Math.min(box.height - 32, box.width * 0.32)
    : Math.min(box.width - 48, box.height - 210);
  const showArt = art >= 56;
  const title = fluid(box, 0.045, 0.12, 15, 26);

  const heading = (
    <div className="min-w-0">
      <p className="truncate font-bold leading-tight" style={{ fontSize: title }}>
        {current.title}
      </p>
      <p className="mt-0.5 truncate text-sm text-ink-2">{current.artist}</p>
    </div>
  );

  return (
    <div className={`flex h-full gap-4 p-4 ${across ? 'items-center' : 'flex-col justify-end'}`}>
      {showArt && (
        <div className="mx-auto shrink-0" style={{ width: art, height: art }}>
          <Artwork url={current.thumbnail} size="lg" className="rounded-2xl shadow-lg" />
        </div>
      )}
      <div className="flex min-w-0 flex-1 flex-col justify-center gap-2">
        {heading}
        <Scrubber />
        <Controls size={box.height > 220 ? 'lg' : 'sm'} track={current} />
      </div>
    </div>
  );
}

/** The cover, as large as the widget allows; it rests a little smaller while paused. */
export function ArtworkWidget({ box }: WidgetProps) {
  const current = usePlayer((state) => state.current);
  const playing = usePlayer((state) => state.status === 'playing');
  if (!current) return <Quiet>Ảnh bìa sẽ hiện ở đây khi có bài đang phát.</Quiet>;
  const side = Math.max(0, Math.min(box.width, box.height));
  return (
    <div className="grid h-full place-items-center">
      <div
        className="transition-[scale] duration-700 ease-(--ease-out-soft)"
        style={{ width: side, height: side, scale: playing ? '1' : '0.92' }}
      >
        <Artwork url={current.thumbnail} size="lg" className="rounded-[1.75rem] shadow-2xl" />
      </div>
    </div>
  );
}

/** Hz edges of each bar, spaced evenly on a log scale from 40 Hz to 16 kHz. */
function bandEdges(count: number): number[] {
  const low = Math.log(40);
  const high = Math.log(16_000);
  return Array.from({ length: count + 1 }, (_, index) =>
    Math.exp(low + ((high - low) * index) / count),
  );
}

/**
 * What is playing, drawn: a line following the waveform, or bars for the
 * spectrum (mirrored, if chosen). It settles flat when the music stops and
 * then stops drawing.
 */
export function WaveformWidget({ placement, box }: WidgetProps) {
  const style = optionValue(placement, 'style');
  const playing = usePlayer((state) => state.status === 'playing');
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const element = canvas.current;
    const context = element?.getContext('2d');
    if (!element || !context) return;
    const ratio = Math.min(2, window.devicePixelRatio || 1);
    const width = Math.max(1, Math.round(box.width));
    const height = Math.max(1, Math.round(box.height));
    element.width = width * ratio;
    element.height = height * ratio;
    context.setTransform(ratio, 0, 0, ratio, 0, 0);

    const analyser = playing ? requestAnalyser() : null;
    const time = new Uint8Array(analyser?.fftSize ?? 2048);
    const spectrum = new Uint8Array(analyser?.frequencyBinCount ?? 1024);
    const bars = Math.max(12, Math.min(96, Math.floor(width / (style === 'mirror' ? 9 : 11))));
    const edges = bandEdges(bars);
    const hz = analyser ? analyser.context.sampleRate / analyser.fftSize : 23.4;
    const levels = new Float32Array(bars);
    let wave = new Float32Array(256);
    let colour = getComputedStyle(element).color;
    let frame = 0;
    let lastDraw = 0;
    let frames = 0;
    // The level reaching the analyser follows the volume; scale to what is
    // loud lately, so a quiet setting still fills the widget.
    let loudest = 0.2;
    const reduced = motionIsReduced();
    const pad = 16;

    const drawWave = () => {
      context.lineWidth = 2.5;
      context.lineJoin = 'round';
      context.strokeStyle = colour;
      context.beginPath();
      const middle = height / 2;
      const reach = height / 2 - pad;
      wave.forEach((value, index) => {
        const x = pad + ((width - pad * 2) * index) / (wave.length - 1);
        const y = middle + Math.max(-1, Math.min(1, value / loudest)) * reach;
        if (index === 0) context.moveTo(x, y);
        else context.lineTo(x, y);
      });
      context.stroke();
    };

    const drawBars = (mirror: boolean) => {
      const span = (width - pad * 2) / bars;
      const thick = Math.max(2, span * 0.62);
      context.fillStyle = colour;
      levels.forEach((level, index) => {
        const x = pad + span * index + (span - thick) / 2;
        const reach = mirror ? (height - pad * 2) / 2 : height - pad * 2;
        const shown = Math.min(1, level / loudest);
        const size = Math.max(thick, shown * reach);
        const y = mirror ? height / 2 - size / 2 : height - pad - size;
        context.globalAlpha = 0.45 + shown * 0.55;
        context.beginPath();
        context.roundRect(x, y, thick, size, thick / 2);
        context.fill();
      });
      context.globalAlpha = 1;
    };

    const tick = (at: number) => {
      frame = requestAnimationFrame(tick);
      if (document.visibilityState !== 'visible') return;
      if (reduced && at - lastDraw < 125) return;
      lastDraw = at;
      frames += 1;
      if (frames % 60 === 0) colour = getComputedStyle(element).color;

      let energy = 0;
      if (style === 'wave') {
        if (analyser) {
          analyser.getByteTimeDomainData(time);
          const step = Math.max(1, Math.floor(time.length / 256));
          const next = new Float32Array(256);
          for (let index = 0; index < 256; index += 1) {
            next[index] = ((time[index * step] ?? 128) - 128) / 128;
          }
          wave = next;
        } else {
          wave = wave.map((value) => value * 0.85);
        }
        for (const value of wave) energy = Math.max(energy, Math.abs(value));
      } else {
        if (analyser) analyser.getByteFrequencyData(spectrum);
        for (let index = 0; index < bars; index += 1) {
          let target = 0;
          if (analyser) {
            const from = Math.max(1, Math.floor((edges[index] ?? 0) / hz));
            const to = Math.max(from + 1, Math.ceil((edges[index + 1] ?? 0) / hz));
            let peak = 0;
            for (let bin = from; bin < to && bin < spectrum.length; bin += 1) {
              peak = Math.max(peak, spectrum[bin] ?? 0);
            }
            target = peak / 255;
          }
          const level = levels[index] ?? 0;
          // Quick to rise, slower to fall, like a meter.
          levels[index] =
            target > level ? target * 0.7 + level * 0.3 : level * 0.86 + target * 0.14;
          energy = Math.max(energy, levels[index] ?? 0);
        }
      }

      if (analyser) loudest = Math.max(0.12, energy, loudest * 0.997);
      context.clearRect(0, 0, width, height);
      if (style === 'wave') drawWave();
      else drawBars(style === 'mirror');
      // Paused and flat: nothing left to animate.
      if (!analyser && energy < 0.01) cancelAnimationFrame(frame);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [box.width, box.height, playing, style]);

  return (
    <canvas
      ref={canvas}
      role="img"
      aria-label="Sóng nhạc của bài đang phát"
      className="block size-full text-accent"
    />
  );
}

/** Lyrics that follow the music, sized to the widget. */
export function LyricsWidget({ box }: WidgetProps) {
  const current = usePlayer((state) => state.current);
  if (!current) return <Quiet>Phát một bài để xem lời.</Quiet>;
  return (
    <div
      className="relax-lyrics scroll-fade scrollbar-none h-full overflow-y-auto px-5"
      style={{
        fontSize: fluid(box, 0.055, 0.09, 15, 30),
        ['--relax-lyrics-pad' as string]: `${Math.round(box.height * 0.42)}px`,
      }}
    >
      <Lyrics key={current.id} track={current} />
    </div>
  );
}

/** What plays next; a tap jumps there. */
export function QueueWidget() {
  const current = usePlayer((state) => state.current);
  const queue = usePlayer((state) => state.queue);
  const play = usePlayer((state) => state.play);
  const next = upcoming(queue, current);
  return (
    <div className="flex h-full flex-col p-4 pb-2">
      <h2 className="flex items-baseline justify-between text-sm font-semibold">
        Hàng chờ
        <span className="text-xs font-medium text-ink-2">{next.length} bài</span>
      </h2>
      {next.length === 0 ? (
        <Quiet>Không còn bài nào trong hàng chờ.</Quiet>
      ) : (
        <ol className="scroll-fade scrollbar-none -mx-2 mt-1 flex-1 overflow-y-auto py-2">
          {next.slice(0, 60).map((track) => (
            <li key={track.id}>
              <button
                type="button"
                onClick={() => play(track, queue)}
                className="grid w-full grid-cols-[2.25rem_minmax(0,1fr)] items-center gap-3 rounded-xl px-2 py-1.5 text-left hover:bg-wash"
              >
                <Artwork url={track.thumbnail} className="rounded-lg" />
                <span className="min-w-0">
                  <span className="block truncate text-sm font-medium">{track.title}</span>
                  <span className="block truncate text-xs text-ink-2">{track.artist}</span>
                </span>
              </button>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}

interface Today {
  plays: number;
  minutes: number;
  artist: string | null;
  hours: number[];
}

/** Today so far, from the play log on this device. */
export function TodayWidget({ box }: WidgetProps) {
  const playing = usePlayer((state) => state.current?.id ?? null);
  const minute = useNow(60_000);
  const [today, setToday] = useState<Today | null>(null);

  useEffect(() => {
    const start = new Date(minute);
    start.setHours(0, 0, 0, 0);
    let gone = false;
    void readPlays(start.getTime()).then((plays) => {
      if (gone) return;
      const artists = new Map<string, number>();
      const hours = Array.from({ length: 24 }, () => 0);
      let seconds = 0;
      for (const play of plays) {
        seconds += play.track.duration ?? 0;
        const name = leadArtist(play.track.artist);
        artists.set(name, (artists.get(name) ?? 0) + 1);
        const hour = new Date(play.at).getHours();
        hours[hour] = (hours[hour] ?? 0) + 1;
      }
      const top = [...artists.entries()].sort((a, b) => b[1] - a[1])[0];
      setToday({
        plays: plays.length,
        minutes: Math.round(seconds / 60),
        artist: top?.[0] ?? null,
        hours,
      });
    });
    return () => {
      gone = true;
    };
  }, [minute, playing]);

  if (!today) return null;
  const busiest = Math.max(1, ...today.hours);
  const showHours = box.height >= 190;
  return (
    <div className="flex h-full flex-col p-4">
      <h2 className="flex items-center gap-2 text-sm font-semibold">
        Hôm nay
        {playing && <PlayingBars />}
      </h2>
      <p
        className="mt-auto font-display font-extrabold leading-none"
        style={{ fontSize: fluid(box, 0.2, 0.22, 28, 64) }}
      >
        {today.minutes}
        <span className="ml-1 text-base font-semibold text-ink-2">phút</span>
      </p>
      <p className="mt-1 truncate text-sm text-ink-2">
        {today.plays} lượt nghe
        {today.artist ? ` · nhiều nhất: ${today.artist}` : ''}
      </p>
      {showHours && (
        <div aria-hidden="true" className="mt-3 flex h-10 items-end gap-[2px]">
          {today.hours.map((count, hour) => (
            <span
              key={hour}
              className="flex-1 rounded-sm bg-accent"
              style={{
                height: `${Math.max(6, (count / busiest) * 100)}%`,
                opacity: count ? 0.9 : 0.18,
              }}
            />
          ))}
        </div>
      )}
    </div>
  );
}
