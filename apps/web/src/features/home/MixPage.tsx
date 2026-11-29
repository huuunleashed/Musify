import { useQuery } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import { useParams } from 'react-router';
import { EmptyState, ErrorNotice, Page, RowSkeletons } from '@/design/Page';
import { fetchPersonalized, fetchRecommendations, type Track } from '@/lib/api';
import { usePlayStats } from '@/library/statsStore';
import { useLibrary } from '@/library/store';
import { buildTaste } from '@/library/taste';
import { CollectionView } from '@/tracks/CollectionView';
import { mixCards } from './mixes';

const MIX_LENGTH = 40;
const DAY = 24 * 60 * 60 * 1000;

const unique = (tracks: readonly Track[]) => {
  const seen = new Set<string>();
  return tracks.filter((track) => !seen.has(track.id) && seen.add(track.id));
};

/** A mix Musify made: some are the listener's own tracks, some ask the server for more. */
export default function MixPage() {
  const { id = '' } = useParams();
  const history = useLibrary((state) => state.history);
  const favorites = useLibrary((state) => state.favorites);
  const stats = usePlayStats((state) => state.stats);
  const [now] = useState(Date.now);
  const taste = useMemo(() => buildTaste(history, favorites, now), [history, favorites, now]);
  const seeds = useMemo(
    () =>
      taste
        ? history.map((entry) => entry.track).filter((track) => taste.seeds.includes(track.id))
        : [],
    [history, taste],
  );
  const card = useMemo(
    () => mixCards(favorites, stats, seeds, now).find((item) => item.id === id) ?? null,
    [favorites, stats, seeds, now, id],
  );

  const remote = useQuery({
    queryKey: ['mix', id, taste?.signature, Math.floor(now / DAY)],
    queryFn: async ({ signal }): Promise<Track[]> => {
      if (card?.kind === 'discover' && taste) {
        const answer = await fetchPersonalized(
          {
            seeds: taste.seeds,
            artists: taste.artists,
            genres: taste.genres,
            exclude: taste.exclude,
            limit: MIX_LENGTH,
            shuffleSeed: Math.floor(now / DAY),
          },
          signal,
        );
        return answer.results;
      }
      if (card?.kind === 'artist' && card.tracks[0]) {
        const radio = await fetchRecommendations(card.tracks[0].id, MIX_LENGTH, signal);
        // The artist's own favourites lead, then the radio, mixed in.
        return unique([...card.tracks.slice(0, 8), ...radio.results]);
      }
      return card?.tracks ?? [];
    },
    enabled: card !== null && (card.kind === 'discover' || card.kind === 'artist'),
    staleTime: 60 * 60 * 1000,
  });

  if (!card) {
    return (
      <Page title="Mix">
        <EmptyState
          title="Mix này chưa có"
          hint="Mix được tạo từ những gì bạn nghe. Nghe thêm một chút rồi quay lại nhé."
        />
      </Page>
    );
  }

  const fetched = card.kind === 'discover' || card.kind === 'artist';
  const tracks = fetched ? (remote.data ?? []) : card.tracks;

  return (
    <Page title={card.title}>
      {fetched && remote.isPending && <RowSkeletons />}
      {fetched && remote.isError && (
        <ErrorNotice
          title="Không tạo được mix lúc này."
          error={remote.error}
          onRetry={() => void remote.refetch()}
        />
      )}
      {(!fetched || remote.data) && (
        <CollectionView
          eyebrow="Mix dành cho bạn"
          title={card.title}
          byline={card.subtitle}
          tracks={tracks}
        />
      )}
    </Page>
  );
}
