import { useQuery } from '@tanstack/react-query';
import { ArrowDown, Download, Play, Share2 } from 'lucide-react';
import { animate, motion, useInView, useReducedMotion } from 'motion/react';
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Link, useSearchParams } from 'react-router';
import { useAccount } from '@/account/store';
import { usePageArt } from '@/design/ambient';
import { Artwork } from '@/design/Artwork';
import { ErrorNotice, Page } from '@/design/Page';
import { toast } from '@/design/toast';
import { Glass } from '@/glass';
import { api } from '@/lib/api';
import { firstLoggedAt, readPlays } from '@/library/playLog';
import { usePlayer } from '@/player/store';
import { drawPoster, sharePoster } from './poster';
import {
  buildReport,
  fromServerReport,
  PERSONA_MIN_PLAYS,
  periodLabel,
  wrapUpSeason,
  yearsWithPlays,
  type Period,
  type WrapUpReport,
} from './report';

const COUNT = new Intl.NumberFormat('vi-VN');
const DAY = new Intl.DateTimeFormat('vi-VN', { day: 'numeric', month: 'long', year: 'numeric' });
const SPRING = { type: 'spring', stiffness: 320, damping: 34 } as const;

/** Rises into place the first time it scrolls into view. Never wrap glass in it: it fades. */
function Reveal({
  children,
  delay = 0,
  className = '',
}: {
  children: ReactNode;
  delay?: number;
  className?: string;
}) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 40 }}
      whileInView={{ opacity: 1, y: 0 }}
      viewport={{ once: true, amount: 0.35 }}
      transition={{ ...SPRING, delay }}
      className={className}
    >
      {children}
    </motion.div>
  );
}

/** Counts up to `value` when it comes into view. Screen readers get the figure once. */
function CountUp({ value }: { value: number }) {
  const shown = useRef<HTMLSpanElement>(null);
  const inView = useInView(shown, { once: true, amount: 0.6 });
  const reduce = useReducedMotion();
  useEffect(() => {
    const node = shown.current;
    if (!node) return;
    if (reduce) {
      node.textContent = COUNT.format(value);
      return;
    }
    if (!inView) return;
    const controls = animate(0, value, {
      duration: Math.min(2.2, 0.8 + Math.log10(value + 1) * 0.35),
      ease: [0.16, 1, 0.3, 1],
      onUpdate: (current) => {
        node.textContent = COUNT.format(Math.round(current));
      },
    });
    return () => controls.stop();
  }, [inView, reduce, value]);
  return (
    <>
      <span ref={shown} aria-hidden="true" className="tabular">
        0
      </span>
      <span className="sr-only">{COUNT.format(value)}</span>
    </>
  );
}

function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section aria-label={label} className="flex min-h-[80dvh] flex-col justify-center py-16">
      {children}
    </section>
  );
}

function Eyebrow({ children }: { children: ReactNode }) {
  return <p className="text-sm font-semibold text-ink-2 sm:text-base">{children}</p>;
}

function Headline({ children }: { children: ReactNode }) {
  return (
    <h2 className="font-display mt-2 text-[clamp(2.25rem,6vw,4.75rem)] font-extrabold leading-[0.95] text-balance">
      {children}
    </h2>
  );
}

function Fact({ value, label }: { value: number; label: string }) {
  return (
    <div>
      <dd className="font-display tabular text-4xl font-bold sm:text-5xl">{COUNT.format(value)}</dd>
      <dt className="mt-1 text-sm text-ink-2">{label}</dt>
    </div>
  );
}

function Minutes({ report }: { report: WrapUpReport }) {
  const minutes = Math.round(report.seconds / 60);
  return (
    <Section label="Thời gian nghe">
      <Reveal>
        <Eyebrow>Bạn đã nghe</Eyebrow>
        <p className="font-display mt-2 text-[clamp(4.5rem,18vw,14rem)] font-extrabold leading-[0.85]">
          <CountUp value={minutes} />
        </p>
        <p className="font-display mt-3 text-3xl font-bold sm:text-4xl">phút nhạc</p>
      </Reveal>
      <Reveal delay={0.15}>
        <dl className="mt-14 grid grid-cols-2 gap-x-10 gap-y-8 sm:grid-cols-3 xl:grid-cols-5">
          <Fact value={report.plays} label="lượt nghe" />
          <Fact value={report.tracks} label="bài khác nhau" />
          <Fact value={report.artists} label="nghệ sĩ" />
          <Fact value={report.activeDays} label="ngày có nhạc" />
          <Fact value={report.longestStreak} label="ngày liền nhau dài nhất" />
        </dl>
      </Reveal>
    </Section>
  );
}

