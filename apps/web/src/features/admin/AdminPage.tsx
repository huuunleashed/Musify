import { useQuery } from '@tanstack/react-query';
import {
  BarChart3,
  Gift,
  Megaphone,
  Server as ServerIcon,
  UserCheck,
  Users as UsersIcon,
  type LucideIcon,
} from 'lucide-react';
import { motion } from 'motion/react';
import { useEffect, useRef } from 'react';
import { Link, NavLink, useLocation, useParams } from 'react-router';
import { useAccount } from '@/account/store';
import { EmptyState, Page, PageTitle } from '@/design/Page';
import { fetchUsers } from './api';
import { Announcements } from './Announcements';
import { Overview } from './Overview';
import { Requests } from './Requests';
import { Server } from './Server';
import { Users } from './Users';
import { ConcludeAdmin } from './ConcludeAdmin';

interface Tab {
  path: string;
  label: string;
  icon: LucideIcon;
}

const TABS: Tab[] = [
  { path: '', label: 'Tổng quan', icon: BarChart3 },
  { path: 'requests', label: 'Duyệt đăng ký', icon: UserCheck },
  { path: 'users', label: 'Người dùng', icon: UsersIcon },
  { path: 'notices', label: 'Thông báo', icon: Megaphone },
  { path: 'conclude', label: 'Conclude', icon: Gift },
  { path: 'server', label: 'Máy chủ', icon: ServerIcon },
];

/** How many sign-ups wait, on the tab that deals with them. */
function PendingCount() {
  const users = useQuery({
    queryKey: ['admin', 'users'],
    queryFn: ({ signal }) => fetchUsers(signal),
  });
  const pending = users.data?.filter((user) => user.status === 'pending').length ?? 0;
  if (pending === 0) return null;
  return (
    <span className="tabular rounded-full bg-warn px-1.5 text-xs font-bold text-canvas">
      {pending}
      <span className="sr-only"> chờ duyệt</span>
    </span>
  );
}

function Tabs() {
  const strip = useRef<HTMLElement>(null);
  const { pathname } = useLocation();
  // On a phone the strip is wider than the screen: keep the current tab in view.
  useEffect(() => {
    const element = strip.current;
    const active = element?.querySelector<HTMLElement>('[aria-current="page"]');
    if (!element || !active) return;
    const offset =
      active.getBoundingClientRect().left -
      element.getBoundingClientRect().left +
      element.scrollLeft;
    element.scrollTo({
      left: Math.max(0, offset - (element.clientWidth - active.offsetWidth) / 2),
    });
  }, [pathname]);
  return (
    <nav
      ref={strip}
      aria-label="Mục quản trị"
      // A row that scrolls sideways on a phone rather than wrapping into a block.
      className="-mx-(--gutter) mt-8 overflow-x-auto px-(--gutter) [scrollbar-width:none]"
    >
      <ul className="isolate flex w-max gap-1 rounded-full bg-wash p-1">
        {TABS.map(({ path, label, icon: Icon }) => (
          <li key={path}>
            <NavLink
              to={path ? `/admin/${path}` : '/admin'}
              end
              className="relative flex min-h-10 items-center gap-2 whitespace-nowrap rounded-full px-4 text-sm font-medium text-ink-2 transition-colors hover:text-ink aria-[current=page]:text-on-ink"
            >
              {({ isActive }) => (
                <>
                  {isActive && (
                    <motion.span
                      layoutId="admin-tab"
                      className="absolute inset-0 -z-10 rounded-full bg-ink"
                      transition={{ type: 'spring', stiffness: 420, damping: 34 }}
                    />
                  )}
                  <Icon aria-hidden="true" className="size-4" />
                  {label}
                  {path === 'requests' && <PendingCount />}
                </>
              )}
            </NavLink>
          </li>
        ))}
      </ul>
    </nav>
  );
}

/** The admin area. Its data lives on the server; nothing here is kept on the device. */
export default function AdminPage() {
  const status = useAccount((state) => state.status);
  const role = useAccount((state) => state.user?.role);
  const tab = useParams()['*'] ?? '';

  if (status === 'restoring') {
    return (
      <Page title="Quản trị">
        <div aria-hidden="true" className="h-40 animate-pulse rounded-3xl bg-wash" />
      </Page>
    );
  }
  if (role !== 'admin') {
    return (
      <Page title="Quản trị">
        <PageTitle>Quản trị</PageTitle>
        <EmptyState
          title="Trang này dành cho quản trị viên"
          hint="Đăng nhập bằng tài khoản quản trị để xem."
          action={
            <Link to="/account" className="font-semibold underline">
              Đến trang Tài khoản
            </Link>
          }
        />
      </Page>
    );
  }

  const current = TABS.find((item) => item.path === tab);
  return (
    <Page title={current ? `${current.label} · Quản trị` : 'Quản trị'}>
      <PageTitle eyebrow="Musify">Quản trị</PageTitle>
      <Tabs />
      <div className="mt-10">
        {tab === '' && <Overview />}
        {tab === 'requests' && <Requests />}
        {tab === 'users' && <Users />}
        {tab === 'notices' && <Announcements />}
        {tab === 'conclude' && <ConcludeAdmin />}
        {tab === 'server' && <Server />}
        {!current && (
          <EmptyState
            title="Không có mục này"
            hint="Chọn một mục ở trên."
            action={
              <Link to="/admin" className="font-semibold underline">
                Về Tổng quan
              </Link>
            }
          />
        )}
      </div>
    </Page>
  );
}
