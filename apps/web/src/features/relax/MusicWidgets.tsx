import { Maximize2, Pause, Play, SkipBack, SkipForward } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Artwork } from '@/design/Artwork';
import { motionIsReduced } from '@/design/motion';
import { readPlays } from '@/library/playLog';
import { useLibrary } from '@/library/store';
import { requestAnalyser } from '@/player/equalizerStore';
import { parseLyricFont } from '@/player/lyricFont';
import { Lyrics } from '@/player/Lyrics';
import { upcoming } from '@/player/queue';
import { Scrubber } from '@/player/Scrubber';
import { usePlayer } from '@/player/store';
import type { Track } from '@/lib/api';
import { leadArtist } from '@/tracks/TrackMenu';
import { FavoriteButton, PlayingBars } from '@/tracks/TrackRow';
import { optionValue } from './layout';
import {
  advance,
  BANDS,
  bandLevel,
  ease,
  heightAt,
  spawnBumps,
  strandAt,
  STRANDS,
  type Bump,
} from './wave';
import { fluid, Quiet, useNow, type Box, type WidgetProps } from './widgetKit';

function PlayToggle({ size = 'size-12' }: { size?: string }) {
  const status = usePlayer((state) => state.status);
  const toggle = usePlayer((state) => state.toggle);
  return (
    <button
      type="button"
      onClick={toggle}
      aria-label={status === 'playing' ? 'Tạm dừng' : 'Phát'}
      className={`grid ${size} shrink-0 place-items-center rounded-full bg-ink text-on-ink transition-transform active:scale-95`}
    >
      {status === 'playing' ? (
        <Pause aria-hidden="true" className="size-[45%]" fill="currentColor" />
      ) : (
        <Play aria-hidden="true" className="ml-[6%] size-[45%]" fill="currentColor" />
      )}
    </button>
  );
}

function Skip({ forward }: { forward: boolean }) {
  const next = usePlayer((state) => state.next);
  const previous = usePlayer((state) => state.previous);
  const Icon = forward ? SkipForward : SkipBack;
  return (
    <button
      type="button"
      onClick={forward ? next : previous}
      aria-label={forward ? 'Bài tiếp theo' : 'Bài trước'}
      className="grid size-11 shrink-0 place-items-center rounded-full text-ink hover:bg-wash"
    >
      <Icon aria-hidden="true" className="size-5" fill="currentColor" />
    </button>
  );
}

