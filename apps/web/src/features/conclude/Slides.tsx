import { ArrowRight, Download, Play, Share2 } from 'lucide-react';
import { animate } from 'motion/react';
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { Link } from 'react-router';
import { Artwork } from '@/design/Artwork';
import { useReducedMotion } from '@/design/motion';
import { toast } from '@/design/toast';
import { periodKey, periodLabel, periodOf, previousLabel, type Period } from '@/library/periods';
import { usePlayer } from '@/player/store';
import { drawPoster, sharePoster } from './poster';
import {
  changeFrom,
  PERSONA_MIN_PLAYS,
  type ConcludeReport,
  type Play as LoggedPlay,
} from './report';

const COUNT = new Intl.NumberFormat('vi-VN');
const DAY = new Intl.DateTimeFormat('vi-VN', { day: 'numeric', month: 'long' });
const TIME = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit' });
const WEEKDAYS = ['Thứ Hai', 'Thứ Ba', 'Thứ Tư', 'Thứ Năm', 'Thứ Sáu', 'Thứ Bảy', 'Chủ Nhật'];
const WEEKDAYS_SHORT = ['T2', 'T3', 'T4', 'T5', 'T6', 'T7', 'CN'];

export interface SlideProps {
  report: ConcludeReport;
  active: boolean;
}

const unit = (period: Period) => (period.level === 'year' ? 'năm' : 'tháng');

/** A headline's size by its length: YouTube titles run long. */
const titleSize = (title: string, large: string, small: string) =>
  title.length > 38 ? small : large;

function dateOf(key: string): Date {
  const [year = 1970, month = 1, day = 1] = key.split('-').map(Number);
  return new Date(year, month - 1, day);
}