function TopTrack({ report }: { report: WrapUpReport }) {
  const play = usePlayer((state) => state.play);
  const top = report.topTracks[0];
  if (!top) return null;
  const list = report.topTracks.map((rank) => rank.track);
  return (
    <Section label="Bài hát của năm">
      <div className="grid items-center gap-10 md:grid-cols-[minmax(0,28rem)_minmax(0,1fr)] xl:gap-16">
        <motion.div
          initial={{ opacity: 0, scale: 0.9, rotate: -3 }}
          whileInView={{ opacity: 1, scale: 1, rotate: 0 }}
          viewport={{ once: true, amount: 0.4 }}
          transition={SPRING}
        >
          <Artwork
            url={top.track.thumbnail}
            size="lg"
            className="w-full rounded-[2rem] shadow-[0_40px_80px_-30px_rgb(0_0_0/0.7)]"
          />
        </motion.div>
        <Reveal delay={0.1} className="min-w-0">
          <Eyebrow>
            {report.period === 'all' ? 'Bài hát của bạn' : `Bài hát của năm ${report.period}`}
          </Eyebrow>
          <Headline>{top.track.title}</Headline>
          <p className="mt-3 text-xl text-ink-2 [overflow-wrap:anywhere]">{top.track.artist}</p>
          <p className="mt-6 text-ink-2">
            <span className="font-display tabular text-3xl font-bold text-ink">
              {COUNT.format(top.plays)}
            </span>{' '}
            lượt nghe
            {top.seconds > 0 && ` · ${COUNT.format(Math.round(top.seconds / 60))} phút`}
          </p>
          <button
            type="button"
            onClick={() => play(top.track, list)}
            className="mt-8 inline-flex min-h-11 items-center gap-2 rounded-full bg-ink px-6 font-semibold text-on-ink transition-transform active:scale-95"
          >
            <Play aria-hidden="true" className="size-4 fill-current" />
            Phát lại
          </button>
        </Reveal>
      </div>
    </Section>
  );
}

function TopTracks({ report }: { report: WrapUpReport }) {
  const play = usePlayer((state) => state.play);
  if (report.topTracks.length < 2) return null;
  const list = report.topTracks.map((rank) => rank.track);
  const most = report.topTracks[0]?.plays ?? 1;
  return (
    <Section label="Nghe nhiều nhất">
      <Reveal>
        <Eyebrow>Những bài bạn nghe nhiều nhất</Eyebrow>
        <Headline>Những bài không rời tai</Headline>
      </Reveal>
      <ol className="mt-10 grid gap-x-12 gap-y-2 lg:grid-cols-2">
        {report.topTracks.map((rank, index) => (
          <motion.li
            key={rank.track.id}
            initial={{ opacity: 0, x: -24 }}
            whileInView={{ opacity: 1, x: 0 }}
            viewport={{ once: true, amount: 0.5 }}
            transition={{ ...SPRING, delay: index * 0.06 }}
          >
            <button
              type="button"
              onClick={() => play(rank.track, list)}
              className="group grid w-full grid-cols-[3rem_4rem_minmax(0,1fr)] items-center gap-4 rounded-3xl p-2 text-left transition-colors hover:bg-wash sm:grid-cols-[4rem_5rem_minmax(0,1fr)]"
            >
              <span className="font-display tabular text-center text-4xl font-extrabold text-ink-3 group-hover:text-ink sm:text-5xl">
                {index + 1}
              </span>
              <Artwork url={rank.track.thumbnail} className="rounded-art" />
              <span className="min-w-0">
                <span className="block truncate text-lg font-semibold">{rank.track.title}</span>
                <span className="block truncate text-ink-2">{rank.track.artist}</span>
                <span className="mt-2 flex items-center gap-3 text-sm text-ink-3">
                  <span
                    aria-hidden="true"
                    className="h-1 flex-1 overflow-hidden rounded-full bg-wash-strong"
                  >
                    <span
                      className="block h-full rounded-full bg-ink-2"
                      style={{ width: `${(rank.plays / most) * 100}%` }}
                    />
                  </span>
                  <span className="tabular shrink-0">{COUNT.format(rank.plays)} lượt</span>
                </span>
              </span>
            </button>
          </motion.li>
        ))}
      </ol>
    </Section>
  );
}

