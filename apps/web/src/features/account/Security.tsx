import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { KeyRound, LogOut, MonitorSmartphone, Trash2 } from 'lucide-react';
import { useState, type SubmitEvent } from 'react';
import { MIN_PASSWORD_LENGTH } from '@/account/model';
import { useAccount } from '@/account/store';
import { Dialog } from '@/design/Dialog';
import { toast } from '@/design/toast';
import { endOtherSessions, endSession, fetchProfile, fetchSessions } from './api';
import { ACTION, DANGER_ACTION, Field, formatWhen, message, Problem, Section } from './ui';

function PasswordForm() {
  const changePassword = useAccount((state) => state.changePassword);
  const client = useQueryClient();
  const [form, setForm] = useState({ current: '', next: '', again: '' });
  const [problem, setProblem] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: () => changePassword(form.current, form.next),
    onSuccess: (ended) => {
      setForm({ current: '', next: '', again: '' });
      void client.invalidateQueries({ queryKey: ['me', 'sessions'] });
      toast(ended > 0 ? `Đã đổi mật khẩu và đăng xuất ${ended} thiết bị khác` : 'Đã đổi mật khẩu');
    },
    onError: (failure) => setProblem(message(failure, 'Không đổi được mật khẩu.')),
  });
  const update = (field: keyof typeof form) => (event: React.ChangeEvent<HTMLInputElement>) =>
    setForm((current) => ({ ...current, [field]: event.target.value }));

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (form.next.length < MIN_PASSWORD_LENGTH) {
      setProblem(`Mật khẩu mới cần ít nhất ${MIN_PASSWORD_LENGTH} ký tự.`);
      return;
    }
    if (form.next !== form.again) {
      setProblem('Hai lần nhập mật khẩu mới không khớp nhau.');
      return;
    }
    setProblem(null);
    save.mutate();
  };

  return (
    <form onSubmit={submit} noValidate className="space-y-4">
      <Field
        label="Mật khẩu hiện tại"
        type="password"
        value={form.current}
        onChange={update('current')}
        autoComplete="current-password"
        required
      />
      <Field
        label="Mật khẩu mới"
        type="password"
        value={form.next}
        onChange={update('next')}
        autoComplete="new-password"
        hint={`Ít nhất ${MIN_PASSWORD_LENGTH} ký tự. Các thiết bị khác sẽ được đăng xuất.`}
        required
      />
      <Field
        label="Nhập lại mật khẩu mới"
        type="password"
        value={form.again}
        onChange={update('again')}
        autoComplete="new-password"
        required
      />
      <Problem>{problem}</Problem>
      <button type="submit" disabled={save.isPending} className={ACTION}>
        <KeyRound aria-hidden="true" className="size-4" />
        {save.isPending ? 'Đang đổi…' : 'Đổi mật khẩu'}
      </button>
    </form>
  );
}

function Devices() {
  const client = useQueryClient();
  const sessions = useQuery({
    queryKey: ['me', 'sessions'],
    queryFn: ({ signal }) => fetchSessions(signal),
    // Devices come and go elsewhere; always ask when the list is shown.
    staleTime: 0,
  });
  const refresh = () => void client.invalidateQueries({ queryKey: ['me', 'sessions'] });
  const end = useMutation({
    mutationFn: endSession,
    onSuccess: () => {
      refresh();
      toast('Đã đăng xuất thiết bị đó');
    },
    onError: (failure) => toast(message(failure, 'Không đăng xuất được thiết bị đó.')),
  });
  const endOthers = useMutation({
    mutationFn: endOtherSessions,
    onSuccess: (ended) => {
      refresh();
      toast(ended > 0 ? `Đã đăng xuất ${ended} thiết bị khác` : 'Không có thiết bị nào khác');
    },
    onError: (failure) => toast(message(failure, 'Không đăng xuất được các thiết bị khác.')),
  });

  if (sessions.isPending) {
    return <div aria-hidden="true" className="h-24 animate-pulse rounded-3xl bg-wash" />;
  }
  if (sessions.isError) {
    return <Problem>{message(sessions.error, 'Không tải được danh sách thiết bị.')}</Problem>;
  }
  const others = sessions.data.filter((session) => !session.current);

  return (
    <div>
      <ul className="divide-y divide-line">
        {sessions.data.map((session) => (
          <li key={session.id} className="flex items-center gap-3 py-3">
            <MonitorSmartphone aria-hidden="true" className="size-5 shrink-0 text-ink-3" />
            <div className="min-w-0 flex-1">
              <p className="truncate font-medium">
                {session.label}
                {session.current && (
                  <span className="ml-2 rounded-full bg-wash px-2 py-0.5 text-xs font-semibold text-ink-2">
                    Thiết bị này
                  </span>
                )}
              </p>
              <p className="text-xs text-ink-3">
                Dùng lần cuối {formatWhen(session.lastUsedAt)} · đăng nhập{' '}
                {formatWhen(session.createdAt)}
              </p>
            </div>
            {!session.current && (
              <button
                type="button"
                onClick={() => end.mutate(session.id)}
                disabled={end.isPending}
                aria-label={`Đăng xuất ${session.label}`}
                className="rounded-full px-3 py-1.5 text-sm font-medium text-ink-2 hover:bg-wash hover:text-ink"
              >
                Đăng xuất
              </button>
            )}
          </li>
        ))}
      </ul>
      {others.length > 0 && (
        <button
          type="button"
          onClick={() => endOthers.mutate()}
          disabled={endOthers.isPending}
          className={`mt-3 ${ACTION}`}
        >
          <LogOut aria-hidden="true" className="size-4" />
          Đăng xuất mọi thiết bị khác
        </button>
      )}
    </div>
  );
}

