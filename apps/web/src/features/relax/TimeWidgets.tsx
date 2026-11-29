import { ChevronLeft, ChevronRight, Pause, Play, RotateCcw, SkipForward } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { create } from 'zustand';
import { useReducedMotion } from '@/design/motion';
import { spokenTime } from './clockWords';
import { optionValue, WIDGETS } from './layout';
import { lunarOf, shortLunar, toLunar, yearName } from './lunar';
import {
  breathAt,
  BREATH_PATTERNS,
  focusLengths,
  freshFocus,
  pauseFocus,
  remaining,
  skipFocus,
  startFocus,
  tickFocus,
  type BreathPattern,
  type FocusState,
} from './rhythm';
import { useNotes } from './store';
import { fluid, useNow, type WidgetProps } from './widgetKit';

/** Year, month and day as they are in a time zone (undefined: this device's). */
function dateIn(now: number, zone: string | undefined) {
  const parts = new Intl.DateTimeFormat('en-CA', {
    timeZone: zone,
    year: 'numeric',
    month: 'numeric',
    day: 'numeric',
    hour: 'numeric',
    minute: 'numeric',
    second: 'numeric',
    hourCycle: 'h23',
  }).formatToParts(now);
  const part = (type: string) => Number(parts.find((item) => item.type === type)?.value ?? 0);
  return {
    year: part('year'),
    month: part('month'),
    day: part('day'),
    hour: part('hour'),
    minute: part('minute'),
    second: part('second'),
  };
}

const pad = (value: number) => String(value).padStart(2, '0');

function AnalogFace({
  hour,
  minute,
  second,
  size,
}: {
  hour: number;
  minute: number;
  second: number;
  size: number;
}) {
  const hand = (degrees: number, length: number, width: number, className: string) => (
    <line
      x1="50"
      y1="50"
      x2="50"
      y2={50 - length}
      strokeWidth={width}
      strokeLinecap="round"
      className={className}
      transform={`rotate(${degrees} 50 50)`}
    />
  );
  return (
    <svg viewBox="0 0 100 100" width={size} height={size} aria-hidden="true">
      <circle cx="50" cy="50" r="48" className="fill-wash stroke-ink-3" strokeWidth="0.6" />
      {Array.from({ length: 12 }, (_, index) => (
        <line
          key={index}
          x1="50"
          y1={index % 3 === 0 ? 6 : 7.5}
          x2="50"
          y2="11"
          strokeWidth={index % 3 === 0 ? 2.2 : 1.2}
          strokeLinecap="round"
          className="stroke-ink-2"
          transform={`rotate(${index * 30} 50 50)`}
        />
      ))}
      {hand((hour % 12) * 30 + minute * 0.5, 24, 3.6, 'stroke-ink')}
      {hand(minute * 6 + second * 0.1, 35, 2.4, 'stroke-ink')}
      {hand(second * 6, 38, 1, 'stroke-accent')}
      <circle cx="50" cy="50" r="2.4" className="fill-accent" />
    </svg>
  );
}

/** Three rings filling as the hour, the minute and the second go by, the time in the middle. */
function RingsFace({
  hour,
  minute,
  second,
  size,
}: {
  hour: number;
  minute: number;
  second: number;
  size: number;
}) {
  const rings = [
    { radius: 45, share: ((hour % 12) + minute / 60) / 12, colour: 'var(--accent)', jump: false },
    {
      radius: 36,
      share: (minute + second / 60) / 60,
      colour: 'var(--art-1, var(--accent))',
      jump: minute === 0 && second === 0,
    },
    // Back to empty at the minute: no sweep backwards.
    { radius: 27, share: second / 60, colour: 'var(--art-2, var(--accent))', jump: second === 0 },
  ];
  return (
    <svg viewBox="0 0 100 100" width={size} height={size} aria-hidden="true">
      {rings.map((ring) => (
        <g key={ring.radius} transform="rotate(-90 50 50)">
          <circle
            cx="50"
            cy="50"
            r={ring.radius}
            fill="none"
            strokeWidth="6"
            className="stroke-wash-strong"
          />
          <circle
            cx="50"
            cy="50"
            r={ring.radius}
            fill="none"
            strokeWidth="6"
            strokeLinecap="round"
            pathLength={1}
            strokeDasharray="1"
            style={{
              stroke: ring.colour,
              strokeDashoffset: 1 - Math.max(0.004, ring.share),
              transition: ring.jump ? 'none' : 'stroke-dashoffset 0.6s var(--ease-out-soft)',
            }}
          />
        </g>
      ))}
      <text
        x="50"
        y="50"
        textAnchor="middle"
        dominantBaseline="central"
        className="tabular fill-ink font-display"
        style={{ fontSize: 13, fontWeight: 800 }}
      >
        {pad(hour)}:{pad(minute)}
      </text>
    </svg>
  );
}