function TopArtists({ report }: { report: WrapUpReport }) {
  const [lead, ...others] = report.topArtists;
  if (!lead) return null;
  return (
    <Section label="Nghệ sĩ gắn bó">
      <div className="grid items-center gap-12 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
        <Reveal>
          <Eyebrow>Nghệ sĩ bạn nghe nhiều nhất</Eyebrow>
          <p className="font-display mt-2 text-[clamp(3.5rem,11vw,9rem)] font-extrabold leading-[0.88] [overflow-wrap:anywhere]">
            {lead.name}
          </p>
          <p className="mt-5 text-lg text-ink-2">
            <span className="tabular font-semibold text-ink">{COUNT.format(lead.plays)}</span> lượt
            nghe
            {lead.topTrack && (
              <>
                , nhiều nhất là <span className="font-semibold text-ink">{lead.topTrack}</span>
              </>
            )}
          </p>
          <Link
            to={`/artist/name/${encodeURIComponent(lead.name)}`}
            className="mt-6 inline-flex font-semibold underline underline-offset-4"
          >
            Xem trang nghệ sĩ
          </Link>
        </Reveal>
        {others.length > 0 && (
          <ol className="space-y-5">
            {others.map((artist, index) => (
              <motion.li
                key={artist.name}
                initial={{ opacity: 0, y: 24 }}
                whileInView={{ opacity: 1, y: 0 }}
                viewport={{ once: true, amount: 0.5 }}
                transition={{ ...SPRING, delay: index * 0.07 }}
                className="flex items-center gap-4"
              >
                <span className="font-display tabular w-10 text-3xl font-extrabold text-ink-3">
                  {index + 2}
                </span>
                <Artwork url={artist.thumbnail} className="size-14 shrink-0 rounded-full" />
                <span className="min-w-0">
                  <span className="font-display block truncate text-2xl font-bold">
                    {artist.name}
                  </span>
                  <span className="tabular block text-sm text-ink-2">
                    {COUNT.format(artist.plays)} lượt
                  </span>
                </span>
              </motion.li>
            ))}
          </ol>
        )}
      </div>
    </Section>
  );
}

/** Bars that grow from the baseline in turn. The written summary carries the meaning. */
function Bars({
  counts,
  peak,
  labels,
}: {
  counts: number[];
  peak: number;
  labels: (index: number) => string | null;
}) {
  const most = Math.max(1, ...counts);
  return (
    <div aria-hidden="true" className="mt-10">
      <div className="flex h-44 items-end gap-[3px] sm:h-56 sm:gap-1.5">
        {counts.map((count, index) => (
          <motion.span
            key={index}
            initial={{ scaleY: 0 }}
            whileInView={{ scaleY: 1 }}
            viewport={{ once: true, amount: 0.6 }}
            transition={{ ...SPRING, delay: index * 0.025 }}
            className={`block flex-1 origin-bottom rounded-t-md ${index === peak ? 'bg-accent' : 'bg-wash-strong'}`}
            style={{ height: `${Math.max(2, (count / most) * 100)}%` }}
          />
        ))}
      </div>
      <div className="mt-2 flex gap-[3px] text-xs text-ink-3 sm:gap-1.5">
        {counts.map((_, index) => (
          <span key={index} className="flex-1 text-center">
            {labels(index)}
          </span>
        ))}
      </div>
    </div>
  );
}

const MONTHS = [
  'Th1',
  'Th2',
  'Th3',
  'Th4',
  'Th5',
  'Th6',
  'Th7',
  'Th8',
  'Th9',
  'Th10',
  'Th11',
  'Th12',
];

