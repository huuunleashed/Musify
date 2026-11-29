import { Moon } from 'lucide-react';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { Popover, usePopover } from '@/design/Popover';
import { toast } from '@/design/toast';
import {
  minutesLabel,
  nearestSleepIndex,
  remainingClock,
  SLEEP_MINUTES,
  SLEEP_PRESETS,
} from './sleep';
import { usePlayer } from './store';

const TIME_FORMAT = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit' });
/** Height of one wheel row in px; the wheel snaps to it. */
const ROW = 40;
/** Rows visible at once: the chosen one and two either side. */
const VISIBLE = 5;
const DEFAULT_MINUTES = 30;

/** When playback will stop, in words. */
export function sleepSummary(sleep: number | 'track' | null): string {
  if (sleep === null) return 'Hẹn giờ tắt đang tắt';
  if (sleep === 'track') return 'Sẽ dừng khi hết bài này';
  return `Sẽ dừng lúc ${TIME_FORMAT.format(sleep)}`;
}

/** Re-renders once a second while `active`. */
function useTick(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [active]);
  return now;
}

/**
 * A scroll wheel of durations. It is one slider to assistive technology and the
 * keyboard (arrows, Page Up/Down, Home, End); to a pointer it scrolls and snaps.
 */
function MinuteWheel({ index, onIndex }: { index: number; onIndex: (index: number) => void }) {
  const wheel = useRef<HTMLDivElement>(null);
  const settled = useRef(index);

  // Outside changes (a preset, a key) scroll the wheel; its own scrolling does not loop back.
  useEffect(() => {
    const element = wheel.current;
    if (!element || settled.current === index) return;
    settled.current = index;
    element.scrollTo({ top: index * ROW, behavior: 'smooth' });
  }, [index]);

  useEffect(() => {
    wheel.current?.scrollTo({ top: settled.current * ROW });
  }, []);

  const onScroll = () => {
    const element = wheel.current;
    if (!element) return;
    const next = Math.max(
      0,
      Math.min(SLEEP_MINUTES.length - 1, Math.round(element.scrollTop / ROW)),
    );
    if (next !== settled.current) {
      settled.current = next;
      onIndex(next);
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const steps: Record<string, number> = {
      ArrowUp: -1,
      ArrowDown: 1,
      ArrowLeft: -1,
      ArrowRight: 1,
      PageUp: -6,
      PageDown: 6,
    };
    let next: number | null = null;
    if (event.key in steps) next = index + (steps[event.key] ?? 0);
    else if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = SLEEP_MINUTES.length - 1;
    if (next === null) return;
    event.preventDefault();
    event.stopPropagation();
    onIndex(Math.max(0, Math.min(SLEEP_MINUTES.length - 1, next)));
  };

  const minutes = SLEEP_MINUTES[index] ?? DEFAULT_MINUTES;
  return (
    <div className="relative" style={{ height: ROW * VISIBLE }}>
      {/* The band the chosen value settles into. */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-1 rounded-2xl bg-wash-strong"
        style={{ top: ROW * 2, height: ROW }}
      />
      <div
        ref={wheel}
        role="slider"
        tabIndex={0}
        aria-label="Thời lượng hẹn giờ"
        aria-valuemin={SLEEP_MINUTES[0]}
        aria-valuemax={SLEEP_MINUTES.at(-1)}
        aria-valuenow={minutes}
        aria-valuetext={minutesLabel(minutes)}
        onScroll={onScroll}
        onKeyDown={onKeyDown}
        className="scrollbar-none relative h-full snap-y snap-mandatory overflow-y-auto overscroll-contain rounded-2xl outline-offset-2 [mask-image:linear-gradient(transparent,black_30%,black_70%,transparent)]"
        style={{ paddingBlock: ROW * 2 }}
      >
        {SLEEP_MINUTES.map((value, position) => {
          const distance = Math.abs(position - index);
          return (
            // Pointer convenience only: the wheel itself is the control.
            <div
              key={value}
              aria-hidden="true"
              onClick={() => onIndex(position)}
              className="tabular grid w-full cursor-pointer snap-center place-items-center font-display transition-[opacity,transform,font-size] duration-150"
              style={{
                height: ROW,
                opacity: distance === 0 ? 1 : distance === 1 ? 0.55 : 0.28,
                transform: `scale(${distance === 0 ? 1 : 0.86})`,
                fontSize: distance === 0 ? '1.35rem' : '1.1rem',
                fontWeight: distance === 0 ? 700 : 500,
              }}
            >
              {minutesLabel(value)}
            </div>
          );
        })}
      </div>
    </div>
  );
}

/** How much of the timer is left, as a ring with the time in the middle. */
function Countdown({
  fraction,
  label,
  caption,
}: {
  fraction: number;
  label: string;
  caption: string;
}) {
  const radius = 54;
  const circumference = 2 * Math.PI * radius;
  return (
    <div className="relative mx-auto grid size-40 place-items-center">
      <svg viewBox="0 0 120 120" className="absolute inset-0 -rotate-90" aria-hidden="true">
        <circle
          cx="60"
          cy="60"
          r={radius}
          fill="none"
          strokeWidth="7"
          className="stroke-wash-strong"
        />
        <circle
          cx="60"
          cy="60"
          r={radius}
          fill="none"
          strokeWidth="7"
          strokeLinecap="round"
          className="stroke-accent transition-[stroke-dashoffset] duration-1000 ease-linear"
          strokeDasharray={circumference}
          strokeDashoffset={circumference * (1 - Math.max(0, Math.min(1, fraction)))}
        />
      </svg>
      <div className="text-center">
        <p className="tabular font-display text-3xl font-bold">{label}</p>
        <p className="mt-0.5 text-xs text-ink-2">{caption}</p>
      </div>
    </div>
  );
}

const CHIP =
  'rounded-full bg-wash px-3 py-1.5 text-sm font-medium transition-colors hover:bg-wash-strong aria-pressed:bg-ink aria-pressed:text-on-ink';
const BUTTON =
  'min-h-11 flex-1 rounded-full px-4 text-sm font-semibold transition-[background-color,transform] active:scale-[0.97]';

/**
 * The sleep timer: pick a duration on the wheel (or a preset) and start it, or
 * stop at the end of the track. While it runs, a ring counts down.
 */
export function SleepTimerPanel({ onDone }: { onDone?: () => void }) {
  const sleep = usePlayer((state) => state.sleep);
  const total = usePlayer((state) => state.sleepTotal);
  const setSleep = usePlayer((state) => state.setSleep);
  const extendSleep = usePlayer((state) => state.extendSleep);
  const position = usePlayer((state) => state.position);
  const duration = usePlayer((state) => state.duration);
  const [index, setIndex] = useState(() => nearestSleepIndex(DEFAULT_MINUTES));
  const now = useTick(typeof sleep === 'number');
  const minutes = SLEEP_MINUTES[index] ?? DEFAULT_MINUTES;

  const start = (choice: number | 'track') => {
    setSleep(choice);
    toast(sleepSummary(usePlayer.getState().sleep));
    onDone?.();
  };
  const stop = () => {
    setSleep(null);
    toast('Đã tắt hẹn giờ');
    onDone?.();
  };

  if (typeof sleep === 'number') {
    const left = sleep - now;
    return (
      <div className="p-2">
        <Countdown
          fraction={total > 0 ? left / total : 0}
          label={remainingClock(left)}
          caption={`Dừng lúc ${TIME_FORMAT.format(sleep)}`}
        />
        <div className="mt-4 flex gap-2">
          {[5, 15].map((extra) => (
            <button
              key={extra}
              type="button"
              onClick={() => extendSleep(extra)}
              className={`${BUTTON} bg-wash hover:bg-wash-strong`}
            >
              +{extra} phút
            </button>
          ))}
        </div>
        <button
          type="button"
          onClick={stop}
          className={`${BUTTON} mt-2 w-full bg-wash text-danger hover:bg-wash-strong`}
        >
          Tắt hẹn giờ
        </button>
      </div>
    );
  }

  if (sleep === 'track') {
    return (
      <div className="p-2">
        <Countdown
          fraction={duration > 0 ? 1 - position / duration : 0}
          label={remainingClock(Math.max(0, duration - position) * 1000)}
          caption="Dừng khi hết bài này"
        />
        <button
          type="button"
          onClick={stop}
          className={`${BUTTON} mt-4 w-full bg-wash text-danger hover:bg-wash-strong`}
        >
          Tắt hẹn giờ
        </button>
      </div>
    );
  }

  return (
    <div className="p-2">
      <MinuteWheel index={index} onIndex={setIndex} />
      <div
        role="group"
        aria-label="Chọn nhanh"
        className="mt-3 flex flex-wrap justify-center gap-1.5"
      >
        {SLEEP_PRESETS.map((preset) => (
          <button
            key={preset}
            type="button"
            aria-pressed={minutes === preset}
            onClick={() => setIndex(nearestSleepIndex(preset))}
            className={CHIP}
          >
            {minutesLabel(preset)}
          </button>
        ))}
      </div>
      <div className="mt-4 flex gap-2">
        <button
          type="button"
          onClick={() => start('track')}
          className={`${BUTTON} bg-wash hover:bg-wash-strong`}
        >
          Hết bài này
        </button>
        <button
          type="button"
          onClick={() => start(minutes)}
          className={`${BUTTON} bg-ink text-on-ink hover:opacity-90`}
        >
          Bắt đầu
        </button>
      </div>
    </div>
  );
}

/** Sleep timer: pause after a while, or at the end of the current track. */
export function SleepButton({ className = '' }: { className?: string }) {
  const sleep = usePlayer((state) => state.sleep);
  const popover = usePopover();

  return (
    <>
      <button
        type="button"
        onClick={popover.toggle}
        aria-haspopup="dialog"
        aria-expanded={popover.open}
        aria-label={`Hẹn giờ tắt. ${sleepSummary(sleep)}`}
        className={`grid size-10 place-items-center rounded-full transition-colors hover:bg-wash-strong aria-expanded:bg-wash-strong ${
          sleep === null ? 'text-ink-3 hover:text-ink' : 'text-accent'
        } ${className}`}
      >
        <Moon
          aria-hidden="true"
          className="size-5"
          fill={sleep === null ? 'none' : 'currentColor'}
        />
      </button>
      <Popover
        placement={popover.placement}
        trigger={popover.trigger}
        onClose={popover.close}
        label="Hẹn giờ tắt"
        role="dialog"
        wide
      >
        <h2 className="px-3 pt-2 font-display text-lg font-bold">Hẹn giờ tắt</h2>
        <SleepTimerPanel onDone={popover.close} />
      </Popover>
    </>
  );
}
