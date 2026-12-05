import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { ArrowRight, Gift, RefreshCw } from 'lucide-react';
import { useMemo, useState } from 'react';
import { Link } from 'react-router';
import { usePageArt } from '@/design/ambient';
import { useAccount } from '@/account/store';
import { displayName } from '@/account/model';
import { ErrorNotice, Page, PageTitle } from '@/design/Page';
import { fetchChart, fetchPersonalized, fetchRecommendations, type ChartRegion } from '@/lib/api';
import { readPlays } from '@/library/playLog';
import { concludeSeason, periodKey, periodRange, type Period } from '@/library/periods';
import { mostPlayed } from '@/library/stats';
import { usePlayStats } from '@/library/statsStore';
import { useLibrary } from '@/library/store';
import { buildTaste, describeTaste } from '@/library/taste';
import { useSnapshot } from '@/lib/useSnapshot';
import { Shelf, TrackCard } from '@/tracks/Shelf';
import { MixShelf, MoodShelf, NewReleasesShelf, WeekSummary } from './HomeExtras';
import { greeting, mixCards } from './mixes';

const RECENT_COUNT = 12;
const SUGGESTION_COUNT = 20;

function ShelfSkeleton() {
  return (
    <div aria-hidden="true" className="mt-12">
      <div className="h-8 w-48 animate-pulse rounded-full bg-wash" />
      <div className="mt-4 flex gap-4 overflow-hidden">
        {Array.from({ length: 6 }, (_, index) => (
          <div
            key={index}
            className="aspect-square w-36 shrink-0 animate-pulse rounded-2xl bg-wash sm:w-44 xl:w-52 2xl:w-60"
          />
        ))}
      </div>
    </div>
  );
}

/**
 * When a Conclude is in season (the year through December and January, last
 * month in the first week of the others): its most played songs, and the way
 * in. A shelf of music like the others, not a banner above them.
 */
function ConcludeShelf({ period }: { period: Period }) {
  const { from, to } = periodRange(period);
  const plays = useQuery({
    queryKey: ['plays', 'period', periodKey(period)],
    queryFn: () => readPlays(from, to - 1),
    staleTime: 0,
  });
  const tracks = mostPlayed(plays.data ?? [], 12);
  if (tracks.length < 3) return null;
  return (
    <Shelf
      title={`${period.level === 'year' ? `Năm ${period.year}` : `Tháng ${period.month}`} của bạn`}
      subtitle="Những bài bạn nghe nhiều nhất"
      action={
        <Link
          to={`/conclude?p=${periodKey(period)}`}
          className="inline-flex shrink-0 items-center gap-1.5 text-sm font-medium text-ink-2 hover:text-ink"
        >
          <Gift aria-hidden="true" className="size-4" />
          Xem Musify Conclude
        </Link>
      }
    >
      {tracks.map((track) => (
        <TrackCard key={track.id} track={track} list={tracks} />
      ))}
    </Shelf>
  );
}

/** More charts further down the page; each loads on its own and stays out of the way if it fails. */
const MORE_REGIONS: { region: ChartRegion; title: string }[] = [
  { region: 'global', title: 'Toàn cầu' },
  { region: 'usuk', title: 'US-UK' },
  { region: 'kr', title: 'Hàn Quốc' },
];

function RegionShelf({ region, title }: { region: ChartRegion; title: string }) {
  const chart = useQuery({
    queryKey: ['chart', region],
    queryFn: ({ signal }) => fetchChart(region, 100, signal),
  });
  if (chart.isPending) return <ShelfSkeleton />;
  const tracks = chart.data?.results.slice(0, 20) ?? [];
  if (tracks.length === 0) return null;
  return (
    <Shelf title={title}>
      {tracks.map((track) => (
        <TrackCard key={track.id} track={track} list={tracks} />
      ))}
    </Shelf>
  );
}

/**
 * Music first: what you played, what follows from it, and what is trending.
 * A first-time visitor has no history, so trending leads and nothing is empty.
 */
