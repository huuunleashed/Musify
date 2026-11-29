import { useEffect, useMemo, useState } from 'react';
import { Gift } from 'lucide-react';
import { Link } from 'react-router';
import {
  formatListening,
  summarize,
  topArtists,
  topTracks,
  type ListeningSummary,
} from '@/library/stats';
import { usePlayStats } from '@/library/statsStore';
import { TrackRow } from '@/tracks/TrackRow';

const TOP_COUNT = 8;
const DAY = new Intl.DateTimeFormat('vi-VN', { day: 'numeric', month: 'long', year: 'numeric' });
const COUNT = new Intl.NumberFormat('vi-VN');

function Totals({ summary }: { summary: ListeningSummary }) {
  const figures: [string, string][] = [
    ['Lượt nghe', COUNT.format(summary.plays)],
    ['Thời gian nghe', formatListening(summary.seconds)],
    ['Bài khác nhau', COUNT.format(summary.tracks)],
    ['Nghệ sĩ', COUNT.format(summary.artists)],
  ];
  return (
    <dl className="mt-6 grid grid-cols-2 gap-x-8 gap-y-6 sm:grid-cols-4">
      {figures.map(([label, value]) => (
        <div key={label}>
          <dd className="font-display tabular text-3xl font-bold leading-tight sm:text-4xl">
            {value}
          </dd>
          <dt className="text-sm text-ink-2">{label}</dt>
        </div>
      ))}
    </dl>
  );
}

/** What this device has heard: totals, and the tracks and artists played most. */
export function Listening({ signedIn }: { signedIn: boolean }) {
  const stats = usePlayStats((state) => state.stats);
  const clear = usePlayStats((state) => state.clear);
  const [confirming, setConfirming] = useState(false);
  const summary = useMemo(() => summarize(stats), [stats]);
  const tracks = useMemo(() => topTracks(stats, TOP_COUNT), [stats]);
  const artists = useMemo(() => topArtists(stats, TOP_COUNT), [stats]);
  const list = tracks.map((stat) => stat.track);
  const most = artists[0]?.plays ?? 1;

  useEffect(() => {
    if (!confirming) return;
    const timer = window.setTimeout(() => setConfirming(false), 4000);
    return () => window.clearTimeout(timer);
  }, [confirming]);

  return (
    <section aria-labelledby="listening-title">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 id="listening-title" className="font-display text-2xl font-bold">
          Thói quen nghe
        </h2>
        <Link
          to="/conclude"
          className="inline-flex min-h-10 items-center gap-2 rounded-full bg-wash px-4 text-sm font-semibold transition-colors hover:bg-wash-strong"
        >
          <Gift aria-hidden="true" className="size-4" />
          Xem Musify Conclude
        </Link>
      </div>
      {summary.plays === 0 ? (
        <p className="mt-3 text-ink-2">
          Chưa có gì để đếm. Một bài được tính là đã nghe khi bạn nghe khoảng nửa phút (hoặc nửa
          bài, với bài ngắn); bấm qua ngay thì không tính.
        </p>
      ) : (
        <>
          <Totals summary={summary} />
          <div className="mt-10 grid gap-x-12 gap-y-10 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
            <div className="min-w-0">
              <h3 className="text-sm font-semibold text-ink-2">Nghe nhiều nhất</h3>
              <ol className="mt-2">
                {tracks.map((stat, index) => (
                  <TrackRow
                    key={stat.track.id}
                    track={stat.track}
                    list={list}
                    index={index}
                    lead={`${stat.count}×`}
                  />
                ))}
              </ol>
            </div>
            <div className="min-w-0">
              <h3 className="text-sm font-semibold text-ink-2">Nghệ sĩ nghe nhiều nhất</h3>
              <ol className="mt-3 space-y-3">
                {artists.map((artist) => (
                  <li key={artist.name}>
                    <div className="flex items-baseline justify-between gap-4">
                      <Link
                        to={`/artist/name/${encodeURIComponent(artist.name)}`}
                        className="min-w-0 truncate font-medium hover:underline"
                      >
                        {artist.name}
                      </Link>
                      <span className="tabular shrink-0 text-sm text-ink-2">
                        {COUNT.format(artist.plays)} lượt
                      </span>
                    </div>
                    <div aria-hidden="true" className="mt-1.5 h-1 rounded-full bg-wash">
                      <div
                        className="h-full origin-left rounded-full bg-ink-2"
                        style={{ transform: `scaleX(${artist.plays / most})` }}
                      />
                    </div>
                  </li>
                ))}
              </ol>
            </div>
          </div>
          <p className="mt-8 text-sm text-ink-3">
            Đếm trên thiết bị này{summary.since ? ` từ ${DAY.format(summary.since)}` : ''}.
            {signedIn &&
              ' Khi bạn đăng nhập, mỗi lượt nghe (tên bài, nghệ sĩ và độ dài) cũng được ghi trên máy chủ để quản trị viên xem thống kê chung, và để Musify Conclude của bạn gộp được mọi thiết bị.'}
          </p>
          <button
            type="button"
            onClick={() => {
              if (confirming) clear();
              setConfirming(!confirming);
            }}
            className="mt-3 rounded-full bg-wash px-4 py-2 text-sm font-semibold transition-colors hover:bg-wash-strong"
          >
            {confirming ? 'Nhấn lần nữa để xóa số liệu' : 'Xóa số liệu trên thiết bị này'}
          </button>
        </>
      )}
    </section>
  );
}
