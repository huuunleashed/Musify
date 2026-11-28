import {
  Eye,
  EyeOff,
  LoaderCircle,
  Pause,
  Play,
  Radio,
  RotateCw,
  SkipBack,
  SkipForward,
} from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';
import { Artwork } from '@/design/Artwork';
import { useChill } from '@/design/chill';
import { originOf } from '@/design/reveal';
import { Glass } from '@/glass';
import { usePlayer } from './store';

/** Thin progress line. Subscribes on its own so ticks do not re-render the dock. */
function Progress() {
  const fraction = usePlayer((state) =>
    state.duration > 0 ? Math.min(1, state.position / state.duration) : 0,
  );
  return (
    <div className="pointer-events-none absolute inset-x-9 bottom-1.5 h-0.5 overflow-hidden rounded-full bg-wash">
      <div
        className="h-full origin-left rounded-full bg-accent transition-transform duration-300 ease-linear"
        style={{ transform: `scaleX(${fraction})` }}
      />
    </div>
  );
}

const CONTROL =
  'size-10 shrink-0 place-items-center rounded-full transition-[background-color,transform] duration-150 active:scale-90';
const SECONDARY = `${CONTROL} text-ink hover:bg-wash-strong`;
const PRIMARY = `${CONTROL} grid bg-ink text-on-ink`;

/** The mini player: a glass capsule that rises once something is queued. */
export function PlayerDock() {
  const current = usePlayer((state) => state.current);
  const status = usePlayer((state) => state.status);
  const error = usePlayer((state) => state.error);
  const toggle = usePlayer((state) => state.toggle);
  const next = usePlayer((state) => state.next);
  const previous = usePlayer((state) => state.previous);
  const setExpanded = usePlayer((state) => state.setExpanded);
  const sharing = usePlayer((state) => state.sharing);
  const chill = useChill((state) => state.on);
  const toggleChill = useChill((state) => state.toggle);

  const toggleLabel = status === 'error' ? 'Thử lại' : status === 'playing' ? 'Tạm dừng' : 'Phát';

  return (
    <AnimatePresence>
      {current && (
        // Transform only: fading a parent would cut the glass off from its backdrop.
        <motion.div
          initial={{ y: 120 }}
          animate={{ y: 0 }}
          exit={{ y: 120 }}
          transition={{ type: 'spring', stiffness: 320, damping: 32 }}
          className="player-dock pointer-events-none fixed inset-x-0 bottom-[calc(5rem+max(0.75rem,env(safe-area-inset-bottom)))] z-30 flex justify-center px-3 md:bottom-4"
        >
          <Glass
            as="section"
            aria-label="Trình phát"
            data-behind-sheet
            className="pointer-events-auto flex h-16 w-full max-w-2xl items-center xl:max-w-3xl gap-2 rounded-full pl-2 pr-3"
          >
            <button
              type="button"
              onClick={() => setExpanded(true)}
              aria-label={`Mở trình phát: ${current.title}`}
              className="flex min-w-0 flex-1 items-center gap-3 rounded-full text-left"
            >
              <Artwork url={current.thumbnail} className="size-12 shrink-0 rounded-full" />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm font-semibold">{current.title}</span>
                {status === 'error' ? (
                  <span role="alert" className="block truncate text-xs text-warn">
                    {error}
                  </span>
                ) : (
                  <span className="flex items-center gap-1.5 text-xs text-ink-2">
                    {sharing !== 'off' && (
                      <>
                        <Radio aria-hidden="true" className="size-3.5 shrink-0 text-accent" />
                        <span className="sr-only">Đang nghe chung.</span>
                      </>
                    )}
                    <span className="truncate">{current.artist}</span>
                  </span>
                )}
              </span>
            </button>

            <button
              type="button"
              onClick={previous}
              aria-label="Bài trước"
              className={`${SECONDARY} hidden sm:grid`}
            >
              <SkipBack aria-hidden="true" className="size-5" fill="currentColor" />
            </button>
            <button type="button" onClick={toggle} aria-label={toggleLabel} className={PRIMARY}>
              {status === 'loading' ? (
                <LoaderCircle aria-hidden="true" className="size-5 animate-spin" />
              ) : status === 'error' ? (
                <RotateCw aria-hidden="true" className="size-5" />
              ) : status === 'playing' ? (
                <Pause aria-hidden="true" className="size-5" fill="currentColor" />
              ) : (
                <Play aria-hidden="true" className="size-5 translate-x-px" fill="currentColor" />
              )}
            </button>
            <button
              type="button"
              onClick={next}
              aria-label="Bài tiếp theo"
              className={`${SECONDARY} grid`}
            >
              <SkipForward aria-hidden="true" className="size-5" fill="currentColor" />
            </button>
            <button
              type="button"
              onClick={(event) => toggleChill(originOf(event))}
              aria-pressed={chill}
              aria-label={chill ? 'Hiện giao diện' : 'Chế độ Chill: chỉ giữ ảnh nền và trình phát'}
              title={chill ? 'Hiện giao diện (Esc)' : 'Chế độ Chill (C)'}
              // On a phone the dock is full; there the way in is the settings panel,
              // and the way out shows only while Chill mode is on.
              className={`${SECONDARY} ${chill ? 'grid' : 'hidden sm:grid'} text-ink-2`}
            >
              {chill ? (
                <Eye aria-hidden="true" className="size-5" />
              ) : (
                <EyeOff aria-hidden="true" className="size-5" />
              )}
            </button>

            <Progress />
          </Glass>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