function duration(seconds: number): string {
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} phút`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest ? `${hours} giờ ${rest} phút` : `${hours} giờ`;
}

/** Counts up to `value` the first time its slide is shown. Screen readers get the figure. */
function CountUp({ value, active }: { value: number; active: boolean }) {
  const shown = useRef<HTMLSpanElement>(null);
  const done = useRef(false);
  const reduce = useReducedMotion();
  useEffect(() => {
    const node = shown.current;
    if (!node) return;
    if (reduce || done.current) {
      node.textContent = COUNT.format(value);
      return;
    }
    if (!active) return;
    done.current = true;
    const controls = animate(0, value, {
      duration: Math.min(2.2, 0.8 + Math.log10(value + 1) * 0.35),
      ease: [0.16, 1, 0.3, 1],
      onUpdate: (current) => {
        node.textContent = COUNT.format(Math.round(current));
      },
    });
    return () => controls.stop();
  }, [active, reduce, value]);
  return (
    <>
      <span ref={shown} aria-hidden="true" className="tabular">
        0
      </span>
      <span className="sr-only">{COUNT.format(value)}</span>
    </>
  );
}

function Eyebrow({ children }: { children: ReactNode }) {
  return <p className="conclude-eyebrow">{children}</p>;
}

/** Artwork lifted off the card by a deep shadow. */
function FloatingArt({ url, className = '' }: { url: string | null; className?: string }) {
  return (
    <div className={`conclude-float ${className}`}>
      <Artwork url={url} size="lg" className="rounded-[1.75rem] shadow-2xl" />
    </div>
  );
}

function PlayButton({ tracks, label }: { tracks: LoggedPlay['track'][]; label: string }) {
  const play = usePlayer((state) => state.play);
  const [first] = tracks;
  if (!first) return null;
  return (
    <button
      type="button"
      onClick={() => play(first, tracks)}
      className="inline-flex min-h-12 items-center gap-2 rounded-full bg-ink px-6 font-semibold text-on-ink transition-transform active:scale-95"
    >
      <Play aria-hidden="true" className="size-4" fill="currentColor" />
      {label}
    </button>
  );
}

export function IntroSlide({
  report,
  owner,
  source,
  since,
}: SlideProps & { owner: string | null; source: 'device' | 'server'; since: number | null }) {
  const { period } = report;
  return (
    <div className="flex h-full flex-col justify-center-safe p-[clamp(1.5rem,5cqw,4rem)]">
      <Eyebrow>{owner ? `Musify Conclude · ${owner}` : 'Musify Conclude'}</Eyebrow>
      <h1 className="font-display mt-3 font-extrabold leading-[0.85] text-[clamp(3.5rem,19cqw,12rem)]">
        {period.level === 'year' ? period.year : `Tháng ${period.month}`}
      </h1>
      {period.level === 'month' && (
        <p className="font-display mt-2 text-[clamp(1.5rem,5cqw,3rem)] font-bold text-ink-2">
          năm {period.year}
        </p>
      )}
      <p className="mt-6 max-w-xl text-[clamp(1rem,2.4cqw,1.375rem)] text-ink-2">
        {report.plays > 0
          ? `Một ${unit(period)} âm nhạc của bạn, gói gọn trong vài trang.`
          : `Chưa có lượt nghe nào trong ${periodLabel(period).toLowerCase()}.`}{' '}
        {source === 'server'
          ? 'Tính từ mọi lượt nghe tài khoản ghi nhận, trên mọi thiết bị.'
          : `Tính từ những gì bạn nghe trên thiết bị này${since ? `, ghi lại từ ${DAY.format(since)}` : ''}.`}
      </p>
      {report.plays > 0 && (
        <p className="conclude-hint mt-10 inline-flex items-center gap-2 text-sm font-semibold text-ink-2">
          <span className="pointer-coarse:hidden">
            Cuộn chuột hoặc nhấn phím mũi tên để xem tiếp
          </span>
          <span className="hidden pointer-coarse:inline">Vuốt sang trái để xem tiếp</span>
          <ArrowRight aria-hidden="true" className="size-4" />
        </p>
      )}
    </div>
  );
}

export function EmptySlide({ report }: SlideProps) {
  return (
    <div className="flex h-full flex-col justify-center-safe p-[clamp(1.5rem,5cqw,4rem)]">
      <Eyebrow>{periodLabel(report.period)}</Eyebrow>
      <p className="font-display mt-3 text-[clamp(2rem,6cqw,3.5rem)] font-extrabold leading-tight">
        Chưa có gì để tổng kết.
      </p>
      <p className="mt-4 max-w-lg text-ink-2">
        Một bài được tính khi bạn nghe hơn 30 giây. Chọn {unit(report.period)} khác ở trên, hoặc
        nghe thêm rồi quay lại.
      </p>
      <Link to="/" className="mt-6 font-semibold underline underline-offset-4">
        Về Trang chủ
      </Link>
    </div>
  );
}

function Fact({ value, label, active }: { value: number; label: string; active: boolean }) {
  return (
    <div>
      <dd className="font-display text-[clamp(1.5rem,4.5cqw,2.75rem)] font-extrabold leading-none">
        <CountUp value={value} active={active} />
      </dd>
      <dt className="mt-1 text-sm text-ink-2">{label}</dt>
    </div>
  );
}

export function MinutesSlide({ report, active }: SlideProps) {
  const minutes = Math.round(report.seconds / 60);
  const change = changeFrom(report.seconds, report.previous?.seconds);
  return (
    <div className="flex h-full flex-col justify-center-safe p-[clamp(1.5rem,5cqw,4rem)]">
      <Eyebrow>Bạn đã nghe</Eyebrow>
      <p className="font-display mt-2 font-extrabold leading-[0.85] text-[clamp(4rem,20cqw,13rem)]">
        <CountUp value={minutes} active={active} />
      </p>
      <p className="mt-2 text-[clamp(1.25rem,3.4cqw,2rem)] font-semibold">
        phút nhạc{minutes >= 120 ? `, khoảng ${duration(report.seconds)}` : ''}
      </p>
      {change !== null && (
        <p className="conclude-chip mt-4 self-start">
          {change === 0
            ? `Bằng ${previousLabel(report.period)}`
            : `${change > 0 ? 'Nhiều hơn' : 'Ít hơn'} ${Math.abs(change)}% so với ${previousLabel(report.period)}`}
        </p>
      )}
      <dl className="mt-[clamp(1.5rem,5cqh,3rem)] grid grid-cols-2 gap-x-8 gap-y-5 sm:grid-cols-4">
        <Fact value={report.plays} label="lượt nghe" active={active} />
        <Fact value={report.tracks} label="bài khác nhau" active={active} />
        <Fact value={report.artists} label="nghệ sĩ" active={active} />
        <Fact value={report.activeDays} label="ngày có nhạc" active={active} />
      </dl>
    </div>
  );
}

/** "07:32, 1 tháng 11". */
function when(at: number) {
  return `${TIME.format(at)}, ${DAY.format(at)}`;
}

export function OpenerSlide({ report }: SlideProps) {
  const { opener, closer } = report;
  if (!opener) return null;
  return (
    <div className="grid h-full items-center gap-[clamp(1rem,4cqw,3rem)] p-[clamp(1.5rem,5cqw,4rem)] @[40rem]:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
      <FloatingArt
        url={opener.track.thumbnail}
        className="mx-auto w-[min(100%,30cqh)] @[40rem]:w-[min(100%,42cqh)]"
      />
      <div className="min-w-0">
        <Eyebrow>Bài mở màn</Eyebrow>
        <p
          className={`font-display mt-2 line-clamp-3 font-extrabold leading-[0.95] ${titleSize(opener.track.title, 'text-[clamp(1.75rem,5.5cqw,3.75rem)]', 'text-[clamp(1.4rem,3.6cqw,2.4rem)]')}`}
        >
          {opener.track.title}
        </p>
        <p className="mt-2 text-lg text-ink-2">{opener.track.artist}</p>
        <p className="mt-1 text-sm text-ink-3">lúc {when(opener.at)}</p>
        {closer && (
          <div className="mt-[clamp(1rem,5cqh,2.5rem)] flex items-center gap-3 border-t border-ink-3/30 pt-[clamp(1rem,4cqh,2rem)]">
            <Artwork url={closer.track.thumbnail} className="size-14 shrink-0 rounded-xl" />
            <div className="min-w-0">
              <p className="text-xs font-semibold uppercase tracking-wider text-ink-3">
                Và khép lại bằng
              </p>
              <p className="truncate font-semibold">{closer.track.title}</p>
              <p className="truncate text-sm text-ink-2">
                {closer.track.artist} · {when(closer.at)}
              </p>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

export function TopTrackSlide({ report }: SlideProps) {
  const top = report.topTracks[0];
  if (!top) return null;
  return (
    <div className="grid h-full items-center gap-[clamp(1rem,4cqw,3rem)] p-[clamp(1.5rem,5cqw,4rem)] @[40rem]:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)]">
      <FloatingArt
        url={top.track.thumbnail}
        className="mx-auto w-[min(100%,38cqh)] @[40rem]:w-[min(100%,50cqh)]"
      />
      <div className="min-w-0">
        <Eyebrow>Bài hát của {unit(report.period)}</Eyebrow>
        <p
          className={`font-display mt-2 line-clamp-3 font-extrabold leading-[0.92] ${titleSize(top.track.title, 'text-[clamp(2rem,6.5cqw,4.5rem)]', 'text-[clamp(1.5rem,4cqw,2.75rem)]')}`}
        >
          {top.track.title}
        </p>
        <p className="mt-3 text-lg text-ink-2">{top.track.artist}</p>
        <p className="mt-4 font-semibold">
          {COUNT.format(top.plays)} lượt · {duration(top.seconds)}
        </p>
        <div className="mt-6">
          <PlayButton tracks={[top.track]} label="Nghe lại" />
        </div>
      </div>
    </div>
  );
}

export function TopTracksSlide({ report }: SlideProps) {
  const most = report.topTracks[0]?.plays ?? 1;
  const tracks = report.topTracks.map((rank) => rank.track);
  return (
    <div className="flex h-full flex-col p-[clamp(1.25rem,4.5cqw,3.5rem)]">
      <Eyebrow>Nghe nhiều nhất</Eyebrow>
      <p className="font-display mt-1 text-[clamp(1.75rem,5cqw,3.25rem)] font-extrabold leading-none">
        {report.topTracks.length} bài không rời
      </p>
      <ol className="mt-[clamp(0.75rem,3cqh,2rem)] grid min-h-0 flex-1 content-center gap-[clamp(0.25rem,1.6cqh,0.875rem)]">
        {report.topTracks.map((rank, index) => (
          <li
            key={rank.track.id}
            className="grid grid-cols-[1.5rem_3rem_minmax(0,1fr)_auto] items-center gap-3"
            style={{ '--i': index } as CSSProperties}
          >
            <span className="font-display text-xl font-extrabold text-ink-3">{index + 1}</span>
            <Artwork url={rank.track.thumbnail} className="rounded-xl" />
            <span className="min-w-0">
              <span className="block truncate font-semibold">{rank.track.title}</span>
              <span className="block truncate text-sm text-ink-2">{rank.track.artist}</span>
              <span
                aria-hidden="true"
                className="mt-1.5 block h-1 overflow-hidden rounded-full bg-wash"
              >
                <span
                  className="conclude-grow block h-full origin-left rounded-full bg-accent"
                  style={{ '--v': rank.plays / most } as CSSProperties}
                />
              </span>
            </span>
            <span className="tabular text-sm font-semibold text-ink-2">
              {COUNT.format(rank.plays)}
            </span>
          </li>
        ))}
      </ol>
      <div className="mt-4">
        <PlayButton tracks={tracks} label={`Phát ${tracks.length} bài này`} />
      </div>
    </div>
  );
}

export function ArtistsSlide({ report }: SlideProps) {
  const [top, ...rest] = report.topArtists;
  if (!top) return null;
  return (
    <div className="grid h-full content-center-safe gap-[clamp(1rem,4cqh,2.5rem)] p-[clamp(1.5rem,5cqw,4rem)] @[40rem]:grid-cols-[minmax(0,1fr)_minmax(0,1fr)] @[40rem]:items-center">
      <div className="min-w-0">
        <div className="conclude-float w-[clamp(5rem,22cqh,15rem)] @[40rem]:w-[clamp(6rem,30cqh,15rem)]">
          <Artwork url={top.thumbnail} size="lg" className="rounded-full shadow-2xl" />
        </div>
        <Eyebrow>Nghệ sĩ của {unit(report.period)}</Eyebrow>
        <p className="font-display mt-1 text-[clamp(2rem,6cqw,4rem)] font-extrabold leading-[0.95]">
          {top.name}
        </p>
        <p className="mt-2 text-ink-2">
          {COUNT.format(top.plays)} lượt{top.topTrack ? ` · nhiều nhất là “${top.topTrack}”` : ''}
        </p>
      </div>
      {rest.length > 0 && (
        <ol className="grid gap-3">
          {rest.map((artist, index) => (
            <li key={artist.name} className="flex items-center gap-3">
              <span className="font-display w-6 text-lg font-extrabold text-ink-3">
                {index + 2}
              </span>
              <Artwork url={artist.thumbnail} className="size-12 shrink-0 rounded-full" />
              <span className="min-w-0 flex-1">
                <span className="block truncate font-semibold">{artist.name}</span>
                <span className="block text-sm text-ink-2">{COUNT.format(artist.plays)} lượt</span>
              </span>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}

/** Twenty-four spokes, one per hour; a tap or hover names the hour in the middle. */
function HourDial({ hours, peak }: { hours: number[]; peak: number }) {
  const [picked, setPicked] = useState<number | null>(null);
  const most = Math.max(1, ...hours);
  const shown = picked ?? peak;
  return (
    <div className="relative mx-auto aspect-square w-[min(100%,34cqh)] @[40rem]:w-[min(100%,52cqh)]">
      <svg
        viewBox="-100 -100 200 200"
        className="size-full"
        role="img"
        aria-label="Lượt nghe theo giờ trong ngày"
      >
        <circle r="44" className="fill-none stroke-ink-3/30" strokeWidth="0.6" />
        {hours.map((count, hour) => {
          const angle = (hour / 24) * Math.PI * 2 - Math.PI / 2;
          const length = 8 + (count / most) * 46;
          const x1 = Math.cos(angle) * 48;
          const y1 = Math.sin(angle) * 48;
          const x2 = Math.cos(angle) * (48 + length);
          const y2 = Math.sin(angle) * (48 + length);
          return (
            <line
              key={hour}
              x1={x1}
              y1={y1}
              x2={x2}
              y2={y2}
              strokeWidth="6.5"
              strokeLinecap="round"
              className={`cursor-pointer transition-[stroke] ${hour === shown ? 'stroke-accent' : 'stroke-ink-3/60 hover:stroke-ink-2'}`}
              onPointerEnter={() => setPicked(hour)}
              onPointerLeave={() => setPicked(null)}
              onClick={() => setPicked(hour)}
            >
              <title>{`${hour}h: ${count} lượt`}</title>
            </line>
          );
        })}
        {[0, 6, 12, 18].map((hour) => {
          const angle = (hour / 24) * Math.PI * 2 - Math.PI / 2;
          return (
            <text
              key={hour}
              x={Math.cos(angle) * 34}
              y={Math.sin(angle) * 34 + 3}
              textAnchor="middle"
              className="fill-ink-3 text-[8px] font-semibold"
            >
              {hour}h
            </text>
          );
        })}
      </svg>
      <div
        aria-live="polite"
        className="pointer-events-none absolute inset-0 grid place-content-center text-center"
      >
        <p className="font-display text-[clamp(1.5rem,6cqh,2.75rem)] font-extrabold leading-none">
          {shown}h
        </p>
        <p className="text-xs text-ink-2">{COUNT.format(hours[shown] ?? 0)} lượt</p>
      </div>
    </div>
  );
}

export function RhythmSlide({ report }: SlideProps) {
  const peakHour = report.hours.indexOf(Math.max(...report.hours));
  const weekdays = report.weekdays;
  const busiestDay = weekdays ? weekdays.indexOf(Math.max(...weekdays)) : -1;
  const most = Math.max(1, ...(weekdays ?? []));
  return (
    <div className="grid h-full content-center-safe gap-[clamp(1rem,4cqw,3rem)] p-[clamp(1.5rem,5cqw,4rem)] @[40rem]:grid-cols-[minmax(0,1fr)_minmax(0,1fr)] @[40rem]:items-center">
      <HourDial hours={report.hours} peak={Math.max(0, peakHour)} />
      <div className="min-w-0">
        <Eyebrow>Nhịp nghe</Eyebrow>
        {report.peakPart && (
          <p className="font-display mt-1 text-[clamp(1.75rem,5cqw,3.25rem)] font-extrabold leading-[0.95]">
            {report.peakPart.label} là giờ của bạn
          </p>
        )}
        {report.peakPart && (
          <p className="mt-2 text-ink-2">
            {report.peakPart.share}% lượt nghe rơi vào {report.peakPart.range}.
          </p>
        )}
        {weekdays && busiestDay >= 0 && (
          <>
            <div
              aria-hidden="true"
              className="mt-[clamp(1rem,5cqh,2.5rem)] flex h-[clamp(4rem,18cqh,8rem)] items-end gap-2"
            >
              {weekdays.map((count, day) => (
                <span
                  key={WEEKDAYS_SHORT[day]}
                  className="flex h-full flex-1 flex-col items-center justify-end gap-1"
                >
                  <span
                    className={`conclude-rise w-full rounded-md ${day === busiestDay ? 'bg-accent' : 'bg-ink-3/40'}`}
                    style={{ '--v': Math.max(0.04, count / most), '--i': day } as CSSProperties}
                  />
                  <span className="text-[11px] font-semibold text-ink-3">
                    {WEEKDAYS_SHORT[day]}
                  </span>
                </span>
              ))}
            </div>
            <p className="mt-3 text-sm text-ink-2">
              {WEEKDAYS[busiestDay]} là ngày trong tuần bạn nghe nhiều nhất.
            </p>
          </>
        )}
      </div>
    </div>
  );
}

export function TimelineSlide({ report }: SlideProps) {
  const [picked, setPicked] = useState<number | null>(null);
  const { period, timeline } = report;
  const most = Math.max(1, ...timeline);
  const label = (index: number) =>
    period.level === 'year' ? `Tháng ${index + 1}` : `Ngày ${index + 1}`;
  const shown = picked ?? timeline.indexOf(most);
  const headline =
    period.level === 'year'
      ? report.peakMonth
        ? `Tháng ${report.peakMonth.month} rộn ràng nhất`
        : 'Cả năm của bạn'
      : report.peakDay
        ? `${DAY.format(dateOf(report.peakDay.date))} là ngày đỉnh`
        : 'Cả tháng của bạn';
  return (
    <div className="flex h-full flex-col p-[clamp(1.5rem,5cqw,4rem)]">
      <Eyebrow>{period.level === 'year' ? 'Từng tháng' : 'Từng ngày'}</Eyebrow>
      <p className="font-display mt-1 text-[clamp(1.75rem,5cqw,3.25rem)] font-extrabold leading-[0.95]">
        {headline}
      </p>
      <p className="mt-2 text-ink-2" aria-live="polite">
        {label(shown)}: {COUNT.format(timeline[shown] ?? 0)} lượt
        {report.longestStreak > 1 ? ` · chuỗi dài nhất ${report.longestStreak} ngày liền` : ''}
      </p>
      <div
        role="group"
        aria-label="Lượt nghe theo thời gian"
        className="mt-[clamp(1rem,4cqh,2rem)] flex min-h-0 flex-1 items-end gap-[clamp(2px,0.6cqw,8px)]"
      >
        {timeline.map((count, index) => (
          <button
            key={index}
            type="button"
            aria-label={`${label(index)}: ${count} lượt`}
            onPointerEnter={() => setPicked(index)}
            onFocus={() => setPicked(index)}
            onClick={() => setPicked(index)}
            className="flex h-full flex-1 flex-col items-center justify-end gap-1"
          >
            <span
              className={`conclude-rise w-full rounded-t-md rounded-b-sm ${index === shown ? 'bg-accent' : 'bg-ink-3/40'}`}
              style={{ '--v': Math.max(0.02, count / most), '--i': index } as CSSProperties}
            />
            <span className="h-3 text-[10px] font-semibold text-ink-3">
              {period.level === 'year' ? index + 1 : (index + 1) % 5 === 1 ? index + 1 : ''}
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}

export function DiscoverSlide({ report, active }: SlideProps) {
  const { discoveries, longestSession, onRepeat } = report;
  const share =
    discoveries && report.tracks > 0 ? Math.round((discoveries.tracks / report.tracks) * 100) : 0;
  return (
    <div className="grid h-full content-center-safe gap-[clamp(1rem,4cqh,2.5rem)] p-[clamp(1.5rem,5cqw,4rem)] @[40rem]:grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)] @[40rem]:items-center">
      {discoveries && (
        <div>
          <Eyebrow>Khám phá</Eyebrow>
          <p className="font-display mt-1 font-extrabold leading-[0.85] text-[clamp(3.5rem,15cqw,9rem)]">
            <CountUp value={discoveries.tracks} active={active} />
          </p>
          <p className="mt-2 text-[clamp(1.1rem,3cqw,1.6rem)] font-semibold">
            bài bạn nghe lần đầu
          </p>
          <p className="mt-2 text-ink-2">
            {share}% những gì bạn nghe {unit(report.period)} này là mới, cùng{' '}
            {COUNT.format(discoveries.artists)} nghệ sĩ mới.
          </p>
        </div>
      )}
      <div className="grid gap-4">
        {longestSession && (
          <div className="conclude-tile">
            <p className="text-xs font-semibold uppercase tracking-wider text-ink-3">
              Phiên nghe dài nhất
            </p>
            <p className="font-display mt-1 text-2xl font-extrabold">
              {duration(longestSession.seconds)}
            </p>
            <p className="text-sm text-ink-2">
              {longestSession.plays} bài liền, bắt đầu lúc {when(longestSession.start)}
            </p>
          </div>
        )}
        {onRepeat && (
          <div className="conclude-tile flex items-center gap-3">
            <Artwork url={onRepeat.track.thumbnail} className="size-14 shrink-0 rounded-xl" />
            <div className="min-w-0">
              <p className="text-xs font-semibold uppercase tracking-wider text-ink-3">
                Nghe đi nghe lại
              </p>
              <p className="truncate font-semibold">{onRepeat.track.title}</p>
              <p className="text-sm text-ink-2">
                {onRepeat.plays} lần trong ngày {DAY.format(dateOf(onRepeat.date))}
              </p>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

export function PersonaSlide({ report, active }: SlideProps) {
  if (report.plays < PERSONA_MIN_PLAYS) return null;
  const { persona } = report;
  return (
    <div className="grid h-full content-center-safe gap-[clamp(1rem,4cqh,2.5rem)] p-[clamp(1.5rem,5cqw,4rem)] @[40rem]:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)] @[40rem]:items-center">
      <div>
        <Eyebrow>Bạn là</Eyebrow>
        <p className="font-display mt-1 text-[clamp(2.25rem,7cqw,4.75rem)] font-extrabold leading-[0.92]">
          {persona.name}
        </p>
        <p className="mt-3 text-[clamp(1rem,2.4cqw,1.3rem)] font-medium">{persona.subtitle}</p>
        <p className="mt-2 text-ink-2 max-sm:hidden">{persona.description}</p>
      </div>
      <dl className="grid gap-4">
        {persona.traits.map((trait, index) => (
          <div key={trait.label}>
            <div className="flex items-baseline justify-between gap-4">
              <dt className="font-semibold">{trait.label}</dt>
              <dd className="font-display tabular text-2xl font-bold">
                <CountUp value={trait.value} active={active} />
              </dd>
            </div>
            <div
              aria-hidden="true"
              className="mt-1.5 h-2 overflow-hidden rounded-full bg-wash-strong"
            >
              <span
                className="conclude-grow block h-full origin-left rounded-full"
                style={
                  {
                    '--v': trait.value / 100,
                    '--i': index,
                    background: `linear-gradient(90deg, ${persona.colors[0]}, ${persona.colors[1]})`,
                  } as CSSProperties
                }
              />
            </div>
          </div>
        ))}
      </dl>
    </div>
  );
}

export function ShareSlide({
  report,
  owner,
  onPick,
}: SlideProps & { owner: string | null; onPick: ((period: Period) => void) | null }) {
  const [busy, setBusy] = useState(false);
  const [now] = useState(Date.now);
  const canShare = typeof navigator.share === 'function';
  const tracks = report.topTracks.map((rank) => rank.track);
  const { period } = report;
  // From a year, its last month heard so far; from a month, its year.
  const other: Period =
    period.level === 'year'
      ? periodOf(Math.min(now, new Date(period.year, 11, 1).getTime()), 'month')
      : { level: 'year', year: period.year };

  const poster = async () => {
    setBusy(true);
    try {
      const blob = await drawPoster(report, owner);
      const how = await sharePoster(blob, `musify-conclude-${periodKey(period)}.png`);
      if (how === 'saved') toast('Đã lưu ảnh Conclude');
    } catch (error) {
      toast(error instanceof Error ? error.message : 'Không tạo được ảnh.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex h-full flex-col justify-center-safe p-[clamp(1.5rem,5cqw,4rem)]">
      <Eyebrow>{periodLabel(period)}</Eyebrow>
      <p className="font-display mt-1 text-[clamp(2rem,6.5cqw,4.5rem)] font-extrabold leading-[0.92]">
        Mang {unit(period)} nhạc này theo
      </p>
      <p className="mt-4 max-w-xl text-ink-2">
        Một tấm ảnh dọc với số phút, những bài và nghệ sĩ bạn nghe nhiều nhất, để lưu lại hay gửi
        cho bạn bè.
      </p>
      <div className="mt-8 flex flex-wrap gap-3">
        <PlayButton tracks={tracks} label={`Phát ${tracks.length} bài hàng đầu`} />
        <button
          type="button"
          onClick={() => void poster()}
          disabled={busy}
          className="inline-flex min-h-12 items-center gap-2 rounded-full bg-wash-strong px-6 font-semibold transition-colors hover:bg-wash disabled:opacity-60"
        >
          {canShare ? (
            <Share2 aria-hidden="true" className="size-4" />
          ) : (
            <Download aria-hidden="true" className="size-4" />
          )}
          {busy ? 'Đang tạo ảnh…' : canShare ? 'Chia sẻ ảnh' : 'Lưu ảnh'}
        </button>
      </div>
      {onPick && (
        <button
          type="button"
          onClick={() => onPick(other)}
          className="mt-8 inline-flex items-center gap-2 self-start font-semibold underline underline-offset-4"
        >
          Xem Conclude {periodLabel(other).toLowerCase()}
          <ArrowRight aria-hidden="true" className="size-4" />
        </button>
      )}
    </div>
  );
}
