import { useQuery } from '@tanstack/react-query';
import { Play, Shuffle } from 'lucide-react';
import { useState } from 'react';
import { Navigate, useParams } from 'react-router';
import { usePageArt } from '@/design/ambient';
import { Artwork } from '@/design/Artwork';
import { EmptyState, ErrorNotice, Page, RowSkeletons } from '@/design/Page';
import { Glass } from '@/glass';
import { fetchArtist, resolveArtist } from '@/lib/api';
import { shuffleUpcoming } from '@/player/queue';
import { usePlayer } from '@/player/store';
import { ArtistChip } from '@/tracks/ArtistChip';
import { TrackRow } from '@/tracks/TrackRow';

const INITIAL_SONGS = 10;

/** `/artist/name/:name` — tracks only carry an artist's name, so look the id up first. */
export function ArtistByName() {
  const { name = '' } = useParams();
  const lookup = useQuery({
    queryKey: ['artist-resolve', name],
    queryFn: ({ signal }) => resolveArtist(name, signal),
    enabled: name.length > 0,
  });

  if (lookup.data?.artist) return <Navigate to={`/artist/${lookup.data.artist.id}`} replace />;
  return (
    <Page>
      {lookup.isPending && <RowSkeletons />}
      {lookup.isError && (
        <ErrorNotice
          title="Không tìm được nghệ sĩ."
          error={lookup.error}
          onRetry={() => void lookup.refetch()}
        />
      )}
      {lookup.data && !lookup.data.artist && (
        <EmptyState
          title={`Chưa có trang cho “${name}”`}
          hint="Thử tìm tên nghệ sĩ trong mục Tìm kiếm."
        />
      )}
    </Page>
  );
}

export default function ArtistPage() {
  const { id = '' } = useParams();
  const [showAll, setShowAll] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const play = usePlayer((state) => state.play);
  const artist = useQuery({
    queryKey: ['artist', id],
    queryFn: ({ signal }) => fetchArtist(id, signal),
    enabled: id.length > 0,
  });
  usePageArt(artist.data?.thumbnail ?? null);

  if (artist.isPending) {
    return (
      <Page>
        <RowSkeletons />
      </Page>
    );
  }
  if (artist.isError) {
    return (
      <Page>
        <ErrorNotice
          title="Không tải được trang nghệ sĩ."
          error={artist.error}
          onRetry={() => void artist.refetch()}
        />
      </Page>
    );
  }

  const { name, description, subscribers, thumbnail, songs, relatedArtists } = artist.data;
  const visible = showAll ? songs : songs.slice(0, INITIAL_SONGS);
  const [first] = songs;

  return (
    <Page title={name}>
      {/* Wide screens: who the artist is stays on the left; the music fills the rest. */}
      <div className="xl:grid xl:grid-cols-[minmax(0,22rem)_minmax(0,1fr)] xl:gap-x-14 2xl:grid-cols-[minmax(0,26rem)_minmax(0,1fr)]">
        <div className="xl:sticky xl:top-24 xl:self-start">
          <header className="grid items-end gap-6 sm:grid-cols-[minmax(0,13rem)_1fr] sm:gap-10 xl:grid-cols-1 xl:items-start xl:gap-6">
            <Artwork
              url={thumbnail}
              size="lg"
              className="w-40 rounded-full shadow-[0_30px_80px_-30px_rgb(0_0_0/0.8)] sm:w-full xl:w-56"
            />
            <div className="min-w-0">
              <p className="text-sm font-medium text-ink-2">
                Nghệ sĩ{subscribers && ` · ${subscribers}`}
              </p>
              <h1 className="font-display mt-1 text-[clamp(2.5rem,7vw,5rem)] font-extrabold leading-[0.95] text-balance xl:text-[clamp(2.5rem,3.6vw,4.5rem)] [overflow-wrap:anywhere]">
                {name}
              </h1>
              {first && (
                <div className="mt-6 flex flex-wrap gap-3">
                  <Glass
                    as="button"
                    type="button"
                    variant="tinted"
                    onClick={() => play(first, songs)}
                    optics={{ bezel: 12, refraction: 16 }}
                    className="inline-flex items-center gap-2 rounded-full px-6 py-3 font-semibold text-on-accent transition-transform duration-150 active:scale-95"
                  >
                    <Play aria-hidden="true" className="size-4" fill="currentColor" />
                    Phát
                  </Glass>
                  <button
                    type="button"
                    onClick={() => {
                      const shuffled = shuffleUpcoming(songs, null);
                      const [lead] = shuffled;
                      if (lead) play(lead, shuffled);
                    }}
                    className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong active:scale-95"
                  >
                    <Shuffle aria-hidden="true" className="size-4" />
                    Trộn bài
                  </button>
                </div>
              )}
            </div>
          </header>
          {description && (
            <section className="mt-10">
              <h2 className="font-display text-2xl font-bold">Giới thiệu</h2>
              <p
                className={`mt-3 whitespace-pre-line text-ink-2 ${expanded ? '' : 'line-clamp-4'}`}
              >
                {description}
              </p>
              <button
                type="button"
                onClick={() => setExpanded((value) => !value)}
                aria-expanded={expanded}
                className="mt-2 text-sm font-semibold text-ink hover:underline"
              >
                {expanded ? 'Thu gọn' : 'Đọc thêm'}
              </button>
            </section>
          )}
        </div>

        <div className="min-w-0">
          {songs.length === 0 ? (
            <EmptyState
              title="Chưa có bài hát"
              hint="Nghệ sĩ này chưa có bài nào trong danh mục."
            />
          ) : (
            <section className="mt-12 xl:mt-0">
              <h2 className="font-display text-2xl font-bold">Bài hát nổi bật</h2>
              <ol className="track-grid mt-3">
                {visible.map((track, index) => (
                  <TrackRow
                    key={track.id}
                    track={track}
                    list={songs}
                    index={index}
                    lead={index + 1}
                  />
                ))}
              </ol>
              {songs.length > INITIAL_SONGS && (
                <button
                  type="button"
                  onClick={() => setShowAll((value) => !value)}
                  aria-expanded={showAll}
                  className="mt-4 rounded-full bg-wash px-5 py-2.5 text-sm font-semibold transition-colors hover:bg-wash-strong"
                >
                  {showAll ? 'Thu gọn' : `Xem tất cả ${songs.length} bài`}
                </button>
              )}
            </section>
          )}

          {relatedArtists.length > 0 && (
            <section className="mt-12">
              <h2 className="font-display text-2xl font-bold">Nghệ sĩ liên quan</h2>
              <ul className="scrollbar-none -mx-(--gutter) mt-2 flex snap-x gap-4 overflow-x-auto px-(--gutter) py-2 xl:mx-0 xl:flex-wrap xl:overflow-visible xl:px-0">
                {relatedArtists.map((related) => (
                  <ArtistChip key={related.id} artist={related} />
                ))}
              </ul>
            </section>
          )}
        </div>
      </div>
    </Page>
  );
}
