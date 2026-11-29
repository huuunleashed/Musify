import { useQuery } from '@tanstack/react-query';
import { ArrowUpRight } from 'lucide-react';
import type { CSSProperties } from 'react';
import { Link } from 'react-router';
import { Glass } from '@/glass';
import { fetchGenres, type GenreChip } from '@/lib/api';

const GRID = 'mt-3 grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-6';

/**
 * A mood or genre as a pane of glass with its colour lit behind it: the glass
 * bends the light at its rim, and on hover the light swells and slides across.
 */
function Chip({ genre }: { genre: GenreChip }) {
  return (
    <li className="genre-tile relative" style={{ '--genre': genre.color } as CSSProperties}>
      <span aria-hidden="true" className="genre-light" />
      <Link
        to={`/genre/${encodeURIComponent(genre.id)}`}
        className="relative block rounded-[1.375rem] transition-transform duration-300 ease-(--ease-out-soft) hover:-translate-y-0.5 active:scale-[0.97]"
      >
        <Glass
          optics={{ bezel: 16, refraction: 28, dispersion: 0 }}
          className="flex h-[4.5rem] items-end justify-between gap-2 rounded-[1.375rem] px-4 pb-3"
        >
          <span className="truncate font-semibold">{genre.name}</span>
          <ArrowUpRight
            aria-hidden="true"
            className="genre-arrow mb-0.5 size-4 shrink-0 text-ink-2"
          />
        </Glass>
      </Link>
    </li>
  );
}

function Tiles({ title, genres }: { title: string; genres: GenreChip[] }) {
  if (genres.length === 0) return null;
  return (
    <section className="mt-8">
      <h3 className="text-sm font-semibold text-ink-2">{title}</h3>
      <ul className={GRID}>
        {genres.map((genre) => (
          <Chip key={genre.id} genre={genre} />
        ))}
      </ul>
    </section>
  );
}

/** YouTube Music's moods and genres, as tiles that open each one's playlists. */
export function GenreChips({ limit, showGenres = true }: { limit?: number; showGenres?: boolean }) {
  const genres = useQuery({
    queryKey: ['browse', 'genres'],
    queryFn: ({ signal }) => fetchGenres(signal),
    staleTime: 6 * 60 * 60 * 1000,
  });
  if (genres.isPending) {
    return (
      <div aria-hidden="true" className={`${GRID} mt-8`}>
        {Array.from({ length: 6 }, (_, index) => (
          <div key={index} className="h-[4.5rem] animate-pulse rounded-[1.375rem] bg-wash" />
        ))}
      </div>
    );
  }
  if (!genres.data) return null;
  return (
    <>
      <Tiles title="Tâm trạng" genres={genres.data.moods.slice(0, limit)} />
      {showGenres && <Tiles title="Thể loại" genres={genres.data.genres.slice(0, limit)} />}
    </>
  );
}
