import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { ChevronDown } from 'lucide-react';
import { useState } from 'react';
import { ErrorNotice } from '@/design/Page';
import { fetchChartsOverview } from '@/lib/api';
import { ArtistChip } from '@/tracks/ArtistChip';
import { CollectionCard } from '@/tracks/CollectionCard';
import { GenreChips } from '@/tracks/GenreChips';
import { Shelf, TrackCard } from '@/tracks/Shelf';
import { TrackRow } from '@/tracks/TrackRow';

const COUNTRY_NAMES = new Intl.DisplayNames(['vi'], { type: 'region' });
const countryName = (code: string) => {
  try {
    return COUNTRY_NAMES.of(code) ?? code;
  } catch {
    return code;
  }
};

/**
 * YouTube Music's own charts, for any country it has them for: the top songs,
 * what is rising, the top artists, and charts by genre where it offers them.
 */
export function ChartsByCountry() {
  const [country, setCountry] = useState('VN');
  const overview = useQuery({
    queryKey: ['charts', 'overview', country],
    queryFn: ({ signal }) => fetchChartsOverview(country, signal),
    staleTime: 60 * 60 * 1000,
    placeholderData: keepPreviousData,
  });
  const data = overview.data;
  const countries = [...(data?.countries ?? ['VN'])].sort((a, b) =>
    countryName(a).localeCompare(countryName(b), 'vi'),
  );
  const top = data?.top.slice(0, 20) ?? [];

  return (
    <section className="mt-20" aria-busy={overview.isFetching}>
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <p className="text-sm font-medium text-ink-2">YouTube Music</p>
          <h2 className="font-display text-4xl font-bold">Theo quốc gia</h2>
        </div>
        <label className="relative inline-flex items-center">
          <span className="sr-only">Quốc gia</span>
          <select
            value={country}
            onChange={(event) => setCountry(event.target.value)}
            className="h-11 appearance-none rounded-full bg-wash pl-4 pr-10 text-sm font-semibold outline-offset-2 transition-colors hover:bg-wash-strong"
          >
            {countries.map((code) => (
              <option key={code} value={code}>
                {countryName(code)}
              </option>
            ))}
          </select>
          <ChevronDown
            aria-hidden="true"
            className="pointer-events-none absolute right-3.5 size-4 text-ink-2"
          />
        </label>
      </div>

      {overview.isError && !data && (
        <ErrorNotice
          title="Không tải được bảng xếp hạng của YouTube Music."
          error={overview.error}
          onRetry={() => void overview.refetch()}
        />
      )}
      {overview.isPending && (
        <div aria-hidden="true" className="mt-8 h-56 animate-pulse rounded-3xl bg-wash" />
      )}

      {data && (
        <div className={`transition-opacity ${overview.isPlaceholderData ? 'opacity-50' : ''}`}>
          {data.trending.length > 0 && (
            <Shelf
              title="Đang lên"
              subtitle={`Những bài tăng nhanh nhất ở ${countryName(data.country)}`}
            >
              {data.trending.slice(0, 20).map((track) => (
                <TrackCard key={track.id} track={track} list={data.trending} />
              ))}
            </Shelf>
          )}

          {data.artists.length > 0 && (
            <section className="mt-12">
              <h3 className="font-display text-2xl font-bold sm:text-3xl">Nghệ sĩ hàng đầu</h3>
              <ul className="bleed scrollbar-none mt-2 flex snap-x gap-4 overflow-x-auto py-2">
                {data.artists.slice(0, 20).map((artist) => (
                  <ArtistChip key={artist.id} artist={artist} />
                ))}
              </ul>
            </section>
          )}

          {top.length > 0 && (
            <section className="mt-12">
              <h3 className="font-display text-2xl font-bold sm:text-3xl">Top bài hát</h3>
              <ol className="track-grid mt-3">
                {top.map((track, index) => (
                  <TrackRow
                    key={track.id}
                    track={track}
                    list={top}
                    index={index}
                    lead={index + 1}
                  />
                ))}
              </ol>
            </section>
          )}

          {data.playlists.length > 0 && (
            <Shelf title="Bảng xếp hạng theo thể loại">
              {data.playlists.map((collection) => (
                <CollectionCard key={collection.id} collection={collection} />
              ))}
            </Shelf>
          )}
        </div>
      )}

      <section className="mt-16">
        <h2 className="font-display text-3xl font-bold">Khám phá theo thể loại</h2>
        <GenreChips />
      </section>
    </section>
  );
}
