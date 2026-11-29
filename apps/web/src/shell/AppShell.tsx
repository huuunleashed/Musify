import { lazy, Suspense, useEffect } from 'react';
import { Outlet, useLocation } from 'react-router';
import { useNoticePolling } from '@/account/noticeStore';
import { ErrorBoundary } from '@/design/ErrorBoundary';
import { Toasts } from '@/design/toast';
import { MaintenanceBanner } from '@/features/notices/MaintenanceBanner';
import { NoticeDialog } from '@/features/notices/NoticeDialog';
import { useRelax } from '@/design/relax';
import { PlayerDock } from '@/player/PlayerDock';
import { usePlayerShortcuts } from '@/player/useShortcuts';
import { useAccountSync } from '@/sync/useAccountSync';
import { AmbientPalette } from './AmbientPalette';
import { AuroraField } from './AuroraField';
import { NavBar } from './NavBar';
import { SignInPrompt } from './SignInPrompt';
import { useRelaxKeys } from './useRelaxKeys';

const NowPlaying = lazy(() =>
  import('@/player/NowPlaying').then((module) => ({ default: module.NowPlaying })),
);
const loadRelaxMode = () => import('@/features/relax/RelaxMode');
const RelaxMode = lazy(loadRelaxMode);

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
  const relax = useRelax((state) => state.on);
  usePlayerShortcuts();
  useNoticePolling();
  useAccountSync();
  useRelaxKeys(pathname);

  // Fetched while idle, so relax mode opens with its widgets in place.
  useEffect(() => {
    const id = window.setTimeout(() => void loadRelaxMode(), 4000);
    return () => window.clearTimeout(id);
  }, []);
  return (
    <>
      <a
        href="#content"
        data-relax-hide
        className="sr-only z-[80] rounded-full bg-ink px-4 py-2 font-semibold text-on-ink focus:not-sr-only focus:fixed focus:left-4 focus:top-4"
      >
        Đến nội dung chính
      </a>
      <AuroraField />
      <AmbientPalette />
      <ScrollToTop />
      <div id="content" data-behind-sheet data-relax-hide>
        <MaintenanceBanner />
        <ErrorBoundary area="trang này" resetKey={pathname}>
          <Outlet />
        </ErrorBoundary>
      </div>
      <div aria-hidden="true" data-relax-hide className="top-fade md:hidden" />
      <ErrorBoundary area="trình phát">
        <PlayerDock />
        <Suspense fallback={null}>
          <NowPlaying />
        </Suspense>
      </ErrorBoundary>
      <NavBar />
      {relax && (
        <ErrorBoundary area="chế độ thư giãn">
          <Suspense fallback={null}>
            <RelaxMode />
          </Suspense>
        </ErrorBoundary>
      )}
      <NoticeDialog />
      <SignInPrompt />
      <Toasts />
    </>
  );
}