function DeleteAccount() {
  const deleteAccount = useAccount((state) => state.deleteAccount);
  const [open, setOpen] = useState(false);
  const [password, setPassword] = useState('');
  const remove = useMutation({
    mutationFn: () => deleteAccount(password),
    onSuccess: () => toast('Đã xóa tài khoản'),
  });
  const close = () => {
    setOpen(false);
    setPassword('');
    remove.reset();
  };

  return (
    <>
      <p className="text-sm text-ink-2">
        Xóa tài khoản xóa luôn ảnh đại diện, lịch sử nghe trên máy chủ và thư viện đã đồng bộ. Thư
        viện trên thiết bị này vẫn còn.
      </p>
      <button type="button" onClick={() => setOpen(true)} className={`mt-4 ${DANGER_ACTION}`}>
        <Trash2 aria-hidden="true" className="size-4" />
        Xóa tài khoản
      </button>
      <Dialog
        open={open}
        onClose={close}
        dismissable={!remove.isPending}
        title="Xóa tài khoản?"
        description="Không hoàn tác được. Nhập mật khẩu để xác nhận."
      >
        <form
          onSubmit={(event) => {
            event.preventDefault();
            remove.mutate();
          }}
          className="space-y-4"
        >
          <Field
            label="Mật khẩu"
            type="password"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            autoComplete="current-password"
            autoFocus
            required
          />
          <Problem>
            {remove.error ? message(remove.error, 'Không xóa được tài khoản.') : null}
          </Problem>
          <div className="flex flex-wrap justify-end gap-2 pt-2">
            <button type="button" onClick={close} disabled={remove.isPending} className={ACTION}>
              Huỷ
            </button>
            <button
              type="submit"
              disabled={remove.isPending || !password}
              className={DANGER_ACTION}
            >
              {remove.isPending ? 'Đang xóa…' : 'Xóa vĩnh viễn'}
            </button>
          </div>
        </form>
      </Dialog>
    </>
  );
}

/** Password, devices, and leaving: what only the account's owner may do. */
export function Security() {
  const profile = useQuery({
    queryKey: ['me', 'profile'],
    queryFn: ({ signal }) => fetchProfile(signal),
  });
  const owner = profile.data?.isOwner === true;

  return (
    <>
      <Section title="Mật khẩu">
        {profile.data?.passwordFixed ? (
          <p className="text-sm text-ink-2">
            Mật khẩu của tài khoản chủ máy chủ được đặt bằng biến ADMIN_PASSWORD trên máy chủ; đổi ở
            đó rồi khởi động lại máy chủ.
          </p>
        ) : (
          <PasswordForm />
        )}
      </Section>
      <Section title="Thiết bị đang đăng nhập">
        <Devices />
      </Section>
      {!owner && profile.isSuccess && (
        <Section title="Xóa tài khoản">
          <DeleteAccount />
        </Section>
      )}
    </>
  );
}
