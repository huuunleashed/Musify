import { Bell } from 'lucide-react';
import { useNotices } from '@/account/noticeStore';
import { useAccount } from '@/account/store';
import { Popover, usePopover } from '@/design/Popover';
import { NoticeList } from './NoticeList';

/** Unread count on a bell in the nav capsule; the list opens beneath it. Signed-in only. */
export function NoticeBell({ className = '' }: { className?: string }) {
  const signedIn = useAccount((state) => state.status === 'signed-in');
  const count = useNotices((state) => state.unread.length);
  const popover = usePopover();
  if (!signedIn) return null;
  return (
    <>
      <button
        type="button"
        onClick={popover.toggle}
        aria-expanded={popover.open}
        aria-haspopup="dialog"
        aria-label={count > 0 ? `Thông báo, ${count} chưa đọc` : 'Thông báo'}
        className={`relative size-10 place-items-center rounded-full text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink aria-expanded:bg-wash-strong aria-expanded:text-ink ${className}`}
      >
        <Bell aria-hidden="true" className="size-4.5" />
        {count > 0 && (
          <span
            aria-hidden="true"
            className="tabular absolute right-1 top-1 grid min-w-4 place-items-center rounded-full bg-accent px-1 text-[0.625rem] font-bold leading-4 text-on-accent"
          >
            {count > 9 ? '9+' : count}
          </span>
        )}
      </button>
      <Popover
        placement={popover.placement}
        trigger={popover.trigger}
        onClose={popover.close}
        label="Thông báo"
        role="dialog"
        wide
      >
        <div className="max-h-[min(32rem,70dvh)] overflow-y-auto overscroll-contain p-1">
          <p className="px-2 pb-2 pt-1 text-sm font-semibold">Thông báo</p>
          <NoticeList onLeave={popover.close} />
        </div>
      </Popover>
    </>
  );
}
