import { useQuery } from '@tanstack/react-query';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from 'react';
import { Link, useSearchParams } from 'react-router';
import { useAccount } from '@/account/store';
import { usePageArt } from '@/design/ambient';
import { useReducedMotion } from '@/design/motion';
import { ErrorNotice } from '@/design/Page';
import { Glass } from '@/glass';
import { api } from '@/lib/api';
import {
  concludeSeason,
  parsePeriod,
  periodKey,
  periodLabel,
  periodOf,
  periodRange,
  previousPeriod,
  type Level,
  type Period,
} from '@/library/periods';
import { firstLoggedAt, readPlays } from '@/library/playLog';
import { fetchServerPlays } from './data';
import { buildReport, fromServerReport, type ConcludeReport } from './report';
import {
  ArtistsSlide,
  DiscoverSlide,
  EmptySlide,
  IntroSlide,
  MinutesSlide,
  OpenerSlide,
  PersonaSlide,
  RhythmSlide,
  ShareSlide,
  TimelineSlide,
  TopTrackSlide,
  TopTracksSlide,
} from './Slides';
import './conclude.css';

interface Slide {
  id: string;
  label: string;
  /** The two colours lit behind the deck while this slide is in front. */
  colors: readonly [string, string];
  render: (active: boolean) => ReactNode;
}

const ART: readonly [string, string] = ['var(--art-1)', 'var(--art-2)'];
const WARM: readonly [string, string] = ['#f59e0b', '#fb7185'];
const COOL: readonly [string, string] = ['#2dd4bf', '#38bdf8'];
const DUSK: readonly [string, string] = ['#818cf8', '#f472b6'];
/** Cards drawn each side of the front one. */
const DISTANCE = 1;
/** Wheel travel that turns one page. */
const WHEEL_STEP = 60;
/** After a wheel turn, ignore the rest of that flick for this long. */
const WHEEL_REST_MS = 650;
const SWIPE_PX = 56;

function slidesFor(
  report: ConcludeReport,
  owner: string | null,
  source: 'device' | 'server',
  since: number | null,
  onPick: ((period: Period) => void) | null,
): Slide[] {
  const persona = report.persona.colors;
  const props = (active: boolean) => ({ report, active });
  const intro: Slide = {
    id: 'intro',
    label: 'Mở đầu',
    colors: persona,
    render: (active) => (
      <IntroSlide {...props(active)} owner={owner} source={source} since={since} />
    ),
  };
  if (report.plays === 0) {
    return [
      intro,
      {
        id: 'empty',
        label: 'Chưa có dữ liệu',
        colors: COOL,
        render: (active) => <EmptySlide {...props(active)} />,
      },
    ];
  }
  const slides: (Slide | false)[] = [
    intro,
    {
      id: 'minutes',
      label: 'Số phút',
      colors: ART,
      render: (active) => <MinutesSlide {...props(active)} />,
    },
    report.opener !== null && {
      id: 'opener',
      label: 'Bài mở màn',
      colors: WARM,
      render: (active) => <OpenerSlide {...props(active)} />,
    },
    report.topTracks.length > 0 && {
      id: 'top-track',
      label: 'Bài hát hàng đầu',
      colors: ART,
      render: (active) => <TopTrackSlide {...props(active)} />,
    },
    report.topTracks.length > 1 && {
      id: 'top-tracks',
      label: 'Nghe nhiều nhất',
      colors: DUSK,
      render: (active) => <TopTracksSlide {...props(active)} />,
    },
    report.topArtists.length > 0 && {
      id: 'artists',
      label: 'Nghệ sĩ',
      colors: COOL,
      render: (active) => <ArtistsSlide {...props(active)} />,
    },
    {
      id: 'rhythm',
      label: 'Nhịp nghe',
      colors: DUSK,
      render: (active) => <RhythmSlide {...props(active)} />,
    },
    {
      id: 'timeline',
      label: 'Theo thời gian',
      colors: WARM,
      render: (active) => <TimelineSlide {...props(active)} />,
    },
    (report.discoveries !== null || report.longestSession !== null || report.onRepeat !== null) && {
      id: 'discover',
      label: 'Khám phá',
      colors: COOL,
      render: (active) => <DiscoverSlide {...props(active)} />,
    },
    report.plays >= 10 && {
      id: 'persona',
      label: 'Bạn là',
      colors: persona,
      render: (active) => <PersonaSlide {...props(active)} />,
    },
    {
      id: 'share',
      label: 'Chia sẻ',
      colors: ART,
      render: (active) => <ShareSlide {...props(active)} owner={owner} onPick={onPick} />,
    },
  ];
  return slides.filter((slide): slide is Slide => slide !== false);
}

