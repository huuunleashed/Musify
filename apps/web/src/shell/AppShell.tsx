import { lazy, Suspense, useEffect } from 'react';
import { Outlet, useLocation } from 'react-router';
import { useNoticePolling } from '@/account/noticeStore';
import { useChill } from '@/design/chill';
import { ErrorBoundary } from '@/design/ErrorBoundary';
import { Toasts } from '@/design/toast';
import { MaintenanceBanner } from '@/features/notices/MaintenanceBanner';
import { NoticeDialog } from '@/features/notices/NoticeDialog';
import { PlayerDock } from '@/player/PlayerDock';
import { usePlayerShortcuts } from '@/player/useShortcuts';
import { useAccountSync } from '@/sync/useAccountSync';
import { AmbientPalette } from './AmbientPalette';
import { AuroraField } from './AuroraField';
import { ChillExit, useChillKeys } from './ChillExit';
import { NavBar } from './NavBar';

const NowPlaying = lazy(() =>
  import('@/player/NowPlaying').then((module) => ({ default: module.NowPlaying })),
);

/** A new page starts at the top; the query string changing (tabs, search) does not count. */
function ScrollToTop() {
  const { pathname } = useLocation();
  useEffect(() => {
    window.scrollTo(0, 0);
  }, [pathname]);
  return null;
}

/**
 * Content fills the window and scrolls under the floating glass chrome, so the
 * glass always has something to bend.
 */
export function AppShell() {
  const { pathname } = useLocation();
  const chill = useChill((state) => state.on);
  usePlayerShortcuts();
  useNoticePolling();
  useAccountSync();
  useChillKeys(pathname);
  return (
    <>
      <a
        href="#content"
        data-chill-hide
        className="sr-only z-[80] rounded-full bg-ink px-4 py-2 font-semibold text-on-ink focus:not-sr-only focus:fixed focus:left-4 focus:top-4"
      >
        Đến nội dung chính
      </a>
      <AuroraField />
      <AmbientPalette />
      <ScrollToTop />
      <div id="content" data-behind-sheet data-chill-hide>
        <MaintenanceBanner />
        <ErrorBoundary area="trang này" resetKey={pathname}>
          <Outlet />
        </ErrorBoundary>
      </div>
      <ErrorBoundary area="trình phát">
        <PlayerDock />
        <Suspense fallback={null}>
          <NowPlaying />
        </Suspense>
      </ErrorBoundary>
      <NavBar />
      {chill && <ChillExit />}
      <NoticeDialog />
      <Toasts />
    </>
  );
}