function Controls({ size, track }: { size: 'sm' | 'lg'; track: Track }) {
  const setExpanded = usePlayer((state) => state.setExpanded);
  return (
    <div className="flex items-center justify-between gap-1">
      <FavoriteButton track={track} />
      <Skip forward={false} />
      <PlayToggle size={size === 'lg' ? 'size-14' : 'size-12'} />
      <Skip forward />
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

/** How far into the track, as a thin line. The scrubber beside it is the way to seek. */
function Progress({ className = '' }: { className?: string }) {
  const position = usePlayer((state) => state.position);
  const duration = usePlayer((state) => state.duration);
  const share = duration > 0 ? Math.min(1, position / duration) : 0;
  return (
    <div
      aria-hidden="true"
      className={`h-1 overflow-hidden rounded-full bg-wash-strong ${className}`}
    >
      <div
        className="h-full origin-left rounded-full bg-ink transition-transform duration-300 ease-linear"
        style={{ transform: `scaleX(${share})` }}
      />
    </div>
  );
}

function Heading({ track, size }: { track: Track; size: number }) {
  return (
    <div className="min-w-0">
      <p className="truncate font-bold leading-tight" style={{ fontSize: size }}>
        {track.title}
      </p>
      <p className="mt-0.5 truncate text-sm text-ink-2">{track.artist}</p>
    </div>
  );
}

interface LookProps {
  track: Track;
  box: Box;
}

/** Cover, title, scrubber and every control: across or down, by the widget's shape. */
function FullPlayer({ track, box }: LookProps) {
  const across = box.width >= box.height * 1.7;
  const art = across
    ? Math.min(box.height - 32, box.width * 0.32)
    : Math.min(box.width - 48, box.height - 210);
  return (
    <div className={`flex h-full gap-4 p-4 ${across ? 'items-center' : 'flex-col justify-end'}`}>
      {art >= 56 && (
        <div className="mx-auto shrink-0" style={{ width: art, height: art }}>
          <Artwork url={track.thumbnail} size="lg" className="rounded-2xl shadow-lg" />
        </div>
      )}
      <div className="flex min-w-0 flex-1 flex-col justify-center gap-2">
        <Heading track={track} size={fluid(box, 0.045, 0.12, 15, 26)} />
        <Scrubber />
        <Controls size={box.height > 220 ? 'lg' : 'sm'} track={track} />
      </div>
    </div>
  );
}

/** One row: a small cover, the title, play and next; a thin line for the time. */
function CompactPlayer({ track }: LookProps) {
  return (
    <div className="flex h-full flex-col justify-center gap-3 px-4">
      <div className="flex items-center gap-3">
        <div className="size-12 shrink-0">
          <Artwork url={track.thumbnail} className="rounded-xl" />
        </div>
        <Heading track={track} size={15} />
        <div className="ml-auto flex shrink-0 items-center">
          <PlayToggle size="size-11" />
          <Skip forward />
        </div>
      </div>
      <Progress />
    </div>
  );
}

/** The cover fills the widget; the title and controls sit on a shade at its foot. */
function CoverPlayer({ track, box }: LookProps) {
  return (
    <div className="relative h-full">
      <Artwork
        url={track.thumbnail}
        size="lg"
        className="absolute inset-0 size-full [&_img]:size-full [&_img]:object-cover"
      />
      {/* Always light on a dark shade, whatever the scheme: the cover decides the colours. */}
      <div
        data-tone="dark"
        className="absolute inset-x-0 bottom-0 flex flex-col gap-2 bg-linear-to-t from-black/80 via-black/45 to-transparent p-4 pt-14 text-ink"
      >
        <Heading track={track} size={fluid(box, 0.05, 0.1, 15, 28)} />
        <Scrubber />
        <Controls size="sm" track={track} />
      </div>
    </div>
  );
}

/** A record turning while the music plays, the cover as its label. */
function VinylPlayer({ track, box }: LookProps) {
  const playing = usePlayer((state) => state.status === 'playing');
  const across = box.width >= box.height * 1.3;
  const disc = across
    ? Math.min(box.height - 32, box.width * 0.46)
    : Math.min(box.width - 40, box.height - 190);
  return (
    <div className={`flex h-full gap-5 p-4 ${across ? 'items-center' : 'flex-col justify-end'}`}>
      {disc >= 72 && (
        <div className="relax-vinyl mx-auto shrink-0" style={{ width: disc, height: disc }}>
          <div className="relax-vinyl-disc" data-spinning={playing ? '' : undefined}>
            <div className="relax-vinyl-label">
              <Artwork url={track.thumbnail} className="size-full" />
            </div>
          </div>
        </div>
      )}
      <div className="flex min-w-0 flex-1 flex-col justify-center gap-2">
        <Heading track={track} size={fluid(box, 0.045, 0.12, 15, 26)} />
        <Scrubber />
        <Controls size="sm" track={track} />
      </div>
    </div>
  );
}

/** No cover: the title set large, like a poster, with the controls small beneath. */
function TypePlayer({ track, box }: LookProps) {
  return (
    <div className="flex h-full flex-col justify-between gap-3 p-5">
      <div className="min-w-0">
        <p
          className="line-clamp-3 font-display font-extrabold leading-[0.95] tracking-tight text-balance"
          style={{ fontSize: fluid(box, 0.085, 0.2, 20, 76) }}
        >
          {track.title}
        </p>
        <p
          className="mt-2 truncate text-ink-2"
          style={{ fontSize: fluid(box, 0.03, 0.07, 13, 22) }}
        >
          {track.artist}
        </p>
      </div>
      <div className="flex items-center gap-1">
        <Skip forward={false} />
        <PlayToggle size="size-11" />
        <Skip forward />
        <Progress className="ml-3 flex-1" />
      </div>
    </div>
  );
}

const LOOKS = {
  full: FullPlayer,
  compact: CompactPlayer,
  cover: CoverPlayer,
  vinyl: VinylPlayer,
  type: TypePlayer,
} as const;

/** The playing track with its controls, in the look the listener chose. */
export function PlayerWidget({ placement, box }: WidgetProps) {
  const current = usePlayer((state) => state.current);
  const play = usePlayer((state) => state.play);
  const favorites = useLibrary((state) => state.favorites);
  const look = optionValue(placement, 'look');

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
  const Look = look in LOOKS ? LOOKS[look as keyof typeof LOOKS] : FullPlayer;
  return <Look track={current} box={box} />;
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

type Rgb = readonly [number, number, number];

const rgba = ([red, green, blue]: Rgb, alpha: number) => `rgba(${red},${green},${blue},${alpha})`;

/**
 * A CSS colour as red, green and blue, read back from a one-pixel canvas:
 * gradients need the colour at several alphas, and a cover's colours come as
 * oklch(). The pixel is read on a canvas of its own, never the one drawn on.
 */
function colourReader() {
  const probe = document.createElement('canvas');
  probe.width = 1;
  probe.height = 1;
  const context = probe.getContext('2d', { willReadFrequently: true });
  return (value: string, fallback: Rgb): Rgb => {
    if (!context || !value.trim()) return fallback;
    context.fillStyle = '#010203';
    context.fillStyle = value.trim();
    if (context.fillStyle === '#010203') return fallback;
    context.clearRect(0, 0, 1, 1);
    context.fillRect(0, 0, 1, 1);
    const [red = 0, green = 0, blue = 0] = context.getImageData(0, 0, 1, 1).data;
    return [red, green, blue];
  };
}

/** What the wave was doing, kept across pause and resize so it settles or picks up smoothly. */
interface WaveState {
  /** One set of bumps per colour: the bass, the voice, the highs. */
  layers: Bump[][];
  /** Each band's level, eased, 0 to 1. */
  levels: number[];
  /** What each band has reached lately, so a quiet volume still fills the widget. */
  loud: number[];
  /** The silk's ripple and the orb's turn. */
  phase: number;
  turn: number;
}

function freshWave(): WaveState {
  return {
    layers: BANDS.map(() => spawnBumps(Math.random)),
    levels: BANDS.map(() => 0),
    loud: BANDS.map(() => 0.25),
    phase: 0,
    turn: 0,
  };
}

/**
 * What is playing, drawn: soft waves in the cover's colours, silk strands, an
 * orb that swells with the music (all after Siri: smooth because the shapes
 * are made and the music only sets their size), or bars for the spectrum. It
 * settles to a still line when the music stops, then stops drawing.
 */
export function WaveformWidget({ placement, box }: WidgetProps) {
  const style = optionValue(placement, 'style');
  const playing = usePlayer((state) => state.status === 'playing');
  const canvas = useRef<HTMLCanvasElement>(null);
  const memory = useRef<WaveState | null>(null);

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

    memory.current ??= freshWave();
    const wave = memory.current;
    const analyser = playing ? requestAnalyser() : null;
    const spectral = style === 'bars' || style === 'mirror';
    const spectrum = new Uint8Array(analyser?.frequencyBinCount ?? 1024);
    const hz = analyser ? analyser.context.sampleRate / analyser.fftSize : 23.4;
    const bars = Math.max(12, Math.min(96, Math.floor(width / (style === 'mirror' ? 9 : 11))));
    const edges = bandEdges(bars);
    const meters = new Float32Array(bars);
    const reduced = motionIsReduced();
    const pad = 16;
    const middle = height / 2;
    const reach = height / 2 - pad;
    const span = width - pad * 2;
    // Points every two pixels: smooth to the eye, cheap to fill.
    const steps = Math.max(24, Math.round(span / 2));
    const heights = new Float32Array(steps + 1);
    let previous = performance.now();
    let frame = 0;
    let lastDraw = 0;
    let frames = 0;
    let loudest = 0.2;

    // Colours from the cover: its first light for the bass, the accent for the
    // voice, its second light for the highs.
    const read = colourReader();
    let colours: Rgb[] = [];
    let across: CanvasGradient | string = '';
    const paint = () => {
      const accent = read(getComputedStyle(element).color, [120, 160, 255]);
      const root = getComputedStyle(document.documentElement);
      colours = [
        read(root.getPropertyValue('--art-1'), accent),
        accent,
        read(root.getPropertyValue('--art-2'), accent),
      ];
      const gradient = context.createLinearGradient(pad, 0, width - pad, 0);
      colours.forEach((colour, index) => gradient.addColorStop(index / 2, rgba(colour, 1)));
      across = gradient;
    };
    paint();

    const overall = () => Math.max(...wave.levels);

    /** Each band's level, eased: quick to rise, slow to fall, and never in jumps. */
    const listen = (seconds: number) => {
      if (analyser) analyser.getByteFrequencyData(spectrum);
      const rise = 1 - Math.exp(-seconds / 0.09);
      const fall = 1 - Math.exp(-seconds / 0.4);
      BANDS.forEach(([from, to], index) => {
        const raw = analyser ? bandLevel(spectrum, hz, from, to) : 0;
        const loud = Math.max(0.08, raw, (wave.loud[index] ?? 0.25) * Math.exp(-seconds / 6));
        wave.loud[index] = loud;
        wave.levels[index] = ease(wave.levels[index] ?? 0, Math.min(1, raw / loud), rise, fall);
      });
      const level = overall();
      wave.phase += seconds * (2.2 + 3.5 * level);
      if (analyser) wave.turn += seconds * (0.35 + 0.9 * level);
      return level;
    };

    /** The straight line the waves rise from, fading out towards both ends. */
    const baseline = () => {
      const line = context.createLinearGradient(pad, 0, width - pad, 0);
      const colour = colours[1] ?? [255, 255, 255];
      line.addColorStop(0, rgba(colour, 0));
      line.addColorStop(0.5, rgba(colour, 0.55));
      line.addColorStop(1, rgba(colour, 0));
      context.fillStyle = line;
      context.fillRect(pad, middle - 0.75, span, 1.5);
    };

    // Each colour a soft shape above and below the line, mirrored, added
    // together where they cross so the overlaps glow (as Siri's do).
    const drawWaves = (seconds: number) => {
      baseline();
      context.globalCompositeOperation = 'lighter';
      wave.layers.forEach((bumps, index) => {
        advance(bumps, seconds, 3 + 4 * (wave.levels[index] ?? 0), Math.random);
        const level = wave.levels[index] ?? 0;
        if (level < 0.004) return;
        for (let step = 0; step <= steps; step += 1) {
          heights[step] = heightAt(bumps, (step / steps) * 2 - 1) * level * reach;
        }
        context.beginPath();
        context.moveTo(pad, middle);
        for (let step = 0; step <= steps; step += 1) {
          context.lineTo(pad + (span * step) / steps, middle - (heights[step] ?? 0));
        }
        for (let step = steps; step >= 0; step -= 1) {
          context.lineTo(pad + (span * step) / steps, middle + (heights[step] ?? 0));
        }
        context.closePath();
        context.fillStyle = rgba(colours[index] ?? [255, 255, 255], 0.72);
        context.fill();
      });
      context.globalCompositeOperation = 'source-over';
    };

    // Thin strands of one ripple, some larger, some turned over: silk in a breeze.
    const drawSilk = () => {
      baseline();
      const level = overall();
      context.strokeStyle = across;
      context.lineJoin = 'round';
      for (const strand of STRANDS) {
        context.globalAlpha = strand.alpha;
        context.lineWidth = strand.width;
        context.beginPath();
        for (let step = 0; step <= steps; step += 1) {
          const u = (step / steps) * 2 - 1;
          const y = middle - strandAt(u, wave.phase) * strand.scale * level * reach * 0.95;
          if (step === 0) context.moveTo(pad, y);
          else context.lineTo(pad + (span * step) / steps, y);
        }
        context.stroke();
      }
      context.globalAlpha = 1;
    };

    // A glowing ball: the three colours drift round inside it, each swelling
    // with its band, and the ball itself breathes with the music.
    const drawOrb = () => {
      const size = Math.min(width, height) / 2 - pad;
      const level = overall();
      const radius = size * (0.8 + 0.2 * level);
      const x = width / 2;
      const [first = [255, 255, 255], , second = first] = colours;
      const halo = context.createRadialGradient(x, middle, radius * 0.7, x, middle, size + pad);
      halo.addColorStop(0, rgba(first, 0.12 + 0.3 * level));
      halo.addColorStop(1, rgba(first, 0));
      context.fillStyle = halo;
      context.fillRect(0, 0, width, height);

      context.save();
      context.beginPath();
      context.arc(x, middle, radius, 0, Math.PI * 2);
      context.clip();
      const body = context.createRadialGradient(x, middle - radius * 0.3, 0, x, middle, radius);
      body.addColorStop(0, rgba(second, 0.3));
      body.addColorStop(1, rgba(first, 0.85));
      context.fillStyle = body;
      context.fillRect(x - radius, middle - radius, radius * 2, radius * 2);
      context.globalCompositeOperation = 'lighter';
      colours.forEach((colour, index) => {
        const level = wave.levels[index] ?? 0;
        const angle = wave.turn * (1 + index * 0.37) + (index * Math.PI * 2) / 3;
        const orbit = radius * (0.32 + 0.18 * level);
        const bx = x + Math.cos(angle) * orbit;
        const by = middle + Math.sin(angle * 1.2) * orbit * 0.85;
        const blob = radius * (0.5 + 0.45 * level);
        const light = context.createRadialGradient(bx, by, 0, bx, by, blob);
        // Light enough to mix where they meet, not so much that it all turns white.
        light.addColorStop(0, rgba(colour, 0.55));
        light.addColorStop(1, rgba(colour, 0));
        context.fillStyle = light;
        context.fillRect(bx - blob, by - blob, blob * 2, blob * 2);
      });
      context.globalCompositeOperation = 'source-over';
      // A soft highlight up and to the left, as on glass.
      const gloss = context.createRadialGradient(
        x - radius * 0.35,
        middle - radius * 0.45,
        0,
        x - radius * 0.35,
        middle - radius * 0.45,
        radius * 0.7,
      );
      gloss.addColorStop(0, 'rgba(255,255,255,0.35)');
      gloss.addColorStop(1, 'rgba(255,255,255,0)');
      context.fillStyle = gloss;
      context.fillRect(x - radius, middle - radius, radius * 2, radius * 2);
      context.restore();
      context.strokeStyle = 'rgba(255,255,255,0.22)';
      context.lineWidth = 1;
      context.beginPath();
      context.arc(x, middle, radius - 0.5, 0, Math.PI * 2);
      context.stroke();
    };

    /** Bars: quick to rise, slower to fall, like a meter. Returns the loudest bar. */
    const meter = () => {
      if (analyser) analyser.getByteFrequencyData(spectrum);
      let energy = 0;
      for (let index = 0; index < bars; index += 1) {
        let target = 0;
        if (analyser) {
          const from = Math.max(1, Math.floor((edges[index] ?? 0) / hz));
          const to = Math.max(from + 1, Math.ceil((edges[index + 1] ?? 0) / hz));
          let top = 0;
          for (let bin = from; bin < to && bin < spectrum.length; bin += 1) {
            top = Math.max(top, spectrum[bin] ?? 0);
          }
          target = top / 255;
        }
        const level = meters[index] ?? 0;
        meters[index] = target > level ? target * 0.7 + level * 0.3 : level * 0.86 + target * 0.14;
        energy = Math.max(energy, meters[index] ?? 0);
      }
      if (analyser) loudest = Math.max(0.12, energy, loudest * 0.997);
      return energy;
    };

    const drawBars = (mirror: boolean) => {
      const step = span / bars;
      const thick = Math.max(2, step * 0.62);
      context.fillStyle = across;
      meters.forEach((level, index) => {
        const x = pad + step * index + (step - thick) / 2;
        const room = mirror ? (height - pad * 2) / 2 : height - pad * 2;
        const shown = Math.min(1, level / loudest);
        const size = Math.max(thick, shown * room);
        const y = mirror ? middle - size / 2 : height - pad - size;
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
      const seconds = Math.min(0.1, Math.max(0.001, (at - previous) / 1000));
      previous = at;
      frames += 1;
      if (frames % 60 === 0) paint();

      const motion = spectral ? meter() : listen(seconds);
      context.clearRect(0, 0, width, height);
      if (spectral) drawBars(style === 'mirror');
      else if (style === 'silk') drawSilk();
      else if (style === 'orb') drawOrb();
      else drawWaves(seconds);
      // Paused and still: nothing left to animate.
      if (!analyser && motion < (spectral ? 0.01 : 0.003)) cancelAnimationFrame(frame);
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

/** Lyrics that follow the music, sized to the widget, in the player's font or its own. */
export function LyricsWidget({ placement, box }: WidgetProps) {
  const current = usePlayer((state) => state.current);
  const font = optionValue(placement, 'font');
  if (!current) return <Quiet>Phát một bài để xem lời.</Quiet>;
  return (
    <div
      className="relax-lyrics scroll-fade scrollbar-none h-full overflow-y-auto px-5"
      style={{
        fontSize: fluid(box, 0.055, 0.09, 15, 30),
        ['--relax-lyrics-pad' as string]: `${Math.round(box.height * 0.42)}px`,
      }}
    >
      <Lyrics
        key={current.id}
        track={current}
        font={font === 'player' ? undefined : parseLyricFont(font)}
      />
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