function When({ report }: { report: WrapUpReport }) {
  const peakHour = report.hours.indexOf(Math.max(...report.hours));
  const part = report.peakPart;
  return (
    <Section label="Bạn nghe vào lúc nào">
      <Reveal>
        <Eyebrow>Giờ nghe của bạn</Eyebrow>
        <Headline>
          {part ? `Nhạc của bạn thuộc về ${part.label.toLowerCase()}` : 'Giờ nào cũng có nhạc'}
        </Headline>
        <p className="mt-4 text-lg text-ink-2">
          Giờ nghe nhiều nhất: {peakHour}h – {peakHour + 1}h (
          {COUNT.format(report.hours[peakHour] ?? 0)} lượt).
        </p>
      </Reveal>
      <Bars
        counts={report.hours}
        peak={peakHour}
        labels={(hour) => (hour % 6 === 0 ? `${hour}h` : null)}
      />
      <dl className="mt-12 grid grid-cols-2 gap-x-10 gap-y-8 lg:grid-cols-4">
        {report.dayParts.map((dayPart) => (
          <div key={dayPart.id}>
            <dd className="font-display tabular text-4xl font-bold sm:text-5xl">
              {dayPart.share}%
            </dd>
            <dt className="mt-1 text-sm text-ink-2">
              {dayPart.label} · {dayPart.range}
            </dt>
          </div>
        ))}
      </dl>
    </Section>
  );
}

function Months({ report }: { report: WrapUpReport }) {
  if (report.period === 'all' || !report.peakMonth) return null;
  const peak = report.peakMonth.month - 1;
  return (
    <Section label="Tháng của bạn">
      <Reveal>
        <Eyebrow>Tháng sôi nổi nhất</Eyebrow>
        <Headline>Tháng {report.peakMonth.month}</Headline>
        <p className="mt-4 text-lg text-ink-2">
          {COUNT.format(report.peakMonth.plays)} lượt nghe
          {report.peakDay &&
            ` · ngày nghe nhiều nhất là ${DAY.format(new Date(`${report.peakDay.date}T12:00:00`))} với ${COUNT.format(report.peakDay.plays)} lượt`}
          .
        </p>
      </Reveal>
      <Bars counts={report.months} peak={peak} labels={(month) => MONTHS[month] ?? null} />
    </Section>
  );
}

function Persona({ report }: { report: WrapUpReport }) {
  if (report.plays < PERSONA_MIN_PLAYS) return null;
  const { persona } = report;
  return (
    <Section label="Bạn là ai khi nghe nhạc">
      <div className="grid items-center gap-12 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <Reveal>
          <Eyebrow>Cách bạn nghe nhạc</Eyebrow>
          <Headline>{persona.name}</Headline>
          <p className="mt-4 text-xl font-medium">{persona.subtitle}</p>
          <p className="mt-3 text-lg text-ink-2">{persona.description}</p>
        </Reveal>
        <dl className="space-y-6">
          {persona.traits.map((trait, index) => (
            <div key={trait.label}>
              <div className="flex items-baseline justify-between gap-4">
                <dt className="font-semibold">{trait.label}</dt>
                <dd className="font-display tabular text-2xl font-bold">{trait.value}</dd>
              </div>
              <div
                aria-hidden="true"
                className="mt-2 h-2 overflow-hidden rounded-full bg-wash-strong"
              >
                <motion.span
                  initial={{ scaleX: 0 }}
                  whileInView={{ scaleX: trait.value / 100 }}
                  viewport={{ once: true, amount: 0.8 }}
                  transition={{ ...SPRING, delay: index * 0.1 }}
                  className="block h-full origin-left rounded-full bg-accent"
                />
              </div>
            </div>
          ))}
        </dl>
      </div>
    </Section>
  );
}

