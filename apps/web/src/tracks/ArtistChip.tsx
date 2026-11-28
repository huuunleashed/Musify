import { Link } from 'react-router';
import { Artwork } from '@/design/Artwork';
import type { ArtistSummary } from '@/lib/api';

/** An artist as a round portrait on a sideways-scrolling row. */
export function ArtistChip({ artist }: { artist: ArtistSummary }) {
  return (
    <li className="w-28 shrink-0 snap-start sm:w-32 xl:w-40">
      <Link to={`/artist/${artist.id}`} className="group block text-center">
        <Artwork
          url={artist.thumbnail}
          size="lg"
          className="rounded-full transition-transform duration-300 group-hover:scale-[1.04]"
        />
        <span className="mt-2 block truncate text-sm font-medium">{artist.name}</span>
      </Link>
    </li>
  );
}