/** Where a card sits for its distance from the front: beside, turned away, set back. */
function placement(offset: number, reduced: boolean): CSSProperties {
  const away = Math.abs(offset);
  if (reduced) {
    return {
      transform: `translate(-50%, -50%) translateX(${offset * 104}%)`,
      zIndex: 10 - Math.round(away),
    };
  }
  const side = Math.sign(offset);
  const turn = Math.max(-58, Math.min(58, -offset * 42));
  return {
    transform: `translate(-50%, -50%) translateX(${offset * 80 + side * Math.min(away, 1) * 12}%) translateZ(${-away * 260}px) rotateY(${turn}deg)`,
    zIndex: 10 - Math.round(away),
  };
}

function Deck({ slides, picker, label }: { slides: Slide[]; picker: ReactNode; label: string }) {
  const [index, setIndex] = useState(0);
  const [drag, setDrag] = useState(0);
  const reduced = useReducedMotion();
  const stage = useRef<HTMLElement>(null);
  const count = slides.length;
  const go = useCallback(
    (next: number) => setIndex(Math.max(0, Math.min(count - 1, next))),
    [count],
  );

  // A new period starts its story from the first page.
  const [shownFor, setShownFor] = useState(label);
  if (shownFor !== label) {
    setShownFor(label);
    setIndex(0);
  }

  // The wheel turns pages: down or right is next. One flick, one page.
  useEffect(() => {
    const element = stage.current;
    if (!element) return;
    let travel = 0;
    let restUntil = 0;
    const onWheel = (event: WheelEvent) => {
      if (event.ctrlKey) return;
      event.preventDefault();
      const now = performance.now();
      if (now < restUntil) {
        restUntil = now + 120;
        return;
      }
      travel += Math.abs(event.deltaY) >= Math.abs(event.deltaX) ? event.deltaY : event.deltaX;
      if (Math.abs(travel) >= WHEEL_STEP) {
        setIndex((current) => Math.max(0, Math.min(count - 1, current + Math.sign(travel))));
        travel = 0;
        restUntil = now + WHEEL_REST_MS;
      }
    };
    element.addEventListener('wheel', onWheel, { passive: false });
    return () => element.removeEventListener('wheel', onWheel);
  }, [count]);

  // Keys, from anywhere on the page. Caught before the player's shortcuts, which
  // would take the arrows to seek.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
      const target = event.target;
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLSelectElement ||
        target instanceof HTMLTextAreaElement
      )
        return;
      // A dialog or a menu walks its own items with the arrows.
      if (document.querySelector('dialog[open]')) return;
      if (target instanceof Element && target.closest('[role=menu], [role=dialog]')) return;
      const steps: Record<string, number> = {
        ArrowRight: 1,
        ArrowDown: 1,
        PageDown: 1,
        ArrowLeft: -1,
        ArrowUp: -1,
        PageUp: -1,
      };
      if (event.key === 'Home') go(0);
      else if (event.key === 'End') go(count - 1);
      else if (steps[event.key] !== undefined) go(index + (steps[event.key] ?? 0));
      else return;
      event.preventDefault();
      event.stopPropagation();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [count, go, index]);

  // Swipe: the deck follows the finger, and turns if it went far enough.
  const swipe = useRef<{ id: number; x: number; y: number; at: number; moved: boolean } | null>(
    null,
  );
  const width = () => stage.current?.clientWidth ?? 1;
  const onPointerDown = (event: React.PointerEvent<HTMLElement>) => {
    if (
      event.button !== 0 ||
      (event.target instanceof Element && event.target.closest('button, a, select, input'))
    )
      return;
    swipe.current = {
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      at: performance.now(),
      moved: false,
    };
  };
  const onPointerMove = (event: React.PointerEvent<HTMLElement>) => {
    const start = swipe.current;
    if (start?.id === event.pointerId) {
      const dx = event.clientX - start.x;
      if (!start.moved && Math.abs(dx) > 8 && Math.abs(dx) > Math.abs(event.clientY - start.y)) {
        start.moved = true;
        event.currentTarget.setPointerCapture(event.pointerId);
      }
      if (start.moved) setDrag(dx / (width() * 0.62));
    }
  };
  const onPointerUp = (event: React.PointerEvent<HTMLElement>) => {
    const start = swipe.current;
    if (start?.id !== event.pointerId) return;
    swipe.current = null;
    if (!start.moved) return;
    const dx = event.clientX - start.x;
    const speed = Math.abs(dx) / Math.max(1, performance.now() - start.at);
    if (Math.abs(dx) > SWIPE_PX || speed > 0.5) go(index - Math.sign(dx));
    setDrag(0);
  };

  const current = slides[index] ?? slides[0];
  const colors = current?.colors ?? ART;

  return (
    <main
      ref={stage}
      className="conclude-stage"
      data-dragging={drag !== 0 || undefined}
      style={{ '--c1': colors[0], '--c2': colors[1] } as CSSProperties}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
    >
      <div aria-hidden="true" className="conclude-orbs">
        <span />
        <span />
        <span />
      </div>

      <div className="conclude-bar">
        {picker}
        <span className="flex-1" />
        <span className="tabular whitespace-nowrap text-sm font-semibold text-ink-2">
          {index + 1} / {count}
        </span>
      </div>

      <section aria-roledescription="trình chiếu" aria-label={label} className="conclude-deck">
        {slides.map((slide, position) => {
          const offset = position - index + drag;
          if (Math.abs(position - index) > DISTANCE) return null;
          const active = position === index;
          return (
            <Glass
              key={slide.id}
              as="section"
              aria-roledescription="trang"
              aria-label={`${slide.label}, trang ${position + 1} trên ${count}`}
              aria-hidden={!active}
              // One big lens is drawn each frame: no colour fringing (three passes),
              // and the cards beside it are flat (conclude.css).
              optics={{ bezel: 28, refraction: 44, dispersion: 0 }}
              onClick={active ? undefined : () => go(position)}
              data-active={active || undefined}
              className="conclude-card"
              style={placement(offset, reduced)}
            >
              <div className="conclude-card-body" inert={!active}>
                {slide.render(active)}
              </div>
            </Glass>
          );
        })}
      </section>

      <button
        type="button"
        onClick={() => go(index - 1)}
        disabled={index === 0}
        aria-label="Trang trước"
        className="conclude-arrow left-[max(1rem,env(safe-area-inset-left))]"
      >
        <ChevronLeft aria-hidden="true" className="size-5" />
      </button>
      <button
        type="button"
        onClick={() => go(index + 1)}
        disabled={index === count - 1}
        aria-label="Trang sau"
        className="conclude-arrow right-[max(1rem,env(safe-area-inset-right))]"
      >
        <ChevronRight aria-hidden="true" className="size-5" />
      </button>

      <div role="group" aria-label="Các trang" className="conclude-dots">
        {slides.map((slide, position) => (
          <button
            key={slide.id}
            type="button"
            aria-label={slide.label}
            aria-current={position === index ? 'step' : undefined}
            onClick={() => go(position)}
          />
        ))}
      </div>
      <p aria-live="polite" className="sr-only">
        {current ? `${current.label}, trang ${index + 1} trên ${count}` : ''}
      </p>
    </main>
  );
}

