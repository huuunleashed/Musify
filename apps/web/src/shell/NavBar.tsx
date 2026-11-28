import { BarChart3, House, LibraryBig, Radio, Search, type LucideIcon } from 'lucide-react';
import { motion } from 'motion/react';
import { NavLink } from 'react-router';
import { NoticeBell } from '@/features/notices/NoticeBell';
import { GlassSettings } from '@/features/settings/GlassSettings';
import { Glass } from '@/glass';
import { useRooms } from '@/rooms/store';

interface NavItem {
  to: string;
  label: string;
  icon: LucideIcon;
  /** Match the path exactly; otherwise nested routes keep the item lit. */
  end: boolean;
}

// Only destinations that exist. New areas join as they are built.
const ITEMS: NavItem[] = [
  { to: '/', label: 'Trang chủ', icon: House, end: true },
  { to: '/search', label: 'Tìm kiếm', icon: Search, end: false },
  { to: '/charts', label: 'Xếp hạng', icon: BarChart3, end: false },
  { to: '/rooms', label: 'Nghe chung', icon: Radio, end: false },
  { to: '/library', label: 'Thư viện', icon: LibraryBig, end: false },
];

/** A dot on the rooms entry while in a room; it carries the unread count for screen readers. */
function RoomBadge() {
  const inRoom = useRooms((state) => state.live !== null);
  const unread = useRooms((state) => state.unread);
  if (!inRoom) return null;
  return (
    <span className="absolute right-2 top-1.5 size-2 rounded-full bg-accent md:right-2.5 md:top-2">
      <span className="sr-only">
        {unread > 0 ? `Đang trong phòng, ${unread} tin nhắn mới` : 'Đang trong phòng'}
      </span>
    </span>
  );
}

/** Floating navigation capsule: top of the window on desktop, thumb reach on phones. */
export function NavBar() {
  return (
    <Glass
      as="nav"
      aria-label="Điều hướng chính"
      data-behind-sheet
      data-chill-hide
      className="fixed bottom-[max(0.75rem,env(safe-area-inset-bottom))] left-1/2 z-40 flex max-w-[calc(100vw-1rem)] -translate-x-1/2 items-center gap-0.5 rounded-full p-1.5 md:bottom-auto md:top-4 md:gap-1"
    >
      <span className="font-display hidden pl-4 pr-3 text-lg font-bold md:block">Musify</span>
      {ITEMS.map(({ to, label, icon: Icon, end }) => (
        <NavLink
          key={to}
          to={to}
          end={end}
          className="relative flex min-w-[3.625rem] flex-col items-center gap-0.5 whitespace-nowrap rounded-full px-1.5 py-2 text-[0.6875rem] font-medium text-ink-2 transition-colors hover:text-ink aria-[current=page]:text-ink md:min-w-0 md:flex-row md:gap-2 md:px-4 md:text-sm"
        >
          {({ isActive }) => (
            <>
              {isActive && (
                <motion.span
                  layoutId="nav-active"
                  className="absolute inset-0 -z-10 rounded-full bg-wash-strong"
                  transition={{ type: 'spring', stiffness: 420, damping: 34 }}
                />
              )}
              <Icon aria-hidden="true" className="size-5 md:size-4" />
              {label}
              {to === '/rooms' && <RoomBadge />}
            </>
          )}
        </NavLink>
      ))}
      {/* Phones have no room for the bell: the settings panel lists the notices there. */}
      <NoticeBell className="hidden md:grid" />
      <GlassSettings />
    </Glass>
  );
}
