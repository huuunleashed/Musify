import { useQuery } from '@tanstack/react-query';
import {
  ArrowDownRight,
  ArrowRight,
  ArrowUpRight,
  Flame,
  Headphones,
  Mic2,
  Music2,
} from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { Link } from 'react-router';
import { Glass } from '@/glass';
import { fetchNewReleases } from '@/lib/api';
import { readPlays } from '@/library/playLog';
import { formatListening } from '@/library/stats';
import { CollectionCard } from '@/tracks/CollectionCard';
import { Mosaic } from '@/tracks/CollectionView';
import { GenreChips } from '@/tracks/GenreChips';
import { Shelf } from '@/tracks/Shelf';
import { weekStats, type MixCard } from './mixes';

const DAY = 24 * 60 * 60 * 1000;

function Stat({
  icon,
  label,
  value,
  detail,
}: {
  icon: ReactNode;
  label: string;
  value: ReactNode;
  detail?: ReactNode;
}) {
  return (
    <Glass variant="regular" className="min-w-0 rounded-3xl p-4 sm:p-5">
      <p className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wide text-ink-2">
        <span aria-hidden="true" className="text-accent">
          {icon}
        </span>
        {label}
      </p>
      <p className="mt-2 truncate font-display text-2xl font-bold sm:text-3xl">{value}</p>
      {detail && <p className="mt-1 truncate text-sm text-ink-2">{detail}</p>}
    </Glass>
  );
}

/** The last seven days in four numbers, from this device's play log. */
export function WeekSummary() {
  const [now] = useState(Date.now);
  const plays = useQuery({
    queryKey: ['plays', 'fortnight', Math.floor(now / (10 * 60 * 1000))],
    queryFn: () => readPlays(now - 60 * DAY, now),
    staleTime: 0,
  });
  if (!plays.data) return null;
  const week = weekStats(plays.data, now);
  if (week.plays === 0) return null;
  const change =
    week.change === null ? null : (
      <span className="inline-flex items-center gap-1">
        {week.change >= 0 ? (
          <ArrowUpRight aria-hidden="true" className="size-4 text-accent" />
        ) : (
          <ArrowDownRight aria-hidden="true" className="size-4" />
        )}
        {Math.round(Math.abs(week.change) * 100)}% so với tuần trước
      </span>
    );

  return (
    <section aria-label="Tuần này của bạn" className="mt-8">
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Stat
          icon={<Headphones className="size-4" />}
          label="7 ngày qua"
          value={formatListening(week.seconds)}
          detail={change ?? `${week.plays} lượt nghe`}
        />
        <Stat
          icon={<Music2 className="size-4" />}
          label="Bài nghe nhiều nhất"
          value={week.topTrack?.title ?? '—'}
          detail={week.topTrack?.artist}
        />
        <Stat
          icon={<Mic2 className="size-4" />}
          label="Nghệ sĩ của tuần"
          value={week.topArtist ?? '—'}
          detail={`${week.plays} lượt nghe trong tuần`}
        />
        <Stat
          icon={<Flame className="size-4" />}
          label="Chuỗi ngày nghe"
          value={`${week.streak} ngày`}
          detail={week.streak >= 3 ? 'Giữ lửa nhé!' : 'Nghe mỗi ngày để nối dài'}
        />
      </div>
    </section>
  );
}

function MixTile({ mix }: { mix: MixCard }) {
  return (
    <li className="w-36 shrink-0 snap-start sm:w-44 xl:w-52 2xl:w-60">
      <Link to={`/mix/${mix.id}`} className="group block">
        <span className="relative block overflow-hidden rounded-2xl transition-transform duration-300 ease-(--ease-out-soft) group-hover:scale-[1.03] group-active:scale-[0.98]">
          <Mosaic tracks={mix.tracks} />
          <span
            aria-hidden="true"
            className="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/75 to-transparent px-3 pb-2.5 pt-8 font-display text-lg font-bold leading-tight text-white"
          >
            {mix.title}
          </span>
        </span>
        <span className="mt-2 block truncate text-xs text-ink-2">{mix.subtitle}</span>
      </Link>
    </li>
  );
}

export function MixShelf({ mixes }: { mixes: MixCard[] }) {
  if (mixes.length === 0) return null;
  return (
    <Shelf title="Mix dành cho bạn" subtitle="Musify tạo từ những gì bạn nghe, làm mới mỗi ngày">
      {mixes.map((mix) => (
        <MixTile key={mix.id} mix={mix} />
      ))}
    </Shelf>
  );
}

export function MoodShelf() {
  return (
    <section className="mt-12">
      <div className="flex items-baseline justify-between gap-4">
        <h2 className="font-display text-2xl font-bold sm:text-3xl">Tâm trạng hôm nay?</h2>
        <Link
          to="/search"
          className="inline-flex shrink-0 items-center gap-1 text-sm font-medium text-ink-2 hover:text-ink"
        >
          Tất cả thể loại
          <ArrowRight aria-hidden="true" className="size-4" />
        </Link>
      </div>
      <GenreChips limit={12} showGenres={false} />
    </section>
  );
}

export function NewReleasesShelf() {
  const releases = useQuery({
    queryKey: ['browse', 'new'],
    queryFn: ({ signal }) => fetchNewReleases(signal),
    staleTime: 3 * 60 * 60 * 1000,
  });
  const albums = releases.data?.albums.slice(0, 20) ?? [];
  if (albums.length === 0) return null;
  return (
    <Shelf title="Mới phát hành" subtitle="Album và đĩa đơn vừa ra mắt">
      {albums.map((album) => (
        <CollectionCard key={album.id} collection={album} />
      ))}
    </Shelf>
  );
}
