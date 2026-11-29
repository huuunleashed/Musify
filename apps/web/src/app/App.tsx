import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MotionConfig } from 'motion/react';
import { lazy, Suspense } from 'react';
import { BrowserRouter, Link, Route, Routes } from 'react-router';
import { useAccount } from '@/account/store';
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
const WrapUpPage = lazy(() => import('@/features/wrapup/WrapUpPage'));
const NoticesPage = lazy(() => import('@/features/notices/NoticesPage'));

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
  return (
    <QueryClientProvider client={queryClient}>
      {/* Springs and slides collapse to fades for people who ask for less motion. */}
      <MotionConfig reducedMotion="user">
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
                      <Route path="wrap-up" element={<WrapUpPage />} />
                      <Route path="notices" element={<NoticesPage />} />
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
