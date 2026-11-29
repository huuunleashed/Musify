import { Gift } from 'lucide-react';
import { useNavigate } from 'react-router';
import { LevelBadge } from '@/account/LevelBadge';
import { useNotices } from '@/account/noticeStore';
import { noticeTitle, withoutTags } from '@/account/notices';
import { Dialog } from '@/design/Dialog';
import { concludeLink } from './NoticeList';

/**
 * New announcements, one at a time, when they arrive. "Để sau" keeps one in
 * the bell's list without showing it again this session; "Đã hiểu" marks it read.
 */
export function NoticeDialog() {
  const unread = useNotices((state) => state.unread);
  const snoozed = useNotices((state) => state.snoozed);
  const markRead = useNotices((state) => state.markRead);
  const snooze = useNotices((state) => state.snooze);
  const navigate = useNavigate();
  const waiting = unread.filter((notice) => !snoozed.includes(notice.id));
  const notice = waiting[0];
  if (!notice) return null;
  const link = concludeLink(notice);

  return (
    <Dialog
      // A new key per notice: each one springs in on its own.
      key={notice.id}
      open
      onClose={() => snooze(notice.id)}
      title={noticeTitle(notice)}
      description={
        <span className="flex flex-wrap items-center gap-2">
          <LevelBadge level={notice.level} />
          {waiting.length > 1 && <span>1 / {waiting.length} thông báo mới</span>}
        </span>
      }
    >
      <p className="whitespace-pre-line text-ink-2 [overflow-wrap:anywhere]">
        {withoutTags(notice.message)}
      </p>
      <div className="mt-6 flex flex-wrap justify-end gap-2">
        <button
          type="button"
          onClick={() => snooze(notice.id)}
          className="inline-flex min-h-10 items-center rounded-full bg-wash px-5 text-sm font-semibold transition-colors hover:bg-wash-strong"
        >
          Để sau
        </button>
        {link ? (
          <button
            type="button"
            onClick={() => {
              void markRead(notice.id);
              void navigate(link);
            }}
            className="inline-flex min-h-10 items-center gap-2 rounded-full bg-ink px-5 text-sm font-semibold text-on-ink"
          >
            <Gift aria-hidden="true" className="size-4" />
            Xem Musify Conclude
          </button>
        ) : (
          <button
            type="button"
            onClick={() => void markRead(notice.id)}
            className="inline-flex min-h-10 items-center rounded-full bg-ink px-5 text-sm font-semibold text-on-ink"
          >
            Đã hiểu
          </button>
        )}
      </div>
    </Dialog>
  );
}