export default function HomePage() {
  const history = useLibrary((state) => state.history);
  const favorites = useLibrary((state) => state.favorites);
  const stats = usePlayStats((state) => state.stats);
  const user = useAccount((state) => state.user);
  const recent = history.slice(0, RECENT_COUNT).map((entry) => entry.track);
  const seed = recent[0];

  // What the listener likes, from this device's history and favourites.
  // Recency is judged from when the page opened; it need not tick while it is open.
  const [openedAt] = useState(Date.now);
  const [season] = useState(() => concludeSeason(new Date()));
  const liveTaste = useMemo(
    () => buildTaste(history, favorites, openedAt),
    [history, favorites, openedAt],
  );
  // Each refresh asks for a different mix, and of the taste as it is by then.
  // Until then the shelf keeps the taste it opened with: a play changes the
  // taste, and the shelf being remade would lose the listener's place in it.
  const [mix, setMix] = useState(0);
  const taste = useSnapshot(liveTaste, String(mix));
  const personal = useQuery({
    queryKey: ['personal', taste?.signature, mix],
    queryFn: ({ signal }) =>
      fetchPersonalized(
        {
          seeds: taste?.seeds ?? [],
          artists: taste?.artists ?? [],
          genres: taste?.genres ?? [],
          exclude: taste?.exclude ?? [],
          limit: SUGGESTION_COUNT,
          shuffleSeed: mix,
        },
        signal,
      ),
    enabled: taste !== null,
    staleTime: 10 * 60 * 1000,
    placeholderData: keepPreviousData,
  });
  const personalTracks = personal.data?.results ?? [];

  const trending = useQuery({
    queryKey: ['chart', 'vn'],
    queryFn: ({ signal }) => fetchChart('vn', 100, signal),
  });
  const forYou = useQuery({
    queryKey: ['recommendations', seed?.id],
    queryFn: ({ signal }) => fetchRecommendations(seed?.id ?? '', 20, signal),
    enabled: seed !== undefined,
  });

  const mixes = useMemo(() => {
    const seeds = taste
      ? history.map((entry) => entry.track).filter((track) => taste.seeds.includes(track.id))
      : [];
    return mixCards(favorites, stats, seeds, openedAt);
  }, [favorites, stats, history, taste, openedAt]);
  const hello = greeting(new Date(openedAt));

  const top = trending.data?.results.slice(0, 20) ?? [];
  const suggestions = forYou.data?.results ?? [];
  usePageArt(seed?.thumbnail ?? top[0]?.thumbnail ?? null);

  return (
    <Page title="Trang chủ">
      <PageTitle eyebrow={seed ? 'Nghe tiếp' : undefined}>
        {user
          ? `${hello}, ${displayName(user).split(' ').at(-1) ?? ''}`
          : seed
            ? hello
            : 'Đang thịnh hành'}
      </PageTitle>
      <WeekSummary />

      {recent.length > 0 && (
        <Shelf
          title="Vừa nghe"
          action={
            <Link
              to="/library?tab=history"
              className="text-sm font-medium text-ink-2 hover:text-ink"
            >
              Lịch sử
            </Link>
          }
        >
          {recent.map((track) => (
            <TrackCard key={track.id} track={track} list={recent} />
          ))}
        </Shelf>
      )}

      {season !== null && <ConcludeShelf period={season} />}

      <MixShelf mixes={mixes} />

      {taste && personal.isPending && <ShelfSkeleton />}
      {personalTracks.length > 0 && taste && (
        <Shelf
          title="Gợi ý cho bạn"
          subtitle={`Dựa trên ${describeTaste(taste)}`}
          action={
            <button
              type="button"
              onClick={() => setMix((current) => current + 1)}
              disabled={personal.isFetching}
              className="inline-flex shrink-0 items-center gap-1.5 text-sm font-medium text-ink-2 hover:text-ink disabled:opacity-50"
            >
              <RefreshCw
                aria-hidden="true"
                className={`size-4 ${personal.isFetching ? 'animate-spin' : ''}`}
              />
              Làm mới
            </button>
          }
        >
          {personalTracks.map((track) => (
            <TrackCard key={track.id} track={track} list={personalTracks} />
          ))}
        </Shelf>
      )}

      {seed && forYou.isPending && <ShelfSkeleton />}
      {suggestions.length > 0 && seed && (
        <Shelf title={`Vì bạn đã nghe ${seed.title}`}>
          {suggestions.map((track) => (
            <TrackCard key={track.id} track={track} list={suggestions} />
          ))}
        </Shelf>
      )}

      <MoodShelf />

      {trending.isPending && <ShelfSkeleton />}
      {trending.isError && (
        <ErrorNotice
          title="Không tải được bảng xếp hạng."
          error={trending.error}
          onRetry={() => void trending.refetch()}
        />
      )}
      {top.length > 0 && (
        <Shelf
          title={seed ? 'Đang thịnh hành ở Việt Nam' : 'Top Việt Nam hôm nay'}
          action={
            <Link
              to="/charts"
              className="inline-flex items-center gap-1 text-sm font-medium text-ink-2 hover:text-ink"
            >
              Bảng xếp hạng
              <ArrowRight aria-hidden="true" className="size-4" />
            </Link>
          }
        >
          {top.map((track) => (
            <TrackCard key={track.id} track={track} list={top} />
          ))}
        </Shelf>
      )}

      <NewReleasesShelf />

      {MORE_REGIONS.map((item) => (
        <RegionShelf key={item.region} {...item} />
      ))}
    </Page>
  );
}
