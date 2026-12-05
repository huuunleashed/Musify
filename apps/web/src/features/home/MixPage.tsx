import { useQuery } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import { useParams } from 'react-router';
import { EmptyState, ErrorNotice, Page, RowSkeletons } from '@/design/Page';
import { fetchPersonalized, fetchRecommendations, type Track } from '@/lib/api';
import { usePlayStats } from '@/library/statsStore';
import { useLibrary } from '@/library/store';
import { buildTaste } from '@/library/taste';
import { useSnapshot } from '@/lib/useSnapshot';
import { CollectionView } from '@/tracks/CollectionView';
import { keepMix, keptMix } from './mixMemory';
import { mixCards } from './mixes';

const MIX_LENGTH = 40;
const DAY = 24 * 60 * 60 * 1000;

const unique = (tracks: readonly Track[]) => {
  const seen = new Set<string>();
  return tracks.filter((track) => !seen.has(track.id) && seen.add(track.id));
};

/**
 * A mix Musify made: some are the listener's own tracks, some ask the server
 * for more. A mix is made once a day and then kept: it is built from what the
 * listener plays, and playing from it must not remake it under them.
 */
export default function MixPage() {
  const { id = '' } = useParams();
  const history = useLibrary((state) => state.history);
  const favorites = useLibrary((state) => state.favorites);
  const stats = usePlayStats((state) => state.stats);
  const [now] = useState(Date.now);
  const day = Math.floor(now / DAY);
  const taste = useMemo(() => buildTaste(history, favorites, now), [history, favorites, now]);
  const seeds = useMemo(
    () =>
      taste
        ? history.map((entry) => entry.track).filter((track) => taste.seeds.includes(track.id))
        : [],
    [history, taste],
  );
  const live = useMemo(
    () => mixCards(favorites, stats, seeds, now).find((item) => item.id === id) ?? null,
    [favorites, stats, seeds, now, id],
  );
  // Plays change the counts the local mixes are made from, and could even drop
  // an artist from the top two: the page keeps the mix it opened with.
  const card = useSnapshot(live, id);

  const make = async (signal: AbortSignal): Promise<Track[]> => {
    if (card?.kind === 'discover' && taste) {
      const answer = await fetchPersonalized(
        {
          seeds: taste.seeds,
          artists: taste.artists,
          genres: taste.genres,
          exclude: taste.exclude,
          limit: MIX_LENGTH,
          shuffleSeed: day,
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
  };

  const remote = useQuery({
    // Not the taste: a play changes it, and the mix would be fetched again.
    queryKey: ['mix', id, day],
    queryFn: async ({ signal }): Promise<Track[]> => {
      const kept = keptMix(id, day);
      if (kept) return kept;
      const made = await make(signal);
      keepMix(id, day, made);
      return made;
    },
    enabled: card !== null && (card.kind === 'discover' || card.kind === 'artist'),
    staleTime: Infinity,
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
