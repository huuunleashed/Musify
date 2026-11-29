import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { KeyRound, MoreHorizontal, Pencil, Search, Trash2, UserPlus } from 'lucide-react';
import { useState, type SubmitEvent } from 'react';
import { MIN_PASSWORD_LENGTH } from '@/account/model';
import { useAccount } from '@/account/store';
import { Dialog } from '@/design/Dialog';
import { EmptyState, ErrorNotice } from '@/design/Page';
import { MenuItem, Popover, usePopover } from '@/design/Popover';
import { toast } from '@/design/toast';
import { createUser, deleteUser, fetchUsers, setPassword, updateUser } from './api';
import {
  changesFrom,
  COUNT,
  formatWhen,
  matchesSearch,
  nameOf,
  STATUS_LABEL,
  type ManagedUser,
  type UserRole,
  type UserStatus,
} from './model';
import {
  BUTTON,
  DANGER,
  Field,
  ICON_BUTTON,
  Person,
  PRIMARY,
  Problem,
  RoleBadge,
  Select,
  StatusBadge,
} from './ui';

const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

function useRefresh() {
  const client = useQueryClient();
  return () => void client.invalidateQueries({ queryKey: ['admin'] });
}

function CreateDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const refresh = useRefresh();
  const [form, setForm] = useState({
    fullName: '',
    email: '',
    password: '',
    role: 'user' as UserRole,
  });
  const [problem, setProblem] = useState<string | null>(null);
  const create = useMutation({
    mutationFn: () =>
      createUser({
        fullName: form.fullName.trim(),
        email: form.email.trim(),
        password: form.password,
        role: form.role,
      }),
    onSuccess: () => {
      refresh();
      toast(`Đã tạo tài khoản ${form.fullName.trim() || form.email.trim()}`);
      setForm({ fullName: '', email: '', password: '', role: 'user' });
      onClose();
    },
  });

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!EMAIL.test(form.email.trim())) {
      setProblem('Nhập một địa chỉ e-mail hợp lệ.');
      return;
    }
    if (form.password.length < MIN_PASSWORD_LENGTH) {
      setProblem(`Mật khẩu cần ít nhất ${MIN_PASSWORD_LENGTH} ký tự.`);
      return;
    }
    setProblem(null);
    create.mutate();
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      dismissable={!create.isPending}
      title="Thêm tài khoản"
      description="Tài khoản được duyệt sẵn và đăng nhập được ngay."
    >
      <form onSubmit={submit} noValidate className="space-y-4">
        <Field
          label="Tên hiển thị"
          value={form.fullName}
          onChange={(event) => setForm({ ...form, fullName: event.target.value })}
          autoComplete="off"
        />
        <Field
          label="E-mail"
          type="email"
          value={form.email}
          onChange={(event) => setForm({ ...form, email: event.target.value })}
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
        />
        <Field
          label="Mật khẩu"
          type="password"
          value={form.password}
          onChange={(event) => setForm({ ...form, password: event.target.value })}
          autoComplete="new-password"
          hint={`Ít nhất ${MIN_PASSWORD_LENGTH} ký tự. Hãy gửi cho người dùng qua kênh riêng.`}
        />
        <Select
          label="Vai trò"
          value={form.role}
          onChange={(event) => setForm({ ...form, role: event.target.value as UserRole })}
        >
          <option value="user">Người dùng</option>
          <option value="admin">Quản trị viên</option>
        </Select>
        {problem && (
          <p role="alert" className="text-sm text-danger">
            {problem}
          </p>
        )}
        <Problem error={create.error} />
        <div className="flex flex-wrap justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} disabled={create.isPending} className={BUTTON}>
            Huỷ
          </button>
          <button type="submit" disabled={create.isPending} className={PRIMARY}>
            {create.isPending ? 'Đang tạo…' : 'Tạo tài khoản'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function EditDialog({ user, onClose }: { user: ManagedUser; onClose: () => void }) {
  const refresh = useRefresh();
  const self = useAccount((state) => state.user?.id === user.id);
  // The owner keeps its access whatever is chosen here, and nobody may lock
  // themselves out: the server refuses both, so they are not offered.
  const fixedAccess = user.isOwner || self;
  const before = {
    fullName: user.fullName,
    email: user.email,
    role: user.role,
    status: user.status,
  };
  const [form, setForm] = useState(before);
  const save = useMutation({
    mutationFn: () => {
      const { email, role, status, fullName } = changesFrom(before, {
        ...form,
        fullName: form.fullName.trim(),
        email: form.email.trim(),
      });
      return updateUser(user.id, {
        fullName,
        ...(user.isOwner ? {} : { email }),
        ...(fixedAccess ? {} : { role, status }),
      });
    },
    onSuccess: () => {
      refresh();
      toast('Đã lưu thay đổi');
      onClose();
    },
  });
  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    save.mutate();
  };

  return (
    <Dialog open onClose={onClose} dismissable={!save.isPending} title={`Sửa ${nameOf(user)}`}>
      <form onSubmit={submit} className="space-y-4">
        <Field
          label="Tên hiển thị"
          value={form.fullName}
          onChange={(event) => setForm({ ...form, fullName: event.target.value })}
        />
        {!user.isOwner && (
          <Field
            label="E-mail"
            type="email"
            value={form.email}
            onChange={(event) => setForm({ ...form, email: event.target.value })}
            autoCapitalize="none"
            spellCheck={false}
            required
          />
        )}
        {fixedAccess ? (
          <p className="text-sm text-ink-2">
            {user.isOwner
              ? 'Đây là tài khoản chủ máy chủ (ADMIN_USERNAME): luôn là quản trị viên và luôn hoạt động.'
              : 'Bạn không tự đổi vai trò hay trạng thái của chính mình được.'}
          </p>
        ) : (
          <div className="grid gap-4 sm:grid-cols-2">
            <Select
              label="Vai trò"
              value={form.role}
              onChange={(event) => setForm({ ...form, role: event.target.value as UserRole })}
            >
              <option value="user">Người dùng</option>
              <option value="admin">Quản trị viên</option>
            </Select>
            <Select
              label="Trạng thái"
              value={form.status}
              onChange={(event) => setForm({ ...form, status: event.target.value as UserStatus })}
            >
              {(Object.keys(STATUS_LABEL) as UserStatus[]).map((status) => (
                <option key={status} value={status}>
                  {STATUS_LABEL[status]}
                </option>
              ))}
            </Select>
          </div>
        )}
        {!fixedAccess && (
          <p className="text-xs text-ink-3">
            Tài khoản bị tạm khóa không đăng nhập được cho tới khi mở lại, và bị đăng xuất khỏi mọi
            thiết bị ngay.
          </p>
        )}
        <Problem error={save.error} />
        <div className="flex flex-wrap justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} disabled={save.isPending} className={BUTTON}>
            Huỷ
          </button>
          <button type="submit" disabled={save.isPending} className={PRIMARY}>
            {save.isPending ? 'Đang lưu…' : 'Lưu'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function PasswordDialog({ user, onClose }: { user: ManagedUser; onClose: () => void }) {
  const [password, setValue] = useState('');
  const [again, setAgain] = useState('');
  const [problem, setProblem] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: () => setPassword(user.id, password),
    onSuccess: () => {
      toast(`Đã đặt mật khẩu mới cho ${nameOf(user)}`);
      onClose();
    },
  });
  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (password.length < MIN_PASSWORD_LENGTH) {
      setProblem(`Mật khẩu cần ít nhất ${MIN_PASSWORD_LENGTH} ký tự.`);
      return;
    }
    if (password !== again) {
      setProblem('Hai lần nhập không khớp nhau.');
      return;
    }
    setProblem(null);
    save.mutate();
  };

  return (
    <Dialog
      open
      onClose={onClose}
      dismissable={!save.isPending}
      title="Đặt mật khẩu mới"
      description={`Cho ${nameOf(user)} · ${user.email}`}
    >
      <form onSubmit={submit} noValidate className="space-y-4">
        <Field
          label="Mật khẩu mới"
          type="password"
          value={password}
          onChange={(event) => setValue(event.target.value)}
          autoComplete="new-password"
          autoFocus
        />
        <Field
          label="Nhập lại"
          type="password"
          value={again}
          onChange={(event) => setAgain(event.target.value)}
          autoComplete="new-password"
        />
        {problem && (
          <p role="alert" className="text-sm text-danger">
            {problem}
          </p>
        )}
        <Problem error={save.error} />
        <div className="flex flex-wrap justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} disabled={save.isPending} className={BUTTON}>
            Huỷ
          </button>
          <button type="submit" disabled={save.isPending} className={PRIMARY}>
            {save.isPending ? 'Đang lưu…' : 'Đặt mật khẩu'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function DeleteDialog({ user, onClose }: { user: ManagedUser; onClose: () => void }) {
  const refresh = useRefresh();
  const remove = useMutation({
    mutationFn: () => deleteUser(user.id),
    onSuccess: () => {
      refresh();
      toast(`Đã xóa ${nameOf(user)}`);
      onClose();
    },
  });
  return (
    <Dialog
      open
      onClose={onClose}
      dismissable={!remove.isPending}
      title={`Xóa ${nameOf(user)}?`}
      description="Tài khoản và lịch sử nghe máy chủ ghi nhận của họ sẽ mất, không khôi phục được."
    >
      <Problem error={remove.error} />
      <div className="flex flex-wrap justify-end gap-2 pt-2">
        <button type="button" onClick={onClose} disabled={remove.isPending} className={BUTTON}>
          Giữ lại
        </button>
        <button
          type="button"
          onClick={() => remove.mutate()}
          disabled={remove.isPending}
          className={DANGER}
        >
          {remove.isPending ? 'Đang xóa…' : 'Xóa tài khoản'}
        </button>
      </div>
    </Dialog>
  );
}

type Editing = { kind: 'edit' | 'password' | 'delete'; user: ManagedUser } | null;

function RowMenu({ user, onPick }: { user: ManagedUser; onPick: (editing: Editing) => void }) {
  const self = useAccount((state) => state.user?.id === user.id);
  const menu = usePopover();
  const pick = (kind: 'edit' | 'password' | 'delete') => {
    menu.close();
    onPick({ kind, user });
  };
  return (
    <>
      <button
        type="button"
        onClick={menu.toggle}
        aria-expanded={menu.open}
        aria-haspopup="menu"
        aria-label={`Thao tác với ${nameOf(user)}`}
        className={ICON_BUTTON}
      >
        <MoreHorizontal aria-hidden="true" className="size-5" />
      </button>
      <Popover
        placement={menu.placement}
        trigger={menu.trigger}
        onClose={menu.close}
        label={`Thao tác với ${nameOf(user)}`}
      >
        <MenuItem icon={<Pencil className="size-4" />} onSelect={() => pick('edit')}>
          Sửa thông tin
        </MenuItem>
        {!user.isOwner && (
          <MenuItem icon={<KeyRound className="size-4" />} onSelect={() => pick('password')}>
            Đặt mật khẩu mới
          </MenuItem>
        )}
        {!self && !user.isOwner && (
          <MenuItem icon={<Trash2 className="size-4" />} onSelect={() => pick('delete')} danger>
            Xóa tài khoản
          </MenuItem>
        )}
      </Popover>
    </>
  );
}

export function Users() {
  const users = useQuery({
    queryKey: ['admin', 'users'],
    queryFn: ({ signal }) => fetchUsers(signal),
  });
  const [query, setQuery] = useState('');
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<Editing>(null);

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
  const shown = users.data.filter((user) => matchesSearch(user, query));

  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <label className="relative min-w-0 flex-1 basis-64">
          <span className="sr-only">Tìm theo tên hoặc e-mail</span>
          <Search
            aria-hidden="true"
            className="pointer-events-none absolute left-4 top-1/2 size-4 -translate-y-1/2 text-ink-3"
          />
          <input
            type="search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Tìm theo tên hoặc e-mail"
            className="w-full rounded-full bg-wash py-2.5 pl-11 pr-4 placeholder:text-ink-3 focus:bg-wash-strong"
          />
        </label>
        <button type="button" onClick={() => setCreating(true)} className={PRIMARY}>
          <UserPlus aria-hidden="true" className="size-4" />
          Thêm tài khoản
        </button>
      </div>
      <p className="mt-3 text-sm text-ink-3" aria-live="polite">
        {query.trim()
          ? `${COUNT.format(shown.length)} / ${COUNT.format(users.data.length)} tài khoản`
          : `${COUNT.format(users.data.length)} tài khoản`}
      </p>

      {shown.length === 0 ? (
        <EmptyState
          title={users.data.length === 0 ? 'Chưa có tài khoản nào' : 'Không ai khớp'}
          hint={
            users.data.length === 0
              ? 'Thêm một tài khoản, hoặc chờ người đăng ký từ trang Tài khoản.'
              : 'Thử một phần của tên hoặc e-mail.'
          }
        />
      ) : (
        <ul className="mt-4 divide-y divide-line">
          {shown.map((user) => (
            <li
              key={user.id}
              className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-2 py-3 md:grid-cols-[minmax(0,2fr)_minmax(0,1fr)_minmax(0,1fr)_auto]"
            >
              <Person user={user} />
              <div className="col-start-2 row-start-1 md:hidden">
                <RowMenu user={user} onPick={setEditing} />
              </div>
              <div className="flex flex-wrap items-center gap-2 max-md:col-span-2">
                <StatusBadge status={user.status} />
                <RoleBadge role={user.role} />
              </div>
              <p className="text-sm text-ink-2 max-md:col-span-2">
                <span className="tabular">{COUNT.format(user.totalPlays)}</span> lượt nghe · đăng
                nhập {formatWhen(user.lastSignInAt)}
              </p>
              <div className="hidden md:block">
                <RowMenu user={user} onPick={setEditing} />
              </div>
            </li>
          ))}
        </ul>
      )}

      <CreateDialog open={creating} onClose={() => setCreating(false)} />
      {editing?.kind === 'edit' && (
        <EditDialog key={editing.user.id} user={editing.user} onClose={() => setEditing(null)} />
      )}
      {editing?.kind === 'password' && (
        <PasswordDialog user={editing.user} onClose={() => setEditing(null)} />
      )}
      {editing?.kind === 'delete' && (
        <DeleteDialog user={editing.user} onClose={() => setEditing(null)} />
      )}
    </div>
  );
}
