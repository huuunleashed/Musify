import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MotionConfig } from 'motion/react';
import { lazy, Suspense } from 'react';
import { BrowserRouter, Link, Navigate, Route, Routes, useLocation } from 'react-router';
import { useAccount } from '@/account/store';
import { useReducedMotion } from '@/design/motion';
import { EmptyState, Page } from '@/design/Page';
import HomePage from '@/features/home/HomePage';
import { AppShell } from '@/shell/AppShell';

// Home ships in the first bundle; every other view loads when it is visited.
const SearchPage = lazy(() => import('@/features/search/SearchPage'));
const ChartsPage = lazy(() => import('@/features/charts/ChartsPage'));
const ArtistPage = lazy(() => import('@/features/artist/ArtistPage'));
const ArtistByName = lazy(() =>
  import('@/features/artist/ArtistPage').then((module) => ({ default: module.ArtistByName })),
);
const LibraryPage = lazy(() => import('@/features/library/LibraryPage'));
const PlaylistPage = lazy(() =>
  import('@/features/library/LibraryPage').then((module) => ({ default: module.PlaylistPage })),
);
const RoomsPage = lazy(() => import('@/features/rooms/RoomsPage'));
const AccountPage = lazy(() => import('@/features/account/AccountPage'));
const SettingsPage = lazy(() => import('@/features/settings/SettingsPage'));
const GlassLab = lazy(() => import('@/features/lab/GlassLab'));
const AdminPage = lazy(() => import('@/features/admin/AdminPage'));
const ConcludePage = lazy(() => import('@/features/conclude/ConcludePage'));

/** `/wrap-up?year=2026` from before the rename: the same year in Conclude. */
function WrapUpRedirect() {
  const { search } = useLocation();
  return <Navigate to={`/conclude${search}`} replace />;
}
const NoticesPage = lazy(() => import('@/features/notices/NoticesPage'));
const CollectionPage = lazy(() => import('@/features/collection/CollectionPage'));
const MixPage = lazy(() => import('@/features/home/MixPage'));
const GenrePage = lazy(() =>
  import('@/features/collection/CollectionPage').then((module) => ({ default: module.GenrePage })),
);

const queryClient = new QueryClient({
  defaultOptions: {
    queries: { staleTime: 5 * 60_000, retry: 1, refetchOnWindowFocus: false },
  },
});

function NotFound() {
  return (
    <Page>
      <EmptyState
        title="Không có trang này"
        hint="Đường dẫn có thể đã thay đổi."
        action={
          <Link to="/" className="font-semibold underline">
            Về Trang chủ
          </Link>
        }
      />
    </Page>
  );
}

// What the server said about one account (its profile, devices, the admin
// area) is not shown to the next one, even for a moment from the cache.
let cachedFor: string | null = useAccount.getState().user?.id ?? null;
useAccount.subscribe((state) => {
  const id = state.user?.id ?? null;
  if (id === cachedFor) return;
  cachedFor = id;
  queryClient.removeQueries({ queryKey: ['me'] });
  queryClient.removeQueries({ queryKey: ['admin'] });
});

export function App() {
  const reduced = useReducedMotion();
  return (
    <QueryClientProvider client={queryClient}>
      {/* Springs and slides collapse to fades for people who ask for less motion (Settings, or the system). */}
      <MotionConfig reducedMotion={reduced ? 'always' : 'never'}>
        <BrowserRouter basename={import.meta.env.BASE_URL.replace(/\/$/, '') || '/'}>
          <Routes>
            <Route element={<AppShell />}>
              <Route index element={<HomePage />} />
              <Route
                path="*"
                element={
                  // Inside the shell, so the chrome and the player stay put while a view loads.
                  <Suspense fallback={null}>
                    <Routes>
                      <Route path="search" element={<SearchPage />} />
                      <Route path="charts" element={<ChartsPage />} />
                      <Route path="artist/name/:name" element={<ArtistByName />} />
                      <Route path="artist/:id" element={<ArtistPage />} />
                      <Route path="library" element={<LibraryPage />} />
                      <Route path="library/playlist/:id" element={<PlaylistPage />} />
                      <Route path="rooms" element={<RoomsPage />} />
                      <Route path="rooms/:code" element={<RoomsPage />} />
                      <Route path="account" element={<AccountPage />} />
                      <Route path="settings" element={<SettingsPage />} />
                      <Route path="lab/glass" element={<GlassLab />} />
                      <Route path="admin/*" element={<AdminPage />} />
                      <Route path="conclude" element={<ConcludePage />} />
                      {/* Notices sent before the rename link here. */}
                      <Route path="wrap-up" element={<WrapUpRedirect />} />
                      <Route path="notices" element={<NoticesPage />} />
                      <Route path="playlist/:id" element={<CollectionPage kind="playlist" />} />
                      <Route path="album/:id" element={<CollectionPage kind="album" />} />
                      <Route path="genre/:id" element={<GenrePage />} />
                      <Route path="mix/:id" element={<MixPage />} />
                      <Route path="*" element={<NotFound />} />
                    </Routes>
                  </Suspense>
                }
              />
            </Route>
          </Routes>
        </BrowserRouter>
      </MotionConfig>
    </QueryClientProvider>
  );
}
