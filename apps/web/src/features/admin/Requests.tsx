import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, X } from 'lucide-react';
import { useState, type SubmitEvent } from 'react';
import { ErrorNotice, EmptyState } from '@/design/Page';
import { toast } from '@/design/toast';
import { approve, fetchUsers, reject } from './api';
import { formatWhen, nameOf, type ManagedUser, type UserStatus } from './model';
import { BUTTON, DANGER, Field, Person, PRIMARY, Problem, StatusBadge } from './ui';

type Filter = Extract<UserStatus, 'pending' | 'rejected' | 'approved'> | 'all';

const FILTERS: { value: Filter; label: string }[] = [
  { value: 'pending', label: 'Chờ duyệt' },
  { value: 'rejected', label: 'Đã từ chối' },
  { value: 'approved', label: 'Đã duyệt' },
  { value: 'all', label: 'Tất cả' },
];

function Request({ user }: { user: ManagedUser }) {
  const client = useQueryClient();
  const [rejecting, setRejecting] = useState(false);
  const [reason, setReason] = useState('');
  const done = (message: string) => {
    void client.invalidateQueries({ queryKey: ['admin'] });
    toast(message);
  };
  const approval = useMutation({
    mutationFn: () => approve(user.id),
    onSuccess: () => done(`Đã duyệt ${nameOf(user)}`),
  });
  const refusal = useMutation({
    mutationFn: () => reject(user.id, reason.trim()),
    onSuccess: () => {
      setRejecting(false);
      done(`Đã từ chối ${nameOf(user)}`);
    },
  });
  const busy = approval.isPending || refusal.isPending;

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    refusal.mutate();
  };

  return (
    <li className="rounded-3xl bg-wash p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <Person user={user} />
        <StatusBadge status={user.status} />
      </div>
      <p className="mt-3 text-sm text-ink-3">Gửi lúc {formatWhen(user.createdAt)}</p>
      {user.note && (
        <blockquote className="mt-3 border-l-2 border-line pl-3 text-sm italic text-ink-2 [overflow-wrap:anywhere]">
          {user.note}
        </blockquote>
      )}
      {user.status === 'rejected' && user.rejectReason && (
        <p className="mt-3 text-sm text-ink-2">Lý do từ chối: {user.rejectReason}</p>
      )}

      {rejecting ? (
        <form onSubmit={submit} className="mt-4 space-y-3">
          <Field
            label="Lý do (không bắt buộc, người đăng ký sẽ thấy)"
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            maxLength={300}
            autoFocus
          />
          <div className="flex flex-wrap gap-2">
            <button type="submit" disabled={busy} className={DANGER}>
              {refusal.isPending ? 'Đang từ chối…' : 'Từ chối'}
            </button>
            <button type="button" onClick={() => setRejecting(false)} className={BUTTON}>
              Huỷ
            </button>
          </div>
        </form>
      ) : (
        user.status !== 'approved' &&
        user.status !== 'suspended' && (
          <div className="mt-4 flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => approval.mutate()}
              className={PRIMARY}
            >
              <Check aria-hidden="true" className="size-4" />
              {approval.isPending ? 'Đang duyệt…' : 'Duyệt'}
            </button>
            {user.status === 'pending' && (
              <button
                type="button"
                disabled={busy}
                onClick={() => setRejecting(true)}
                className={BUTTON}
              >
                <X aria-hidden="true" className="size-4" />
                Từ chối
              </button>
            )}
          </div>
        )
      )}
      <div className="mt-3">
        <Problem error={approval.error ?? refusal.error} />
      </div>
    </li>
  );
}

export function Requests() {
  const [filter, setFilter] = useState<Filter>('pending');
  const users = useQuery({
    queryKey: ['admin', 'users'],
    queryFn: ({ signal }) => fetchUsers(signal),
  });

  if (users.isPending) {
    return <div aria-hidden="true" className="h-48 animate-pulse rounded-3xl bg-wash" />;
  }
  if (users.isError) {
    return (
      <ErrorNotice
        title="Không tải được danh sách"
        error={users.error}
        onRetry={() => void users.refetch()}
      />
    );
  }
  const all = users.data;
  const count = (value: Filter) =>
    value === 'all' ? all.length : all.filter((user) => user.status === value).length;
  const shown = filter === 'all' ? all : all.filter((user) => user.status === filter);

  return (
    <div>
      <div role="group" aria-label="Lọc theo trạng thái" className="flex flex-wrap gap-2">
        {FILTERS.map((item) => (
          <button
            key={item.value}
            type="button"
            aria-pressed={filter === item.value}
            onClick={() => setFilter(item.value)}
            className={`rounded-full px-4 py-2 text-sm font-medium transition-colors ${
              filter === item.value ? 'bg-ink text-on-ink' : 'bg-wash text-ink-2 hover:text-ink'
            }`}
          >
            {item.label} <span className="tabular">({count(item.value)})</span>
          </button>
        ))}
      </div>
      {shown.length === 0 ? (
        <EmptyState
          title={filter === 'pending' ? 'Không có yêu cầu nào đang chờ' : 'Không có ai ở đây'}
          hint="Người đăng ký từ trang Tài khoản sẽ xuất hiện ở mục Chờ duyệt."
        />
      ) : (
        <ul className="mt-6 grid gap-4 lg:grid-cols-2 2xl:grid-cols-3">
          {shown.map((user) => (
            <Request key={user.id} user={user} />
          ))}
        </ul>
      )}
    </div>
  );
}
