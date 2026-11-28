import {
  Bell,
  ChevronRight,
  EyeOff,
  ShieldCheck,
  SlidersHorizontal,
  UserRound,
} from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { Link } from 'react-router';
import { displayName } from '@/account/model';
import { useNotices } from '@/account/noticeStore';
import { useAccount } from '@/account/store';
import { useChill } from '@/design/chill';
import { Range } from '@/design/Range';
import { originOf } from '@/design/reveal';
import { Segmented } from '@/design/Segmented';
import { Glass, updateGlassSettings, useGlassMode, useGlassSettings } from '@/glass';

const MODE_NOTE = {
  refract: 'Đang khúc xạ hình nền qua viền kính.',
  frost: 'Trình duyệt này không hỗ trợ khúc xạ nền; kính hiển thị dạng mờ.',
  solid: 'Hiệu ứng trong suốt đang tắt.',
} as const;

/** Appearance controls for the glass material, opened from the nav capsule. */
export function GlassSettings() {
  const [open, setOpen] = useState(false);
  const settings = useGlassSettings();
  const mode = useGlassMode();
  const user = useAccount((state) => state.user);
  const unread = useNotices((state) => state.unread.length);
  const enterChill = useChill((state) => state.enter);
  const panelId = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onPointer = (event: PointerEvent) => {
      if (!(event.target instanceof Node)) return;
      const inside =
        trigger.current?.contains(event.target) === true ||
        panel.current?.contains(event.target) === true;
      if (!inside) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    window.addEventListener('pointerdown', onPointer);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('pointerdown', onPointer);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  return (
    <>
      <button
        ref={trigger}
        type="button"
        onClick={() => setOpen((value) => !value)}
        aria-expanded={open}
        aria-controls={panelId}
        aria-label={unread > 0 ? `Cài đặt, ${unread} thông báo chưa đọc` : 'Cài đặt'}
        className="relative grid size-10 place-items-center rounded-full text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink aria-expanded:bg-wash-strong aria-expanded:text-ink"
      >
        <SlidersHorizontal aria-hidden="true" className="size-4.5" />
        {unread > 0 && (
          // On phones the notices are behind this button; wider screens have the bell.
          <span
            aria-hidden="true"
            className="absolute right-1.5 top-1.5 size-2 rounded-full bg-accent md:hidden"
          />
        )}
      </button>

      {open &&
        // Portalled out of the nav: inside it the panel would only see the nav's own
        // glass as its backdrop, and `fixed` would be measured from the nav.
        createPortal(
          <Glass
            as="section"
            variant="panel"
            id={panelId}
            ref={(node: HTMLElement | null) => {
              panel.current = node;
            }}
            aria-label="Hiệu ứng kính"
            className="fixed bottom-[calc(5.5rem+max(0.75rem,env(safe-area-inset-bottom)))] left-1/2 z-50 w-[min(20rem,calc(100vw-1.5rem))] -translate-x-1/2 space-y-4 rounded-panel p-5 md:bottom-auto md:top-20"
          >
            <Link
              to="/account"
              onClick={() => setOpen(false)}
              className="flex min-h-11 items-center gap-3 rounded-2xl bg-wash px-3 text-sm font-medium transition-colors hover:bg-wash-strong"
            >
              <UserRound aria-hidden="true" className="size-4 shrink-0 text-ink-2" />
              <span className="min-w-0 flex-1 truncate">
                {user ? displayName(user) : 'Đăng nhập hoặc đăng ký'}
              </span>
              <ChevronRight aria-hidden="true" className="size-4 shrink-0 text-ink-3" />
            </Link>
            {user && (
              // The bell lives in the nav on wider screens; here on phones.
              <Link
                to="/notices"
                onClick={() => setOpen(false)}
                className="flex min-h-11 items-center gap-3 rounded-2xl bg-wash px-3 text-sm font-medium transition-colors hover:bg-wash-strong md:hidden"
              >
                <Bell aria-hidden="true" className="size-4 shrink-0 text-ink-2" />
                <span className="min-w-0 flex-1 truncate">Thông báo</span>
                {unread > 0 && (
                  <span className="tabular rounded-full bg-accent px-2 text-xs font-bold leading-5 text-on-accent">
                    {unread}
                    <span className="sr-only"> chưa đọc</span>
                  </span>
                )}
                <ChevronRight aria-hidden="true" className="size-4 shrink-0 text-ink-3" />
              </Link>
            )}
            {user?.role === 'admin' && (
              <Link
                to="/admin"
                onClick={() => setOpen(false)}
                className="flex min-h-11 items-center gap-3 rounded-2xl bg-wash px-3 text-sm font-medium transition-colors hover:bg-wash-strong"
              >
                <ShieldCheck aria-hidden="true" className="size-4 shrink-0 text-ink-2" />
                <span className="min-w-0 flex-1 truncate">Quản trị</span>
                <ChevronRight aria-hidden="true" className="size-4 shrink-0 text-ink-3" />
              </Link>
            )}
            <button
              type="button"
              onClick={(event) => {
                setOpen(false);
                enterChill(originOf(event));
              }}
              className="flex min-h-11 w-full items-center gap-3 rounded-2xl bg-wash px-3 text-left text-sm font-medium transition-colors hover:bg-wash-strong"
            >
              <EyeOff aria-hidden="true" className="size-4 shrink-0 text-ink-2" />
              <span className="min-w-0 flex-1 truncate">Chế độ Chill</span>
              <kbd className="hidden rounded-md bg-wash px-1.5 font-sans text-xs text-ink-3 md:block">
                C
              </kbd>
            </button>
            <Segmented
              label="Độ trong suốt"
              value={settings.transparency}
              options={[
                { value: 'system', label: 'Theo hệ thống' },
                { value: 'on', label: 'Bật' },
                { value: 'off', label: 'Tắt' },
              ]}
              onChange={(transparency) => updateGlassSettings({ transparency })}
            />
            <Range
              label="Độ trong của kính"
              ends={['Đục', 'Trong']}
              value={settings.clarity}
              disabled={mode === 'solid'}
              onChange={(clarity) => updateGlassSettings({ clarity })}
            />
            <Segmented
              label="Thấu kính"
              value={settings.refraction ? 'on' : 'off'}
              options={[
                { value: 'on', label: 'Khúc xạ' },
                { value: 'off', label: 'Kính mờ' },
              ]}
              onChange={(value) => updateGlassSettings({ refraction: value === 'on' })}
            />
            <p className="text-xs text-ink-3">{MODE_NOTE[mode]}</p>
            <Link
              to="/settings"
              onClick={() => setOpen(false)}
              className="flex min-h-11 items-center gap-3 rounded-2xl bg-wash px-3 text-sm font-medium transition-colors hover:bg-wash-strong"
            >
              <SlidersHorizontal aria-hidden="true" className="size-4 shrink-0 text-ink-2" />
              <span className="min-w-0 flex-1">Tất cả cài đặt</span>
              <ChevronRight aria-hidden="true" className="size-4 shrink-0 text-ink-3" />
            </Link>
          </Glass>,
          document.body,
        )}
    </>
  );
}
