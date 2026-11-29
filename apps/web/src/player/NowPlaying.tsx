import {
  ChevronDown,
  GripVertical,
  LoaderCircle,
  Pause,
  Play,
  Repeat,
  Repeat1,
  RotateCw,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react';
import { AnimatePresence, motion, Reorder, useDragControls, type PanInfo } from 'motion/react';
import { useEffect, useRef, useState, type CSSProperties } from 'react';
import { Artwork } from '@/design/Artwork';
import { Glass } from '@/glass';
import type { Track } from '@/lib/api';
import { formatDuration } from '@/lib/format';
import { RoomQueue } from '@/rooms/RoomQueue';
import { FavoriteButton, PlayingBars } from '@/tracks/TrackRow';
import { TrackMenu } from '@/tracks/TrackMenu';
import { BackdropButton } from './BackdropControls';
import { EqualizerButton } from './EqualizerPanel';
import { LyricFontButton } from './LyricFontControls';
import { Lyrics } from './Lyrics';
import { PlayerBackdrop } from './PlayerBackdrop';
import { Scrubber } from './Scrubber';
import { shouldDismiss } from './sheet';
import { SleepButton } from './SleepButton';
import { upcoming, usePlayer } from './store';

const SHEET_SPRING = { type: 'spring', stiffness: 300, damping: 34 } as const;
const ART_SPRING = { type: 'spring', stiffness: 260, damping: 22 } as const;
const QUEUE_PREVIEW = 50;
const REPEAT_LABEL = {
  off: 'Lặp lại: tắt',
  all: 'Lặp lại: cả hàng chờ',
  one: 'Lặp lại: một bài',
} as const;

const QUIET_BUTTON =
  'grid size-11 place-items-center rounded-full transition-[color,background-color,transform] duration-150 hover:bg-wash-strong active:scale-90';

function Transport() {
  const status = usePlayer((state) => state.status);
  const shuffle = usePlayer((state) => state.shuffle);
  const repeat = usePlayer((state) => state.repeat);
  const toggle = usePlayer((state) => state.toggle);
  const next = usePlayer((state) => state.next);
  const previous = usePlayer((state) => state.previous);
  const toggleShuffle = usePlayer((state) => state.toggleShuffle);
  const cycleRepeat = usePlayer((state) => state.cycleRepeat);
  // Following a shared session: skipping is the host's; pressing it explains that.
  const following = usePlayer((state) => state.sharing === 'following');
  const label =
    status === 'error'
      ? 'Thử lại'
      : status === 'playing'
        ? following
          ? 'Tạm dừng cho riêng bạn'
          : 'Tạm dừng'
        : following
          ? 'Nghe cùng phòng'
          : 'Phát';
  const skip = `grid size-14 place-items-center rounded-full transition-[background-color,transform] duration-150 hover:bg-wash-strong active:scale-90 ${
    following ? 'text-ink-3' : 'text-ink'
  }`;

  return (
    <div className="flex items-center justify-between">
      <button
        type="button"
        onClick={toggleShuffle}
        aria-pressed={shuffle}
        aria-label="Trộn bài"
        className={`${QUIET_BUTTON} ${shuffle ? 'text-accent' : 'text-ink-2'}`}
      >
        <Shuffle aria-hidden="true" className="size-5" />
      </button>
      <button
        type="button"
        onClick={previous}
        aria-label="Bài trước"
        aria-disabled={following}
        className={skip}
      >
        <SkipBack aria-hidden="true" className="size-7" fill="currentColor" />
      </button>
      <Glass
        as="button"
        type="button"
        variant="tinted"
        onClick={toggle}
        aria-label={label}
        optics={{ bezel: 16, refraction: 22 }}
        className="grid size-20 place-items-center rounded-full text-on-accent transition-transform duration-150 active:scale-90"
      >
        {status === 'loading' ? (
          <LoaderCircle aria-hidden="true" className="size-8 animate-spin" />
        ) : status === 'error' ? (
          <RotateCw aria-hidden="true" className="size-8" />
        ) : status === 'playing' ? (
          <Pause aria-hidden="true" className="size-8" fill="currentColor" />
        ) : (
          <Play aria-hidden="true" className="size-8 translate-x-0.5" fill="currentColor" />
        )}
      </Glass>
      <button
        type="button"
        onClick={next}
        aria-label="Bài tiếp theo"
        aria-disabled={following}
        className={skip}
      >
        <SkipForward aria-hidden="true" className="size-7" fill="currentColor" />
      </button>
      <button
        type="button"
        onClick={cycleRepeat}
        aria-label={REPEAT_LABEL[repeat]}
        className={`${QUIET_BUTTON} ${repeat === 'off' ? 'text-ink-2' : 'text-accent'}`}
      >
        {repeat === 'one' ? (
          <Repeat1 aria-hidden="true" className="size-5" />
        ) : (
          <Repeat aria-hidden="true" className="size-5" />
        )}
      </button>
    </div>
  );
}

/** Desktop only: phones and tablets set volume with their hardware buttons. */
function Volume() {
  const volume = usePlayer((state) => state.volume);
  const muted = usePlayer((state) => state.muted);
  const setVolume = usePlayer((state) => state.setVolume);
  const toggleMuted = usePlayer((state) => state.toggleMuted);
  const level = muted ? 0 : volume;
  const Icon = level === 0 ? VolumeX : level < 0.5 ? Volume1 : Volume2;

  return (
    <div className="mt-4 hidden items-center gap-2 [@media(pointer:fine)]:flex">
      <button
        type="button"
        onClick={toggleMuted}
        aria-pressed={muted}
        aria-label={muted ? 'Bật tiếng' : 'Tắt tiếng'}
        // A flex item next to the slider: without this it gives up width and stops being round.
        className={`${QUIET_BUTTON} shrink-0 text-ink-2`}
      >
        <Icon aria-hidden="true" className="size-5" />
      </button>
      <input
        type="range"
        className="scrubber"
        aria-label="Âm lượng"
        min={0}
        max={1}
        step={0.01}
        value={level}
        onChange={(event) => setVolume(Number(event.target.value))}
        style={{ '--fill': `${level * 100}%` } as CSSProperties}
      />
    </div>
  );
}

/** One waiting track. The grip moves it: drag it, or focus it and use the arrow keys. */
function QueueRow({ track, onMoved }: { track: Track; onMoved: (step: -1 | 1) => void }) {
  const play = usePlayer((state) => state.play);
  const removeFromQueue = usePlayer((state) => state.removeFromQueue);
  const controls = useDragControls();
  const grip = useRef<HTMLButtonElement>(null);

  return (
    <Reorder.Item
      as="li"
      value={track.id}
      dragListener={false}
      dragControls={controls}
      className="flex items-center rounded-xl hover:bg-wash focus-within:bg-wash"
    >
      <button
        ref={grip}
        type="button"
        onPointerDown={(event) => controls.start(event)}
        onKeyDown={(event) => {
          const step = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0;
          if (step === 0) return;
          // The arrow keys are volume everywhere else in the player.
          event.preventDefault();
          event.stopPropagation();
          onMoved(step);
          // The row is re-inserted at its new place, which drops focus; take it back.
          requestAnimationFrame(() => grip.current?.focus());
        }}
        aria-label={`Đổi chỗ ${track.title}: kéo, hoặc dùng phím mũi tên lên và xuống`}
        className="grid h-11 w-8 shrink-0 cursor-grab touch-none place-items-center rounded-lg text-ink-3 hover:text-ink active:cursor-grabbing"
      >
        <GripVertical aria-hidden="true" className="size-4" />
      </button>
      <button
        type="button"
        onClick={() => play(track)}
        className="grid min-w-0 flex-1 grid-cols-[2.75rem_minmax(0,1fr)_auto] items-center gap-3 rounded-xl py-1.5 pr-2 text-left"
      >
        <Artwork url={track.thumbnail} className="rounded-art" />
        <span className="min-w-0">
          <span className="block truncate text-sm font-medium">{track.title}</span>
          <span className="block truncate text-xs text-ink-2">{track.artist}</span>
        </span>
        <span className="tabular text-xs text-ink-3">{formatDuration(track.duration)}</span>
      </button>
      <button
        type="button"
        onClick={() => removeFromQueue(track.id)}
        aria-label={`Xóa ${track.title} khỏi hàng chờ`}
        className="grid size-10 shrink-0 place-items-center rounded-full text-ink-3 hover:bg-wash-strong hover:text-ink"
      >
        <X aria-hidden="true" className="size-4" />
      </button>
    </Reorder.Item>
  );
}

function UpNext() {
  const queue = usePlayer((state) => state.queue);
  const current = usePlayer((state) => state.current);
  const reorder = usePlayer((state) => state.reorder);
  const nudge = usePlayer((state) => state.nudge);
  const clearUpcoming = usePlayer((state) => state.clearUpcoming);
  const autoplay = usePlayer((state) => state.autoplay);
  /** Said to screen readers after a keyboard move, which nothing else announces. */
  const [moved, setMoved] = useState('');
  const tracks = upcoming(queue, current).slice(0, QUEUE_PREVIEW);

  if (tracks.length === 0) {
    return (
      <p className="text-sm text-ink-2">
        {autoplay
          ? 'Hết hàng chờ. Khi bài này kết thúc, Musify sẽ phát tiếp những bài tương tự.'
          : 'Hết hàng chờ. Thêm bài từ menu của bất kỳ bài hát nào.'}
      </p>
    );
  }
  return (
    <>
      <div className="mb-2 flex items-center justify-between">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-ink-2">
          Tiếp theo · {tracks.length}
        </h3>
        <button
          type="button"
          onClick={clearUpcoming}
          className="rounded-full bg-wash px-3.5 py-1.5 text-sm font-medium transition-colors hover:bg-wash-strong"
        >
          Xóa hàng chờ
        </button>
      </div>
      <Reorder.Group as="ol" axis="y" values={tracks.map((track) => track.id)} onReorder={reorder}>
        {tracks.map((track, index) => (
          <QueueRow
            key={track.id}
            track={track}
            onMoved={(step) => {
              const place = index + 1 + step;
              if (place < 1 || place > tracks.length) return;
              nudge(track.id, step);
              setMoved(`${track.title}: vị trí ${place} trên ${tracks.length}`);
            }}
          />
        ))}
      </Reorder.Group>
      <p aria-live="polite" className="sr-only">
        {moved}
      </p>
    </>
  );
}

/** A track that has already played in this queue: tapping it plays it again. */
function PlayedRow({ track }: { track: Track }) {
  const play = usePlayer((state) => state.play);
  return (
    <li>
      <button
        type="button"
        onClick={() => play(track)}
        className="grid w-full grid-cols-[2.75rem_minmax(0,1fr)_auto] items-center gap-3 rounded-xl py-1.5 pl-8 pr-12 text-left opacity-60 transition-opacity hover:bg-wash hover:opacity-100 focus-visible:opacity-100"
      >
        <Artwork url={track.thumbnail} className="rounded-art" />
        <span className="min-w-0">
          <span className="block truncate text-sm font-medium">{track.title}</span>
          <span className="block truncate text-xs text-ink-2">{track.artist}</span>
        </span>
        <span className="tabular text-xs text-ink-3">{formatDuration(track.duration)}</span>
      </button>
    </li>
  );
}

const QUEUE_HISTORY = 50;
/** Height of the panel's faded top edge (2.5rem). */
const QUEUE_FADE_PX = 40;

/**
 * The whole queue: what has played (above, dimmed), what is playing, and what
 * is next. It opens scrolled to the current track, so "next" is what shows first.
 */
function Queue() {
  const queue = usePlayer((state) => state.queue);
  const current = usePlayer((state) => state.current);
  const playing = usePlayer((state) => state.status === 'playing');
  const nowSection = useRef<HTMLElement>(null);
  const index = current ? queue.findIndex((track) => track.id === current.id) : -1;
  const played = index > 0 ? queue.slice(Math.max(0, index - QUEUE_HISTORY), index) : [];
  const currentId = current?.id;

  // The panel fades its top 2.5rem (`.scroll-fade`): the heading lands just below it.
  useEffect(() => {
    const section = nowSection.current;
    const scroller = section?.closest<HTMLElement>('[data-panel-scroller]');
    if (section && scroller) scroller.scrollTop = Math.max(0, section.offsetTop - QUEUE_FADE_PX);
  }, [currentId]);

  return (
    <div className="pt-10">
      {played.length > 0 && (
        <section aria-label="Đã phát">
          <h3 className="mb-1 text-xs font-semibold uppercase tracking-wide text-ink-2">
            Đã phát · {played.length}
          </h3>
          <ol>
            {played.map((track) => (
              <PlayedRow key={track.id} track={track} />
            ))}
          </ol>
        </section>
      )}
      {current && (
        <section
          ref={nowSection}
          aria-label="Đang phát"
          className={played.length > 0 ? 'mt-5' : ''}
        >
          <h3 className="mb-1 text-xs font-semibold uppercase tracking-wide text-ink-2">
            Đang phát
          </h3>
          <ol>
            <li
              aria-current="true"
              className="grid grid-cols-[2.75rem_minmax(0,1fr)_auto] items-center gap-3 rounded-xl bg-wash py-1.5 pl-8 pr-4"
            >
              <Artwork url={current.thumbnail} className="rounded-art" />
              <span className="min-w-0">
                <span className="block truncate text-sm font-semibold text-accent">
                  {current.title}
                </span>
                <span className="block truncate text-xs text-ink-2">{current.artist}</span>
              </span>
              <span className={playing ? '' : '[&_span]:[animation-play-state:paused]'}>
                <PlayingBars />
              </span>
            </li>
          </ol>
        </section>
      )}
      <section aria-label="Tiếp theo" className="mt-5">
        <UpNext />
      </section>
    </div>
  );
}

/** In a shared session the room's queue comes first; a leader's own queue follows it. */
function SharedUpNext() {
  const leading = usePlayer((state) => state.sharing === 'leading');
  const ownWaiting = usePlayer((state) => upcoming(state.queue, state.current).length > 0);
  return (
    <>
      <h3 className="mb-2 text-sm font-semibold text-ink-2">Hàng chờ chung của phòng</h3>
      <RoomQueue />
      {leading && ownWaiting && (
        <>
          <h3 className="mb-2 mt-8 text-sm font-semibold text-ink-2">
            Sau đó, từ hàng chờ của bạn
          </h3>
          <UpNext />
        </>
      )}
    </>
  );
}

type Panel = 'lyrics' | 'queue';
const PANELS: { id: Panel; label: string }[] = [
  { id: 'lyrics', label: 'Lời bài hát' },
  { id: 'queue', label: 'Hàng chờ' },
];

/**
 * Full-screen player. It slides up over the app as an opaque sheet lit by the
 * aurora, so the artwork's colours carry the whole view.
 */
export function NowPlaying() {
  const current = usePlayer((state) => state.current);
  const expanded = usePlayer((state) => state.expanded);
  const status = usePlayer((state) => state.status);
  const error = usePlayer((state) => state.error);
  const setExpanded = usePlayer((state) => state.setExpanded);
  const shared = usePlayer((state) => state.sharing !== 'off');
  const [panel, setPanel] = useState<Panel>('lyrics');
  const closeButton = useRef<HTMLElement | null>(null);
  const dragControls = useDragControls();
  const open = expanded && current !== null;

  const dismissIfPulled = (_event: unknown, info: PanInfo) => {
    if (shouldDismiss(info.offset.y, info.velocity.y)) setExpanded(false);
  };

  useEffect(() => {
    if (!open) return;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    closeButton.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setExpanded(false);
    };
    window.addEventListener('keydown', onKey);
    // The page behind must not scroll while the sheet is up.
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    // Keyboard and screen-reader focus stay in the sheet: the app behind it is inert.
    const behind = [...document.querySelectorAll<HTMLElement>('[data-behind-sheet]')];
    for (const element of behind) element.inert = true;
    return () => {
      window.removeEventListener('keydown', onKey);
      document.body.style.overflow = previousOverflow;
      for (const element of behind) element.inert = false;
      opener?.focus({ preventScroll: true });
    };
  }, [open, setExpanded]);

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          role="dialog"
          aria-modal="true"
          aria-label="Đang phát"
          initial={{ y: '100%' }}
          animate={{ y: 0 }}
          exit={{ y: '100%' }}
          transition={SHEET_SPRING}
          // Dragging starts only from the handle, so scrolling the sheet stays a scroll.
          drag="y"
          dragListener={false}
          dragControls={dragControls}
          dragConstraints={{ top: 0, bottom: 0 }}
          dragElastic={{ top: 0, bottom: 0.7 }}
          onDragEnd={dismissIfPulled}
          className="now-playing fixed inset-0 z-50 overflow-hidden"
        >
          <PlayerBackdrop />
          <div
            onPointerDown={(event) => dragControls.start(event)}
            aria-hidden="true"
            className="absolute inset-x-0 top-0 z-10 flex h-7 cursor-grab touch-none justify-center pt-2 active:cursor-grabbing lg:hidden"
          >
            <span className="h-1 w-10 rounded-full bg-ink-3" />
          </div>
          {/* The sheet stays put while this scrolls (phones), so the backdrop does not scroll away. */}
          <div className="absolute inset-0 overflow-y-auto overscroll-contain lg:overflow-hidden">
            <div className="mx-auto grid max-w-[120rem] gap-10 px-6 pb-10 pt-[max(2rem,env(safe-area-inset-top))] lg:h-full lg:pt-5 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)] lg:gap-16 lg:px-12">
              <section className="mx-auto flex w-full max-w-md flex-col lg:min-h-0 lg:justify-center 2xl:max-w-xl">
                <div className="flex items-center justify-between">
                  <Glass
                    as="button"
                    type="button"
                    variant="clear"
                    ref={(node: HTMLElement | null) => {
                      closeButton.current = node;
                    }}
                    onClick={() => setExpanded(false)}
                    aria-label="Thu nhỏ trình phát"
                    optics={{ bezel: 10, refraction: 14 }}
                    className="grid size-11 place-items-center rounded-full"
                  >
                    <ChevronDown aria-hidden="true" className="size-6" />
                  </Glass>
                  <span className="flex items-center">
                    <BackdropButton />
                    <EqualizerButton />
                    <SleepButton />
                    <TrackMenu track={current} />
                  </span>
                </div>

                {/*
                Art breathes with playback: full size while playing, settled back when paused.
                On a phone the sheet scrolls and the art is held to 40% of the height. On a
                wide screen the column is the height of the window: the art takes the room
                the controls leave, up to the column's width (a size container measures both).
              */}
                <div className="mt-6 lg:min-h-0 lg:max-h-[28rem] lg:flex-1 lg:[container-type:size] 2xl:max-h-[36rem]">
                  <motion.div
                    animate={{ scale: status === 'playing' ? 1 : 0.86 }}
                    transition={ART_SPRING}
                    className="mx-auto w-[min(100%,40dvh)] lg:w-[min(100cqw,100cqh)]"
                  >
                    <Artwork
                      url={current.thumbnail}
                      size="lg"
                      className="w-full rounded-[2rem] shadow-[0_40px_100px_-30px_rgb(0_0_0/0.85)]"
                    />
                  </motion.div>
                </div>

                <div className="mt-8 flex items-start gap-2">
                  <div className="min-w-0 flex-1">
                    <h2 className="font-display text-3xl font-bold leading-tight text-balance sm:text-4xl">
                      {current.title}
                    </h2>
                    {status === 'error' ? (
                      <p role="alert" className="mt-2 text-warn">
                        {error}
                      </p>
                    ) : (
                      <p className="mt-2 truncate text-lg text-ink-2">{current.artist}</p>
                    )}
                  </div>
                  <FavoriteButton track={current} className="mt-1" />
                </div>

                <div className="mt-6">
                  <Scrubber />
                </div>
                <div className="mt-3">
                  <Transport />
                </div>
                <Volume />
              </section>

              <section className="flex min-h-0 min-w-0 flex-col lg:py-6">
                <div className="flex items-center justify-between gap-2 pr-3">
                  <div
                    role="group"
                    aria-label="Nội dung kèm theo"
                    className="inline-flex gap-1 rounded-full bg-wash p-1"
                  >
                    {PANELS.map((item) => (
                      <button
                        key={item.id}
                        type="button"
                        aria-pressed={panel === item.id}
                        onClick={() => setPanel(item.id)}
                        className={`rounded-full px-4 py-2 text-sm font-medium transition-colors ${
                          panel === item.id ? 'bg-ink text-on-ink' : 'text-ink-2 hover:text-ink'
                        }`}
                      >
                        {item.label}
                      </button>
                    ))}
                  </div>
                  {panel === 'lyrics' && <LyricFontButton />}
                </div>
                <motion.div
                  // Its own scroller at every width, so following the lyrics never moves the sheet.
                  // `layoutScroll`: rows rearranged inside it animate from where they really were.
                  layoutScroll
                  data-panel-scroller=""
                  className="scroll-fade scrollbar-none relative mt-4 min-h-0 flex-1 overflow-y-auto overflow-x-hidden overscroll-contain pr-3 max-lg:h-[64dvh] max-lg:flex-none"
                >
                  {panel === 'lyrics' ? (
                    <Lyrics key={current.id} track={current} />
                  ) : shared ? (
                    <SharedUpNext />
                  ) : (
                    <Queue />
                  )}
                </motion.div>
              </section>
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
