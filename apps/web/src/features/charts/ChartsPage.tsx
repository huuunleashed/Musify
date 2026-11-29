import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { Play, RotateCw, Search, Shuffle } from 'lucide-react';
import { motion } from 'motion/react';
import { useState } from 'react';
import { usePageArt } from '@/design/ambient';
import { Artwork } from '@/design/Artwork';
import { ErrorNotice, Page, PageTitle, RowSkeletons } from '@/design/Page';
import { Glass } from '@/glass';
import { CHART_REGIONS, fetchChart, type ChartRegion, type Track } from '@/lib/api';
import { matchesText } from '@/lib/format';
import { shuffleUpcoming } from '@/player/queue';
import { usePlayer } from '@/player/store';
import { FavoriteButton, TrackRow } from '@/tracks/TrackRow';
import { ChartsByCountry } from './ChartsByCountry';

const UPDATED_FORMAT = new Intl.DateTimeFormat('vi-VN', {
  hour: '2-digit',
  minute: '2-digit',
  day: '2-digit',
  month: '2-digit',
});

const SIZES = [
  { limit: 30, label: 'Top 30' },
  { limit: 50, label: 'Top 50' },
  { limit: 100, label: 'Top 100' },
] as const;

function RegionSwitch({
  value,
  onChange,
}: {
  value: ChartRegion;
  onChange: (region: ChartRegion) => void;
}) {
  return (
    // The glass stays put and a layer inside it scrolls: on a glass element that
    // scrolls itself, the rim light slides away with the buttons (seen on a phone).
    <Glass
      as="nav"
      aria-label="Khu vực"
      optics={{ bezel: 12, refraction: 18 }}
      className="-mx-1 inline-flex max-w-full rounded-full p-1"
    >
      <div className="scrollbar-none flex min-w-0 gap-0.5 overflow-x-auto rounded-full">
        {CHART_REGIONS.map((region) => {
          const active = region.id === value;
          return (
            <button
              key={region.id}
              type="button"
              onClick={() => onChange(region.id)}
              aria-pressed={active}
              className={`relative shrink-0 rounded-full px-4 py-2 text-sm font-medium transition-colors ${
                active ? 'text-on-ink' : 'text-ink-2 hover:text-ink'
              }`}
            >
              {active && (
                <motion.span
                  layoutId="region-active"
                  className="absolute inset-0 -z-10 rounded-full bg-ink"
                  transition={{ type: 'spring', stiffness: 420, damping: 34 }}
                />
              )}
              {region.label}
            </button>
          );
        })}
      </div>
    </Glass>
  );
}

function LeadTrack({ track, tracks }: { track: Track; tracks: Track[] }) {
  const play = usePlayer((state) => state.play);
  return (
    <section
      aria-label="Dẫn đầu bảng xếp hạng"
      className="mt-10 grid items-end gap-6 sm:grid-cols-[minmax(0,17rem)_1fr] sm:gap-10 xl:grid-cols-1 xl:items-start xl:gap-6"
    >
      <Artwork
        url={track.thumbnail}
        size="lg"
        // A phone shows the leader across the column, like the wide sidebar does.
        className="w-full rounded-3xl shadow-[0_30px_80px_-30px_rgb(0_0_0/0.8)] sm:max-w-72 xl:max-w-none"
      />
      <div className="min-w-0 pb-1">
        <p className="font-display text-7xl font-extrabold leading-none text-accent">1</p>
        <h2 className="font-display mt-3 text-4xl font-bold leading-[1.05] text-balance sm:text-5xl">
          {track.title}
        </h2>
        <p className="mt-3 text-lg text-ink-2">{track.artist}</p>
        <div className="mt-6 flex flex-wrap items-center gap-3">
          <Glass
            as="button"
            type="button"
            variant="tinted"
            onClick={() => play(track, tracks)}
            optics={{ bezel: 12, refraction: 16 }}
            className="inline-flex items-center gap-2 rounded-full px-6 py-3 font-semibold text-on-accent transition-transform duration-150 active:scale-95"
          >
            <Play aria-hidden="true" className="size-4" fill="currentColor" />
            Phát từ đầu bảng
          </Glass>
          <button
            type="button"
            onClick={() => {
              const shuffled = shuffleUpcoming(tracks, null);
              const [first] = shuffled;
              if (first) play(first, shuffled);
            }}
            className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong active:scale-95"
          >
            <Shuffle aria-hidden="true" className="size-4" />
            Trộn bài
          </button>
          <FavoriteButton track={track} />
        </div>
      </div>
    </section>
  );
}