/** The time and date where the listener is, or anywhere they choose; and the lunar date. */
export function ClockWidget({ placement, box }: WidgetProps) {
  const now = useNow(1000);
  const zone = optionValue(placement, 'zone');
  const face = optionValue(placement, 'face');
  const timeZone = zone === 'local' ? undefined : zone;
  const at = dateIn(now, timeZone);
  const city =
    zone === 'local'
      ? null
      : WIDGETS.clock.options
          .find((option) => option.key === 'zone')
          ?.choices.find((choice) => choice.value === zone)?.label;
  const dateLine = new Intl.DateTimeFormat('vi-VN', {
    timeZone,
    weekday: 'long',
    day: 'numeric',
    month: 'long',
  }).format(now);
  // The lunar calendar is Vietnam's; it means nothing beside a clock for Tokyo.
  const lunar =
    zone === 'local' || zone === 'Asia/Ho_Chi_Minh' ? toLunar(at.day, at.month, at.year) : null;
  const label = `${pad(at.hour)} giờ ${pad(at.minute)} phút${city ? ` ở ${city}` : ''}, ${dateLine}`;
  const lines = [city, dateLine, lunar ? `${shortLunar(lunar)} âm lịch` : null].filter(
    (line): line is string => Boolean(line),
  );
  const timer = (className: string, children: ReactNode) => (
    <div role="timer" aria-label={label} className={`h-full p-3 ${className}`}>
      {children}
    </div>
  );
  const details = (className: string) => (
    <div className={`min-w-0 ${className}`}>
      {lines.map((line) => (
        <p key={line} className="truncate text-sm text-ink-2 first-letter:uppercase">
          {line}
        </p>
      ))}
    </div>
  );

  if (face === 'analog' || face === 'rings') {
    const roomForText = box.height > box.width * 0.8 + 40 || box.width > box.height * 1.6;
    const across = box.width > box.height * 1.6;
    const size = Math.max(
      40,
      Math.min(box.width - 24, box.height - (roomForText && !across ? 56 : 24)),
    );
    const Face = face === 'rings' ? RingsFace : AnalogFace;
    return timer(
      `flex items-center justify-center gap-4 ${across ? '' : 'flex-col'}`,
      <>
        <Face
          hour={at.hour}
          minute={at.minute}
          second={at.second}
          size={across ? Math.min(size, box.height - 24) : size}
        />
        {roomForText && details(across ? '' : 'text-center')}
      </>,
    );
  }

  if (face === 'stacked') {
    const each = Math.max(20, Math.min(box.height * 0.44, box.width * 0.4));
    const beside = box.width > each * 2.4;
    return timer(
      'flex items-center justify-center gap-[6%]',
      <>
        <p
          className="tabular font-display font-extrabold leading-[0.84] tracking-tighter"
          style={{ fontSize: each }}
        >
          <span className="block">{pad(at.hour)}</span>
          <span className="relax-art-text block">{pad(at.minute)}</span>
        </p>
        {beside && details('')}
      </>,
    );
  }

  if (face === 'words') {
    const spoken = spokenTime(at.hour, at.minute);
    const size = fluid(box, 0.075, 0.2, 16, 72);
    const part = spoken.part === 'đêm' ? 'ban đêm' : `buổi ${spoken.part}`;
    return timer(
      'flex flex-col justify-center px-5',
      <>
        <p
          className="line-clamp-3 font-display font-bold leading-[1.02] tracking-tight text-balance first-letter:uppercase"
          style={{ fontSize: size }}
        >
          {spoken.words}
        </p>
        <p
          className="mt-2 truncate text-ink-2 first-letter:uppercase"
          style={{ fontSize: Math.max(12, Math.min(20, size * 0.32)) }}
        >
          {[part, city, dateLine].filter(Boolean).join(' · ')}
        </p>
      </>,
    );
  }

  const thin = face === 'thin';
  const time = thin ? fluid(box, 0.3, 0.56, 24, 240) : fluid(box, 0.27, 0.48, 22, 220);
  const small = Math.max(12, Math.min(22, time * (thin ? 0.12 : 0.16)));
  const showSeconds = !thin && box.width > time * 3.4;
  return timer(
    'flex flex-col items-center justify-center text-center',
    <>
      <p
        className={`tabular font-display leading-none tracking-tight ${thin ? '' : 'font-extrabold'}`}
        style={{ fontSize: time, fontWeight: thin ? 200 : undefined }}
      >
        {pad(at.hour)}
        <span className={thin ? 'relax-colon' : undefined}>:</span>
        {pad(at.minute)}
        {showSeconds && (
          <span className="ml-1 align-top text-ink-2" style={{ fontSize: time * 0.3 }}>
            {pad(at.second)}
          </span>
        )}
      </p>
      {box.height > time + small * 1.6 + 20 && (
        <p
          className={`max-w-full truncate text-ink-2 ${
            thin ? 'mt-3 first-letter:uppercase' : 'mt-1 first-letter:uppercase'
          }`}
          style={{ fontSize: small }}
        >
          {lines.join(' · ')}
        </p>
      )}
    </>,
  );
}