const LEVELS: { value: Level; label: string }[] = [
  { value: 'month', label: 'Tháng' },
  { value: 'year', label: 'Năm' },
];

/** The choices for a level: the last two years of months, or every year since 2024. */
function choicesFor(level: Level, now: number): Period[] {
  if (level === 'year') {
    const years: Period[] = [];
    for (let year = new Date(now).getFullYear(); year >= 2024; year -= 1)
      years.push({ level, year });
    return years;
  }
  const months: Period[] = [];
  let period = periodOf(now, 'month');
  for (let step = 0; step < 24; step += 1) {
    months.push(period);
    period = previousPeriod(period);
  }
  return months;
}

function Picker({ period, onPick }: { period: Period; onPick: (period: Period) => void }) {
  const [now] = useState(Date.now);
  const choices = choicesFor(period.level, now);
  const switchTo = (level: Level) => {
    if (level === period.level) return;
    onPick(level === 'year' ? { level, year: period.year } : concludeMonth(period.year, now));
  };
  return (
    <Glass className="flex items-center gap-1 rounded-full p-1">
      <div role="group" aria-label="Cấp tổng kết" className="flex gap-0.5">
        {LEVELS.map((level) => (
          <button
            key={level.value}
            type="button"
            aria-pressed={period.level === level.value}
            onClick={() => switchTo(level.value)}
            className="h-9 rounded-full px-3.5 text-sm font-semibold text-ink-2 transition-colors hover:text-ink aria-pressed:bg-ink aria-pressed:text-on-ink"
          >
            {level.label}
          </button>
        ))}
      </div>
      <label className="relative">
        <span className="sr-only">Chọn {period.level === 'year' ? 'năm' : 'tháng'}</span>
        <select
          value={periodKey(period)}
          onChange={(event) => {
            const next = parsePeriod(event.target.value);
            if (next) onPick(next);
          }}
          className="h-9 appearance-none rounded-full bg-transparent pl-3 pr-3 text-sm font-semibold hover:bg-wash"
        >
          {choices.map((choice) => (
            <option key={periodKey(choice)} value={periodKey(choice)}>
              {periodLabel(choice)}
            </option>
          ))}
        </select>
      </label>
    </Glass>
  );
}