export default function ChartsPage() {
  const [region, setRegion] = useState<ChartRegion>('vn');
  const [limit, setLimit] = useState<number>(SIZES[1].limit);
  const [filter, setFilter] = useState('');
  // Always ask for 100 and slice locally, so each region is one request and one cache entry.
  const chart = useQuery({
    queryKey: ['chart', region],
    queryFn: ({ signal }) => fetchChart(region, 100, signal),
    placeholderData: keepPreviousData,
  });

  const tracks = (chart.data?.results ?? []).slice(0, limit);
  const [lead] = tracks;
  const filtering = filter.trim().length > 0;
  const rows = filtering
    ? tracks.filter((track) => matchesText(`${track.title} ${track.artist}`, filter))
    : tracks.slice(1);
  usePageArt(lead?.thumbnail ?? null);

  return (
    <Page title={chart.data?.meta.title ?? 'Bảng xếp hạng'}>
      <PageTitle
        eyebrow={
          <>
            Bảng xếp hạng
            {chart.data && ` · cập nhật ${UPDATED_FORMAT.format(chart.data.updatedAt)}`}
          </>
        }
      >
        {chart.data?.meta.title ?? 'Top 100'}
      </PageTitle>
      <div className="mt-6">
        <RegionSwitch value={region} onChange={setRegion} />
      </div>

      {chart.isPending && <RowSkeletons />}
      {chart.isError && (
        <ErrorNotice
          title="Không tải được bảng xếp hạng."
          error={chart.error}
          onRetry={() => void chart.refetch()}
        />
      )}

      {lead && (
        // Wide screens: the leader stays in view on the left while the list scrolls beside it.
        <div
          key={chart.data?.region}
          aria-busy={chart.isPlaceholderData}
          className={
            filtering
              ? ''
              : 'xl:grid xl:grid-cols-[minmax(0,20rem)_minmax(0,1fr)] xl:gap-x-14 2xl:grid-cols-[minmax(0,24rem)_minmax(0,1fr)]'
          }
        >
          {!filtering && (
            <div className="xl:sticky xl:top-24 xl:self-start">
              <LeadTrack track={lead} tracks={tracks} />
            </div>
          )}

          <div className="min-w-0">
            <div className="mt-10 flex flex-wrap items-center gap-3">
              <div
                role="group"
                aria-label="Số bài hiển thị"
                className="inline-flex gap-1 rounded-full bg-wash p-1"
              >
                {SIZES.map((size) => (
                  <button
                    key={size.limit}
                    type="button"
                    onClick={() => setLimit(size.limit)}
                    aria-pressed={limit === size.limit}
                    className={`rounded-full px-3.5 py-1.5 text-sm font-medium transition-colors ${
                      limit === size.limit ? 'bg-ink text-on-ink' : 'text-ink-2 hover:text-ink'
                    }`}
                  >
                    {size.label}
                  </button>
                ))}
              </div>
              <label className="flex h-10 min-w-0 flex-1 items-center gap-2 rounded-full bg-wash px-4">
                <Search aria-hidden="true" className="size-4 shrink-0 text-ink-3" />
                <input
                  type="search"
                  value={filter}
                  onChange={(event) => setFilter(event.target.value)}
                  placeholder="Lọc trong bảng"
                  aria-label="Lọc bài hát trong bảng xếp hạng"
                  className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-ink-3"
                />
              </label>
              <button
                type="button"
                onClick={() => void chart.refetch()}
                disabled={chart.isFetching}
                aria-label="Tải lại bảng xếp hạng"
                className="grid size-10 place-items-center rounded-full bg-wash text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink disabled:opacity-60"
              >
                <RotateCw
                  aria-hidden="true"
                  className={`size-4 ${chart.isFetching ? 'animate-spin' : ''}`}
                />
              </button>
            </div>

            {rows.length === 0 ? (
              <p className="mt-8 text-ink-2">Không có bài nào khớp “{filter.trim()}”.</p>
            ) : (
              // Dim only the list while the next region loads: fading an ancestor of the
              // glass play button would cut it off from its backdrop.
              <ol
                className={`track-grid mt-4 transition-opacity ${
                  chart.isPlaceholderData ? 'opacity-50' : ''
                }`}
              >
                {rows.map((track, index) => (
                  <TrackRow
                    key={track.id}
                    track={track}
                    list={tracks}
                    index={index}
                    lead={track.rank}
                  />
                ))}
              </ol>
            )}
          </div>
        </div>
      )}

      <ChartsByCountry />
    </Page>
  );
}
