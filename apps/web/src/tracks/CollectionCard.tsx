import { ListMusic } from 'lucide-react';
import { Link } from 'react-router';
import { Artwork } from '@/design/Artwork';
import type { Collection } from '@/lib/api';

export function collectionPath(collection: Pick<Collection, 'kind' | 'id'>): string {
  return `/${collection.kind}/${encodeURIComponent(collection.id)}`;
}

/** "Album · 2024", "Danh sách phát · 50 bài": what kind of thing it is, in one line. */
export function collectionLine(collection: Collection): string {
  const parts = [collection.kind === 'album' ? 'Album' : 'Danh sách phát'];
  if (collection.year) parts.push(String(collection.year));
  if (collection.trackCount) parts.push(`${collection.trackCount} bài`);
  if (collection.subtitle) parts.push(collection.subtitle);
  return parts.join(' · ');
}

/** A playlist or album on a shelf or in a grid. Opens its page. */
export function CollectionCard({
  collection,
  wide = false,
}: {
  collection: Collection;
  wide?: boolean;
}) {
  return (
    <li className={wide ? 'min-w-0' : 'w-36 shrink-0 snap-start sm:w-44 xl:w-52 2xl:w-60'}>
      <Link to={collectionPath(collection)} className="group block">
        <span className="relative block">
          <Artwork
            url={collection.thumbnail}
            size="lg"
            className="rounded-2xl transition-transform duration-300 ease-(--ease-out-soft) group-hover:scale-[1.03] group-active:scale-[0.98]"
          />
          <span
            aria-hidden="true"
            className="absolute bottom-2 right-2 grid size-9 place-items-center rounded-full bg-ink/80 text-on-ink opacity-0 transition-opacity duration-200 group-hover:opacity-100 group-focus-visible:opacity-100"
          >
            <ListMusic className="size-4" />
          </span>
        </span>
        <span className="mt-2 block truncate text-sm font-medium">{collection.name}</span>
        <span className="block truncate text-xs text-ink-2">{collectionLine(collection)}</span>
      </Link>
    </li>
  );
}