function Share({ report, owner }: { report: WrapUpReport; owner: string | null }) {
  const play = usePlayer((state) => state.play);
  const [busy, setBusy] = useState(false);
  const list = report.topTracks.map((rank) => rank.track);
  const first = list[0];
  const canShare = typeof navigator.share === 'function';

  const poster = async () => {
    setBusy(true);
    try {
      const blob = await drawPoster(report, owner);
      const name = `musify-wrap-up-${report.period}.png`;
      const how = await sharePoster(blob, name);
      if (how === 'saved') toast('Đã lưu ảnh Wrap-Up');
    } catch (error) {
      toast(error instanceof Error ? error.message : 'Không tạo được ảnh.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <section aria-label="Lưu và chia sẻ" className="py-20">
      <Reveal>
        <Eyebrow>{periodLabel(report.period)}</Eyebrow>
        <Headline>Mang năm nhạc của bạn theo</Headline>
        <p className="mt-4 text-lg text-ink-2">
          Một tấm ảnh dọc với số phút, những bài và nghệ sĩ bạn nghe nhiều nhất, để lưu lại hay gửi
          cho bạn bè.
        </p>
      </Reveal>
      <div className="mt-10 flex flex-wrap gap-3">
        {first && (
          <Glass
            as="button"
            type="button"
            variant="tinted"
            optics={{ bezel: 12, refraction: 16 }}
            onClick={() => play(first, list)}
            className="inline-flex min-h-12 items-center gap-2 rounded-full px-6 font-semibold text-on-accent transition-transform active:scale-95"
          >
            <Play aria-hidden="true" className="size-4 fill-current" />
            Phát {list.length} bài này
          </Glass>
        )}
        <button
          type="button"
          onClick={() => void poster()}
          disabled={busy}
          className="inline-flex min-h-12 items-center gap-2 rounded-full bg-wash px-6 font-semibold transition-colors hover:bg-wash-strong disabled:opacity-60"
        >
          {canShare ? (
            <Share2 aria-hidden="true" className="size-4" />
          ) : (
            <Download aria-hidden="true" className="size-4" />
          )}
          {busy ? 'Đang tạo ảnh…' : canShare ? 'Chia sẻ ảnh' : 'Lưu ảnh'}
        </button>
      </div>
    </section>
  );
}

function PeriodPicker({
  periods,
  value,
  onChange,
}: {
  periods: Period[];
  value: Period;
  onChange: (period: Period) => void;
}) {
  if (periods.length < 2) return null;
  return (
    <div role="group" aria-label="Giai đoạn" className="mt-8 flex flex-wrap gap-2">
      {periods.map((period) => (
        <button
          key={String(period)}
          type="button"
          aria-pressed={value === period}
          onClick={() => onChange(period)}
          className={`rounded-full px-4 py-2 text-sm font-semibold transition-colors ${
            value === period ? 'bg-ink text-on-ink' : 'bg-wash text-ink-2 hover:text-ink'
          }`}
        >
          {period === 'all' ? 'Toàn hành trình' : period}
        </button>
      ))}
    </div>
  );
}

function Story({
  report,
  owner,
  source,
  picker,
  since,
}: {
  report: WrapUpReport;
  owner: string | null;
  source: 'device' | 'server';
  picker: ReactNode;
  since: number | null;
}) {
  usePageArt(report.topTracks[0]?.track.thumbnail ?? null);
  const title = report.period === 'all' ? 'Hành trình âm nhạc' : `Năm ${report.period}`;
  return (
    <>
      <section
        aria-label="Mở đầu"
        className="flex min-h-[calc(100dvh-14rem)] flex-col justify-center"
      >
        <motion.div
          initial={{ opacity: 0, y: 30 }}
          animate={{ opacity: 1, y: 0 }}
          transition={SPRING}
        >
          <Eyebrow>{owner ? `Musify Wrap-Up · ${owner}` : 'Musify Wrap-Up'}</Eyebrow>
          <h1 className="font-display mt-2 text-[clamp(3.5rem,13vw,11rem)] font-extrabold leading-[0.88] text-balance">
            {title} của bạn
          </h1>
          <p className="mt-5 text-lg text-ink-2">
            {source === 'server'
              ? 'Xem trước từ lượt nghe máy chủ ghi nhận cho tài khoản này.'
              : 'Dựng từ những gì bạn đã nghe trên thiết bị này.'}
            {source === 'device' &&
              since !== null &&
              ` Musify ghi lại từng lượt nghe từ ${DAY.format(since)}.`}
          </p>
        </motion.div>
        {picker}
        {report.plays > 0 && (
          <ArrowDown
            aria-hidden="true"
            className="mt-14 size-6 animate-bounce text-ink-3 motion-reduce:animate-none"
          />
        )}
      </section>
      {report.plays === 0 ? (
        <section aria-label="Chưa có dữ liệu" className="py-16">
          <p className="font-display text-3xl font-bold">
            Chưa có lượt nghe nào trong giai đoạn này.
          </p>
          <p className="mt-3 text-lg text-ink-2">
            {source === 'device'
              ? 'Wrap-Up được dựng từ những bài bạn nghe trên thiết bị này. Một bài được tính khi bạn nghe hơn 30 giây.'
              : 'Người này chưa nghe bài nào khi đã đăng nhập trong giai đoạn này.'}
          </p>
          {source === 'device' && (
            <Link to="/" className="mt-6 inline-flex font-semibold underline underline-offset-4">
              Về Trang chủ
            </Link>
          )}
        </section>
      ) : (
        <>
          <Minutes report={report} />
          <TopTrack report={report} />
          <TopTracks report={report} />
          <TopArtists report={report} />
          <When report={report} />
          <Months report={report} />
          <Persona report={report} />
          <Share report={report} owner={owner} />
        </>
      )}
    </>
  );
}

/** The listener's own Wrap-Up, from this device's play log. */
function OwnWrapUp({ requested }: { requested: Period | null }) {
  const plays = useQuery({ queryKey: ['plays'], queryFn: () => readPlays(), staleTime: 0 });
  const since = useQuery({ queryKey: ['plays', 'since'], queryFn: firstLoggedAt, staleTime: 0 });
  const [now] = useState(() => new Date());
  const [chosen, setChosen] = useState<Period | null>(requested);
  const years = useMemo(() => yearsWithPlays(plays.data ?? []), [plays.data]);
  const fallback = wrapUpSeason(now) ?? years[0] ?? now.getFullYear();
  const period = chosen ?? fallback;
  const report = useMemo(() => buildReport(plays.data ?? [], period), [plays.data, period]);
  const periods: Period[] = [
    ...new Set<Period>([...years, ...(typeof period === 'number' ? [period] : [])]),
  ].sort((a, b) => Number(b) - Number(a));
  periods.push('all');

  if (plays.isPending)
    return <div aria-hidden="true" className="h-[60dvh] animate-pulse rounded-3xl bg-wash" />;
  if (plays.isError) {
    return (
      <ErrorNotice
        title="Không đọc được lịch sử nghe trên thiết bị này"
        error={plays.error}
        onRetry={() => void plays.refetch()}
      />
    );
  }
  return (
    <Story
      // A new period starts its story from the top, animations included.
      key={String(period)}
      report={report}
      owner={null}
      source="device"
      since={since.data ?? null}
      picker={<PeriodPicker periods={periods} value={period} onChange={setChosen} />}
    />
  );
}

/** An admin's preview of someone's Wrap-Up, from the server's plays. */
function PreviewWrapUp({ userId, period }: { userId: string; period: Period }) {
  const preview = useQuery({
    queryKey: ['admin', 'wrap-up', 'preview', userId, period],
    queryFn: ({ signal }) =>
      api<{ report?: unknown }>(
        `/admin/wrap-up/preview?${new URLSearchParams({ year: String(period), userId }).toString()}`,
        { signal },
      ),
  });
  if (preview.isPending)
    return <div aria-hidden="true" className="h-[60dvh] animate-pulse rounded-3xl bg-wash" />;
  const report = preview.data ? fromServerReport(preview.data.report) : null;
  if (preview.isError || !report) {
    return (
      <ErrorNotice
        title="Không tải được bản xem trước"
        error={preview.error}
        onRetry={() => void preview.refetch()}
      />
    );
  }
  const user = (preview.data.report as { user?: { fullName?: unknown } } | undefined)?.user;
  const owner = typeof user?.fullName === 'string' && user.fullName ? user.fullName : 'Người dùng';
  return (
    <>
      <p className="mb-6 text-sm text-ink-3">
        <Link to="/admin/wrap-up" className="font-semibold underline">
          Quản trị · Wrap-Up
        </Link>{' '}
        · Bản xem trước
      </p>
      <Story report={report} owner={owner} source="server" since={null} picker={null} />
    </>
  );
}

function readPeriod(raw: string | null): Period | null {
  if (raw === 'all') return 'all';
  const year = Number(raw);
  return Number.isInteger(year) && year >= 2000 && year <= 9999 ? year : null;
}

export default function WrapUpPage() {
  const [params] = useSearchParams();
  const requested = readPeriod(params.get('year'));
  const previewOf = params.get('user');
  const isAdmin = useAccount((state) => state.user?.role === 'admin');
  return (
    <Page title="Wrap-Up">
      {previewOf && isAdmin ? (
        <PreviewWrapUp userId={previewOf} period={requested ?? new Date().getFullYear()} />
      ) : (
        // A link to another year (from a notice) starts over at that year.
        <OwnWrapUp key={String(requested)} requested={requested} />
      )}
    </Page>
  );
}
