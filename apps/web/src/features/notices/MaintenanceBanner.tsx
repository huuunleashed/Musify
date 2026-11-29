import { Wrench, X } from 'lucide-react';
import { useNotices } from '@/account/noticeStore';
import { noticeTitle, withoutTags } from '@/account/notices';

/**
 * A maintenance notice for everyone, across the top of the app until the
 * admin turns it off (or the listener hides it for this session).
 */
export function MaintenanceBanner() {
  const notice = useNotices((state) => state.maintenance);
  const hidden = useNotices((state) => state.hidden);
  const hide = useNotices((state) => state.hide);
  if (!notice || hidden.includes(notice.id)) return null;
  const message = withoutTags(notice.message);

  return (
    <div
      role="status"
      className="maintenance-banner relative z-30 mx-(--gutter) mt-[max(0.75rem,calc(env(safe-area-inset-top)+1.25rem))] flex items-start gap-3 rounded-3xl bg-warn/15 px-4 py-3 text-sm md:mt-24"
    >
      <Wrench aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warn" />
      <p className="min-w-0 flex-1 [overflow-wrap:anywhere]">
        <span className="font-semibold">{noticeTitle(notice)}</span>
        {message && <span className="text-ink-2"> — {message}</span>}
        <span className="block text-ink-3">Nhạc đã tải về vẫn phát được khi máy chủ tạm dừng.</span>
      </p>
      <button
        type="button"
        onClick={() => hide(notice.id)}
        aria-label="Ẩn thông báo bảo trì"
        className="-m-1 grid size-8 shrink-0 place-items-center rounded-full text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink"
      >
        <X aria-hidden="true" className="size-4" />
      </button>
    </div>
  );
}
