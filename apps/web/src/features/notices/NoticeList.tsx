import { Check, Gift } from 'lucide-react';
import { Link } from 'react-router';
import { LevelBadge } from '@/account/LevelBadge';
import { useNotices } from '@/account/noticeStore';
import { concludeYearOf, noticeTitle, withoutTags, type Notice } from '@/account/notices';

const DAY = new Intl.DateTimeFormat('vi-VN', { day: 'numeric', month: 'long' });
const TIME = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit' });

/** "28 tháng 11, 16:52": the combined format reads "lúc 16:52 28 tháng 11". */
const when = (at: number) => `${DAY.format(at)}, ${TIME.format(at)}`;

/** Where a Conclude notice leads: the listener's own Conclude for that year. */
export function concludeLink(notice: Notice): string | null {
  const year = concludeYearOf(notice);
  return year === null ? null : `/conclude?p=${year}`;
}

export function NoticeItem({ notice, onLeave }: { notice: Notice; onLeave?: () => void }) {
  const markRead = useNotices((state) => state.markRead);
  const link = concludeLink(notice);
  return (
    <article className="rounded-3xl bg-wash p-4">
      <div className="flex flex-wrap items-center gap-2">
        <LevelBadge level={notice.level} />
        {notice.createdAt !== null && (
          <time dateTime={new Date(notice.createdAt).toISOString()} className="text-xs text-ink-3">
            {when(notice.createdAt)}
          </time>
        )}
      </div>
      <h3 className="mt-2 font-semibold [overflow-wrap:anywhere]">{noticeTitle(notice)}</h3>
      <p className="mt-1 whitespace-pre-line text-sm text-ink-2 [overflow-wrap:anywhere]">
        {withoutTags(notice.message)}
      </p>
      <div className="mt-3 flex flex-wrap gap-2">
        {link && (
          <Link
            to={link}
            onClick={() => {
              void markRead(notice.id);
              onLeave?.();
            }}
            className="inline-flex min-h-9 items-center gap-2 rounded-full bg-ink px-4 text-sm font-semibold text-on-ink"
          >
            <Gift aria-hidden="true" className="size-4" />
            Xem Musify Conclude
          </Link>
        )}
        <button
          type="button"
          onClick={() => void markRead(notice.id)}
          className="inline-flex min-h-9 items-center gap-2 rounded-full bg-wash px-4 text-sm font-semibold transition-colors hover:bg-wash-strong"
        >
          <Check aria-hidden="true" className="size-4" />
          Đã đọc
        </button>
      </div>
    </article>
  );
}

/** Every unread announcement, newest first, with a way to clear them all. */
export function NoticeList({
  onLeave,
  columns = false,
}: {
  onLeave?: () => void;
  columns?: boolean;
}) {
  const unread = useNotices((state) => state.unread);
  const markAllRead = useNotices((state) => state.markAllRead);
  if (unread.length === 0) {
    return (
      <p className={columns ? 'text-ink-2' : 'px-2 py-6 text-center text-sm text-ink-2'}>
        Không có thông báo mới.
      </p>
    );
  }
  return (
    <div>
      <div
        className={
          columns
            ? 'grid grid-cols-[repeat(auto-fill,minmax(min(100%,22rem),1fr))] gap-3'
            : 'space-y-2'
        }
      >
        {unread.map((notice) => (
          <NoticeItem key={notice.id} notice={notice} onLeave={onLeave} />
        ))}
      </div>
      {unread.length > 1 && (
        <button
          type="button"
          onClick={() => void markAllRead()}
          className="mt-3 w-full rounded-full px-4 py-2 text-sm font-semibold text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink"
        >
          Đánh dấu tất cả là đã đọc
        </button>
      )}
    </div>
  );
}
