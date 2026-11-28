import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { RefreshCw } from 'lucide-react';
import { Link } from 'react-router';
import { ErrorNotice } from '@/design/Page';
import { toast } from '@/design/toast';
import { fetchDashboard, syncAll } from './api';
import { COUNT, formatHours, formatWhen, type Dashboard, type ManagedUser } from './model';
import { BUTTON, Figure, Meter, Person, Problem, Section, StatusBadge } from './ui';

function Totals({ dashboard }: { dashboard: Dashboard }) {
  const { summary } = dashboard;
  return (
    <dl className="grid grid-cols-2 gap-x-8 gap-y-8 lg:grid-cols-4">
      <Figure
        label="Người dùng"
        value={COUNT.format(summary.totalUsers)}
        detail={`${COUNT.format(summary.approvedUsers)} đang hoạt động`}
      />
      <Figure
        label="Chờ duyệt"
        value={COUNT.format(summary.pendingRequests)}
        detail={
          summary.pendingRequests > 0 ? (
            <Link to="/admin/requests" className="font-semibold text-warn underline">
              Mở danh sách duyệt
            </Link>
          ) : (
            'Không có yêu cầu mới'
          )
        }
      />
      <Figure
        label="Lượt nghe"
        value={COUNT.format(summary.totalPlays)}
        detail={`${COUNT.format(summary.distinctSongs)} bài khác nhau`}
      />
      <Figure
        label="Thời gian nghe"
        value={formatHours(summary.totalHours)}
        detail="Mọi tài khoản"
      />
    </dl>
  );
}

/** Per-person listening: a table on wide screens, a list of cards on phones. */
function Listeners({ listeners }: { listeners: ManagedUser[] }) {
  const most = Math.max(1, ...listeners.map((user) => user.totalPlays));
  if (listeners.length === 0) {
    return <p className="text-ink-2">Chưa có ai nghe nhạc khi đã đăng nhập.</p>;
  }
  return (
    <>
      <ul className="space-y-3 md:hidden">
        {listeners.map((user) => (
          <li key={user.id} className="rounded-3xl bg-wash p-4">
            <div className="flex items-start justify-between gap-3">
              <Person user={user} />
              <StatusBadge status={user.status} />
            </div>
            <div className="mt-4">
              <Meter percent={(user.totalPlays / most) * 100} />
            </div>
            <dl className="mt-3 grid grid-cols-3 gap-2 text-sm">
              <div>
                <dt className="text-ink-3">Lượt nghe</dt>
                <dd className="tabular font-semibold">{COUNT.format(user.totalPlays)}</dd>
              </div>
              <div>
                <dt className="text-ink-3">Bài khác nhau</dt>
                <dd className="tabular font-semibold">{COUNT.format(user.distinctSongs)}</dd>
              </div>
              <div>
                <dt className="text-ink-3">Thời gian</dt>
                <dd className="tabular font-semibold">{formatHours(user.totalHours)}</dd>
              </div>
            </dl>
          </li>
        ))}
      </ul>

      <div className="hidden md:block">
        <table className="w-full text-left text-sm">
          <thead className="text-xs uppercase tracking-wider text-ink-3">
            <tr>
              <th scope="col" className="pb-3 font-semibold">
                Người dùng
              </th>
              <th scope="col" className="pb-3 font-semibold">
                Trạng thái
              </th>
              <th scope="col" className="w-[22%] pb-3 font-semibold">
                <span className="sr-only">Tỉ lệ lượt nghe</span>
              </th>
              <th scope="col" className="pb-3 text-right font-semibold">
                Lượt nghe
              </th>
              <th scope="col" className="pb-3 text-right font-semibold">
                Bài khác nhau
              </th>
              <th scope="col" className="pb-3 text-right font-semibold">
                Thời gian
              </th>
              <th scope="col" className="pb-3 text-right font-semibold">
                Nghe gần nhất
              </th>
            </tr>
          </thead>
          <tbody>
            {listeners.map((user) => (
              <tr key={user.id} className="border-t border-line">
                <td className="py-3 pr-4">
                  <Person user={user} />
                </td>
                <td className="py-3 pr-4">
                  <StatusBadge status={user.status} />
                </td>
                <td className="py-3 pr-6">
                  <Meter percent={(user.totalPlays / most) * 100} />
                </td>
                <td className="tabular py-3 text-right font-semibold">
                  {COUNT.format(user.totalPlays)}
                </td>
                <td className="tabular py-3 text-right">{COUNT.format(user.distinctSongs)}</td>
                <td className="tabular py-3 text-right">{formatHours(user.totalHours)}</td>
                <td className="tabular py-3 text-right text-ink-2">
                  {formatWhen(user.lastPlayedAt)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}

export function Overview() {
  const client = useQueryClient();
  const dashboard = useQuery({
    queryKey: ['admin', 'dashboard'],
    queryFn: ({ signal }) => fetchDashboard(signal),
  });
  const sync = useMutation({
    mutationFn: syncAll,
    onSuccess: ({ dashboard: fresh, users }) => {
      client.setQueryData(['admin', 'dashboard'], fresh);
      client.setQueryData(['admin', 'users'], users);
      toast('Đã đồng bộ dữ liệu');
    },
  });

  if (dashboard.isPending) {
    return <div aria-hidden="true" className="h-64 animate-pulse rounded-3xl bg-wash" />;
  }
  if (dashboard.isError) {
    return (
      <ErrorNotice
        title="Không tải được số liệu"
        error={dashboard.error}
        onRetry={() => void dashboard.refetch()}
      />
    );
  }
  const data = dashboard.data;
  const where =
    data.mode === 'supabase'
      ? `Supabase${data.supabaseHost ? ` (${data.supabaseHost})` : ''}`
      : 'tệp trên máy chủ này';

  return (
    <div className="space-y-14">
      <div>
        <Totals dashboard={data} />
        <div className="mt-8 flex flex-wrap items-center gap-x-4 gap-y-2 text-sm text-ink-2">
          <p>
            Tài khoản lưu ở {where} · cập nhật {formatWhen(data.syncedAt)}
          </p>
          <button
            type="button"
            onClick={() => sync.mutate()}
            disabled={sync.isPending}
            className={BUTTON}
          >
            <RefreshCw
              aria-hidden="true"
              className={`size-4 ${sync.isPending ? 'animate-spin' : ''}`}
            />
            {sync.isPending ? 'Đang đồng bộ…' : 'Đồng bộ lại'}
          </button>
        </div>
        <div className="mt-3">
          <Problem error={sync.error} />
        </div>
      </div>
      <Section title="Nghe nhạc theo người dùng">
        <Listeners listeners={data.listeners} />
      </Section>
    </div>
  );
}
