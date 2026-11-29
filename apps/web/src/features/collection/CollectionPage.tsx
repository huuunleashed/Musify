import { useQuery } from '@tanstack/react-query';
import { useParams } from 'react-router';
import { ErrorNotice, Page, RowSkeletons } from '@/design/Page';
import { fetchCollection, fetchGenre, type Collection } from '@/lib/api';
import { CollectionCard } from '@/tracks/CollectionCard';
import { CollectionView } from '@/tracks/CollectionView';
import { Shelf } from '@/tracks/Shelf';

function Loading() {
  return (
    <div aria-hidden="true">
      <div className="grid items-end gap-6 sm:grid-cols-[15rem_minmax(0,1fr)]">
        <div className="mx-auto aspect-square w-56 animate-pulse rounded-[1.75rem] bg-wash sm:w-full" />
        <div className="space-y-3">
          <div className="h-4 w-24 animate-pulse rounded-full bg-wash" />
          <div className="h-12 w-3/4 animate-pulse rounded-full bg-wash" />
          <div className="h-5 w-40 animate-pulse rounded-full bg-wash" />
        </div>
      </div>
      <div className="mt-10">
        <RowSkeletons />
      </div>
    </div>
  );
}

/** A YouTube Music playlist or album, opened. */
export default function CollectionPage({ kind }: { kind: Collection['kind'] }) {
  const { id = '' } = useParams();
  const page = useQuery({
    queryKey: ['collection', kind, id],
    queryFn: ({ signal }) => fetchCollection(kind, id, signal),
    staleTime: 30 * 60 * 1000,
  });
  const label = kind === 'album' ? 'Album' : 'Danh sách phát';

  return (
    <Page title={page.data?.name ?? label}>
      {page.isPending && <Loading />}
      {page.isError && (
        <ErrorNotice
          title={`Không mở được ${label.toLowerCase()} này.`}
          error={page.error}
          onRetry={() => void page.refetch()}
        />
      )}
      {page.data && (
        <CollectionView
          eyebrow={page.data.year ? `${label} · ${page.data.year}` : label}
          title={page.data.name}
          byline={page.data.subtitle}
          description={page.data.description}
          art={page.data.thumbnail}
          tracks={page.data.tracks}
          numbered={kind === 'album'}
        >
          {page.data.related.length > 0 && (
            <Shelf title={kind === 'album' ? 'Phiên bản khác' : 'Bạn cũng có thể thích'}>
              {page.data.related.map((collection) => (
                <CollectionCard key={collection.id} collection={collection} />
              ))}
            </Shelf>
          )}
        </CollectionView>
      )}
    </Page>
  );
}

/** A mood or genre: YouTube Music's playlists for it, in its own sections. */
export function GenrePage() {
  const { id = '' } = useParams();
  const genre = useQuery({
    queryKey: ['browse', 'genre', id],
    queryFn: ({ signal }) => fetchGenre(id, signal),
    staleTime: 6 * 60 * 60 * 1000,
  });

  return (
    <Page title={genre.data?.name ?? 'Thể loại'}>
      {genre.isPending && <RowSkeletons count={4} />}
      {genre.isError && (
        <ErrorNotice
          title="Không mở được thể loại này."
          error={genre.error}
          onRetry={() => void genre.refetch()}
        />
      )}
      {genre.data && (
        <>
          <p className="text-sm font-semibold uppercase tracking-wide text-ink-2">Khám phá</p>
          <h1 className="mt-1 font-display text-5xl font-bold">{genre.data.name}</h1>
          {genre.data.sections.map((section) => (
            <Shelf key={section.title} title={section.title}>
              {section.items.map((collection) => (
                <CollectionCard key={collection.id} collection={collection} />
              ))}
            </Shelf>
          ))}
        </>
      )}
    </Page>
  );
}