const WEEKDAYS = ['T2', 'T3', 'T4', 'T5', 'T6', 'T7', 'CN'];

/** Six full weeks around a month, Monday first, each day with its lunar date. */
function monthDays(year: number, month: number) {
  const lead = (new Date(year, month, 1).getDay() + 6) % 7;
  return Array.from({ length: 42 }, (_, index) => {
    const date = new Date(year, month, index - lead + 1);
    return { date, lunar: lunarOf(date) };
  });
}

/** A month of days, Monday first, with the lunar date under each when there is room. */
export function CalendarWidget({ box }: WidgetProps) {
  const now = useNow(60_000);
  const today = new Date(now);
  const [shift, setShift] = useState(0);
  const view = new Date(today.getFullYear(), today.getMonth() + shift, 1);
  const year = view.getFullYear();
  const month = view.getMonth();

  const days = monthDays(year, month);

  const showLunar = box.height >= 300 && box.width >= 260;
  const todayLunar = lunarOf(today);
  const showFooter = box.height >= 340;
  const cell = Math.min((box.width - 24) / 7, (box.height - (showFooter ? 104 : 76)) / 6);
  const numberSize = Math.max(11, Math.min(18, cell * 0.36));
  const title =
    box.width < 230
      ? `Tháng ${month + 1}`
      : new Intl.DateTimeFormat('vi-VN', { month: 'long', year: 'numeric' }).format(view);

  return (
    <div className="flex h-full flex-col p-3">
      <div className="flex items-center gap-1">
        <button
          type="button"
          onClick={() => setShift(0)}
          className="min-w-0 flex-1 truncate rounded-full px-2 py-1 text-left text-sm font-semibold first-letter:uppercase hover:bg-wash"
          title="Về tháng này"
        >
          {title}
        </button>
        <button
          type="button"
          onClick={() => setShift(shift - 1)}
          aria-label="Tháng trước"
          className="grid size-8 place-items-center rounded-full text-ink-2 hover:bg-wash hover:text-ink"
        >
          <ChevronLeft aria-hidden="true" className="size-4" />
        </button>
        <button
          type="button"
          onClick={() => setShift(shift + 1)}
          aria-label="Tháng sau"
          className="grid size-8 place-items-center rounded-full text-ink-2 hover:bg-wash hover:text-ink"
        >
          <ChevronRight aria-hidden="true" className="size-4" />
        </button>
      </div>
      <table className="mt-1 w-full flex-1 table-fixed border-collapse text-center">
        <thead>
          <tr>
            {WEEKDAYS.map((day) => (
              <th key={day} scope="col" className="pb-1 text-[11px] font-semibold text-ink-3">
                {day}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {Array.from({ length: 6 }, (_, week) => (
            <tr key={week}>
              {days.slice(week * 7, week * 7 + 7).map(({ date, lunar }) => {
                const inMonth = date.getMonth() === month;
                const isToday = date.toDateString() === today.toDateString();
                return (
                  <td key={date.toISOString()} className="p-0 align-middle">
                    <span
                      className={`mx-auto flex flex-col items-center justify-center rounded-full leading-none ${
                        isToday ? 'bg-accent font-bold text-on-accent' : inMonth ? '' : 'text-ink-3'
                      }`}
                      style={{ width: cell * 0.86, height: cell * 0.86, fontSize: numberSize }}
                    >
                      {date.getDate()}
                      {showLunar && (
                        <span
                          className={`mt-0.5 text-[10px] ${isToday ? '' : lunar.day === 1 ? 'text-accent' : 'text-ink-3'}`}
                        >
                          {lunar.day === 1 ? `${lunar.day}/${lunar.month}` : lunar.day}
                        </span>
                      )}
                    </span>
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
      {showFooter && (
        <p className="mt-2 truncate px-1 text-xs text-ink-2">
          Âm lịch: ngày {todayLunar.day} tháng {todayLunar.month}
          {todayLunar.leap ? ' nhuận' : ''}, năm {yearName(todayLunar.year)}
        </p>
      )}
    </div>
  );
}

/** A scratch pad. Memory only: the hint under it says so. */
export function NotesWidget({ placement }: WidgetProps) {
  const text = useNotes((state) => state.text[placement.id] ?? '');
  const write = useNotes((state) => state.write);
  return (
    <div className="flex h-full flex-col p-4 pb-3">
      <textarea
        value={text}
        onChange={(event) => write(placement.id, event.target.value)}
        placeholder="Ghi vài dòng…"
        aria-label="Ghi chú, không được lưu lại"
        spellCheck={false}
        className="scrollbar-none min-h-0 w-full flex-1 resize-none bg-transparent leading-relaxed outline-none placeholder:text-ink-3"
      />
      <p className="mt-1 text-[11px] text-ink-3">Không lưu lại: tải lại trang là mất.</p>
    </div>
  );
}

/** Running focus timers, by widget: they keep going while relax mode is closed. */
const useFocusTimers = create<{
  timers: Record<string, FocusState>;
  set: (id: string, state: FocusState) => void;
}>((set, get) => ({
  timers: {},
  set: (id, state) => set({ timers: { ...get().timers, [id]: state } }),
}));

let chimeContext: AudioContext | null = null;

/** Two soft notes when a phase ends, on their own context so the music is not touched. */
function chime(): void {
  try {
    chimeContext ??= new AudioContext();
    const context = chimeContext;
    [659.25, 987.77].forEach((frequency, index) => {
      const start = context.currentTime + index * 0.22;
      const tone = context.createOscillator();
      const gain = context.createGain();
      tone.type = 'sine';
      tone.frequency.value = frequency;
      gain.gain.setValueAtTime(0, start);
      gain.gain.linearRampToValueAtTime(0.08, start + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, start + 1.2);
      tone.connect(gain).connect(context.destination);
      tone.start(start);
      tone.stop(start + 1.3);
    });
  } catch {
    // No Web Audio: the timer still changes on screen.
  }
  if ('vibrate' in navigator) navigator.vibrate([120, 80, 120]);
}

const clock = (ms: number) => {
  const seconds = Math.ceil(ms / 1000);
  return `${pad(Math.floor(seconds / 60))}:${pad(seconds % 60)}`;
};

/** Work, then rest, then work again: a Pomodoro timer. */
export function FocusWidget({ placement, box }: WidgetProps) {
  const lengths = focusLengths(optionValue(placement, 'length'));
  const stored = useFocusTimers((state) => state.timers[placement.id]);
  const save = useFocusTimers((state) => state.set);
  const state = stored ?? freshFocus(lengths);
  const now = useNow(state.endsAt === null ? 60_000 : 1000);

  // A phase that ended moves on, with a chime.
  useEffect(() => {
    const next = tickFocus(state, lengths, now);
    if (next !== state) {
      save(placement.id, next);
      chime();
    }
  }, [now, state, lengths, placement.id, save]);

  const left = remaining(state, now);
  const total = lengths[state.phase];
  const progress = 1 - left / total;
  const running = state.endsAt !== null;
  const compact = box.height < 170 || box.width < 150;
  const ring = Math.max(60, Math.min(box.width - 32, box.height - 84));
  const radius = 44;
  const circumference = 2 * Math.PI * radius;
  const phaseLabel = state.phase === 'work' ? 'Tập trung' : 'Nghỉ ngơi';

  const buttons = (
    <div className="flex items-center justify-center gap-1.5">
      <button
        type="button"
        onClick={() =>
          save(
            placement.id,
            running ? pauseFocus(state, Date.now()) : startFocus(state, Date.now()),
          )
        }
        aria-label={running ? 'Tạm dừng' : 'Bắt đầu'}
        className="grid size-10 place-items-center rounded-full bg-ink text-on-ink"
      >
        {running ? (
          <Pause aria-hidden="true" className="size-4" fill="currentColor" />
        ) : (
          <Play aria-hidden="true" className="ml-0.5 size-4" fill="currentColor" />
        )}
      </button>
      <button
        type="button"
        onClick={() => save(placement.id, skipFocus(state, lengths, Date.now()))}
        aria-label={state.phase === 'work' ? 'Chuyển sang nghỉ' : 'Chuyển sang tập trung'}
        className="grid size-10 place-items-center rounded-full text-ink-2 hover:bg-wash hover:text-ink"
      >
        <SkipForward aria-hidden="true" className="size-4" />
      </button>
      <button
        type="button"
        onClick={() => save(placement.id, freshFocus(lengths))}
        aria-label="Đặt lại"
        className="grid size-10 place-items-center rounded-full text-ink-2 hover:bg-wash hover:text-ink"
      >
        <RotateCcw aria-hidden="true" className="size-4" />
      </button>
    </div>
  );

  if (compact) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 p-3">
        <p className="text-xs font-semibold text-ink-2">
          {phaseLabel} · {state.done} phiên
        </p>
        <p
          className="tabular font-display text-3xl font-extrabold leading-none"
          role="timer"
          aria-label={`${phaseLabel}, còn ${clock(left)}`}
        >
          {clock(left)}
        </p>
        {buttons}
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 p-4">
      <div className="relative" style={{ width: ring, height: ring }}>
        <svg viewBox="0 0 100 100" className="size-full -rotate-90" aria-hidden="true">
          <circle cx="50" cy="50" r={radius} className="fill-none stroke-wash" strokeWidth="5" />
          <circle
            cx="50"
            cy="50"
            r={radius}
            className={`fill-none ${state.phase === 'work' ? 'stroke-accent' : 'stroke-ink-2'}`}
            strokeWidth="5"
            strokeLinecap="round"
            strokeDasharray={circumference}
            strokeDashoffset={circumference * (1 - progress)}
          />
        </svg>
        <div
          role="timer"
          aria-label={`${phaseLabel}, còn ${clock(left)}`}
          className="absolute inset-0 grid place-content-center text-center"
        >
          <p className="text-xs font-semibold text-ink-2">{phaseLabel}</p>
          <p
            className="tabular font-display font-extrabold leading-tight"
            style={{ fontSize: ring * 0.2 }}
          >
            {clock(left)}
          </p>
          <p className="text-xs text-ink-3">{state.done} phiên xong</p>
        </div>
      </div>
      {buttons}
    </div>
  );
}

/**
 * A circle that grows as you breathe in and shrinks as you breathe out, with the
 * step and a countdown in words. With motion reduced the circle holds still and
 * the words lead.
 */
export function BreatheWidget({ placement, box }: WidgetProps) {
  const pattern = optionValue(placement, 'pattern') as BreathPattern;
  const reduced = useReducedMotion();
  const circle = useRef<HTMLDivElement>(null);
  const [moment, setMoment] = useState(() => breathAt(pattern, 0));
  const [paused, setPaused] = useState(false);

  useEffect(() => {
    if (paused) return;
    const start = performance.now();
    let frame = 0;
    let shown = '';
    const tick = (at: number) => {
      frame = requestAnimationFrame(tick);
      const next = breathAt(pattern, at - start);
      if (circle.current)
        circle.current.style.scale = reduced ? '0.8' : String(0.55 + next.fill * 0.45);
      const key = `${next.label}${next.left}`;
      if (key !== shown) {
        shown = key;
        setMoment(next);
      }
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [pattern, reduced, paused]);

  const size = Math.max(64, Math.min(box.width, box.height) - 32);
  const steps = BREATH_PATTERNS[pattern].map((step) => step.seconds).join('–');
  return (
    <div className="grid h-full place-items-center p-4">
      <button
        type="button"
        onClick={() => setPaused(!paused)}
        aria-label={
          paused
            ? `Tiếp tục hít thở theo nhịp ${steps}`
            : `Tạm dừng hướng dẫn hít thở, nhịp ${steps}`
        }
        className="relative grid place-items-center rounded-full"
        style={{ width: size, height: size }}
      >
        <span aria-hidden="true" className="absolute inset-0 rounded-full border border-ink-3/40" />
        <div
          ref={circle}
          aria-hidden="true"
          className="breathe-circle absolute inset-0 rounded-full"
        />
        <span className="relative text-center">
          <span className="block font-semibold" style={{ fontSize: Math.max(14, size * 0.09) }}>
            {paused ? 'Tạm dừng' : moment.label}
          </span>
          {!paused && (
            <span
              className="tabular block text-ink-2"
              style={{ fontSize: Math.max(12, size * 0.07) }}
            >
              {moment.left}
            </span>
          )}
        </span>
      </button>
    </div>
  );
}