/** The month to show for a year: its last finished month, or December. */
function concludeMonth(year: number, now: number): Period {
  const current = periodOf(now, 'month');
  if (current.year !== year) return { level: 'month', year, month: 12 };
  const last = previousPeriod(current);
  return last.year === year ? last : current;
}

function Loading() {
  return (
    <main className="conclude-stage">
      <div
        aria-hidden="true"
        className="conclude-card conclude-card-loading"
        style={placement(0, true)}
      />
    </main>
  );
}

/** The listener's own Conclude: from the server when signed in (every device), else this device. */
function OwnConclude({ period, onPick }: { period: Period; onPick: (period: Period) => void }) {
  const signedIn = useAccount((state) => state.user !== null);
  const local = useQuery({ queryKey: ['plays'], queryFn: () => readPlays(), staleTime: 0 });
  const since = useQuery({ queryKey: ['plays', 'since'], queryFn: firstLoggedAt, staleTime: 0 });
  const { to } = periodRange(period);
  const { from } = periodRange(previousPeriod(period));
  const server = useQuery({
    queryKey: ['conclude', 'plays', periodKey(period)],
    queryFn: ({ signal }) => fetchServerPlays(from, to, signal),
    enabled: signedIn,
    staleTime: 60_000,
  });

  const fromServer = signedIn && server.data !== undefined;
  const report = useMemo(() => {
    if (fromServer) return buildReport(server.data.plays, period, server.data.earlier);
    return local.data ? buildReport(local.data, period) : null;
  }, [fromServer, server.data, local.data, period]);
  usePageArt(report?.topTracks[0]?.track.thumbnail ?? null);

  const waiting = signedIn ? server.isPending : local.isPending;
  if (waiting || (!report && !local.isError)) return <Loading />;
  if (!report) {
    return (
      <main className="px-(--gutter) pt-28">
        <ErrorNotice
          title="Không đọc được lịch sử nghe"
          error={local.error}
          onRetry={() => void local.refetch()}
        />
      </main>
    );
  }
  const source = fromServer ? 'server' : 'device';
  return (
    <Deck
      slides={slidesFor(report, null, source, since.data ?? null, onPick)}
      picker={<Picker period={period} onPick={onPick} />}
      label={`Musify Conclude, ${periodLabel(period)}`}
    />
  );
}

/** An admin's preview of someone's yearly Conclude, from the server's summary. */
function PreviewConclude({ userId, year }: { userId: string; year: number }) {
  const preview = useQuery({
    queryKey: ['admin', 'conclude', 'preview', userId, year],
    queryFn: ({ signal }) =>
      api<{ report?: unknown }>(
        `/admin/conclude/preview?${new URLSearchParams({ year: String(year), userId }).toString()}`,
        { signal },
      ),
  });
  const report = preview.data ? fromServerReport(preview.data.report) : null;
  if (preview.isPending) return <Loading />;
  if (preview.isError || !report) {
    return (
      <main className="px-(--gutter) pt-28">
        <ErrorNotice
          title="Không tải được bản xem trước"
          error={preview.error}
          onRetry={() => void preview.refetch()}
        />
      </main>
    );
  }
  const user = (preview.data.report as { user?: { fullName?: unknown } } | undefined)?.user;
  const owner = typeof user?.fullName === 'string' && user.fullName ? user.fullName : 'Người dùng';
  return (
    <Deck
      slides={slidesFor(report, owner, 'server', null, null)}
      picker={
        <Glass className="rounded-full px-4 py-2 text-sm font-semibold">
          <Link to="/admin/conclude" className="underline">
            Quản trị
          </Link>{' '}
          · Xem trước {periodLabel(report.period).toLowerCase()}
        </Glass>
      }
      label={`Musify Conclude của ${owner}, ${periodLabel(report.period)}`}
    />
  );
}

/** `?p=2026-11` or `?p=2026`; links from before the rename say `?year=2026`. */
function requestedPeriod(params: URLSearchParams): Period | null {
  return parsePeriod(params.get('p') ?? params.get('year'));
}

export default function ConcludePage() {
  const [params, setParams] = useSearchParams();
  const [now] = useState(() => new Date());
  const requested = requestedPeriod(params);
  const period =
    requested ?? concludeSeason(now) ?? previousPeriod(periodOf(now.getTime(), 'month'));
  const previewOf = params.get('user');
  const isAdmin = useAccount((state) => state.user?.role === 'admin');

  useEffect(() => {
    document.title = `Musify Conclude · ${periodLabel(period)} · Musify`;
  }, [period]);

  const pick = (next: Period) => setParams({ p: periodKey(next) }, { replace: true });

  if (previewOf && isAdmin) {
    return <PreviewConclude userId={previewOf} year={period.year} />;
  }
  return <OwnConclude period={period} onPick={pick} />;
}
