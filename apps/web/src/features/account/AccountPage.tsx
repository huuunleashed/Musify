import { ImageUp, LogOut, Trash2 } from 'lucide-react';
import { useId, useRef, useState, type ChangeEvent, type SubmitEvent } from 'react';
import { Avatar } from '@/account/Picture';
import { canHaveAvatar } from '@/account/avatar';
import { displayName, registrationProblem, MIN_PASSWORD_LENGTH } from '@/account/model';
import { useAccount } from '@/account/store';
import { Page, PageTitle } from '@/design/Page';
import { toast } from '@/design/toast';
import { useDownloads } from '@/downloads/store';
import { Glass } from '@/glass';
import { useLibrary } from '@/library/store';
import { Listening } from './Listening';

const FIELD =
  'mt-1.5 w-full rounded-2xl bg-wash px-4 py-3 placeholder:text-ink-3 focus:bg-wash-strong';
const ACTION =
  'inline-flex items-center gap-2 rounded-full bg-wash px-5 py-2.5 text-sm font-semibold transition-colors hover:bg-wash-strong disabled:opacity-50';
const PRIMARY =
  'inline-flex w-full items-center justify-center rounded-full px-6 py-3 font-semibold text-on-accent transition-transform duration-150 active:scale-95 disabled:opacity-60';

function Field({
  label,
  hint,
  ...input
}: { label: string; hint?: string } & React.ComponentProps<'input'>) {
  const id = useId();
  return (
    <div>
      <label htmlFor={id} className="text-sm font-medium text-ink-2">
        {label}
      </label>
      <input
        id={id}
        aria-describedby={hint ? `${id}-hint` : undefined}
        className={FIELD}
        {...input}
      />
      {hint && (
        <p id={`${id}-hint`} className="mt-1 text-xs text-ink-3">
          {hint}
        </p>
      )}
    </div>
  );
}

function SignInForm() {
  const signIn = useAccount((state) => state.signIn);
  const [identifier, setIdentifier] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await signIn(identifier, password);
      toast('Đã đăng nhập');
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : 'Đăng nhập thất bại.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <form onSubmit={(event) => void submit(event)} className="space-y-4">
      <Field
        label="E-mail hoặc tên tài khoản"
        value={identifier}
        onChange={(event) => setIdentifier(event.target.value)}
        autoComplete="username"
        autoCapitalize="none"
        spellCheck={false}
        required
      />
      <Field
        label="Mật khẩu"
        type="password"
        value={password}
        onChange={(event) => setPassword(event.target.value)}
        autoComplete="current-password"
        required
      />
      {error && (
        <p role="alert" className="text-sm text-warn">
          {error}
        </p>
      )}
      <Glass
        as="button"
        type="submit"
        variant="tinted"
        disabled={busy}
        optics={{ bezel: 12, refraction: 16 }}
        className={PRIMARY}
      >
        {busy ? 'Đang đăng nhập…' : 'Đăng nhập'}
      </Glass>
    </form>
  );
}

function RegisterForm({ onSent }: { onSent: (message: string) => void }) {
  const register = useAccount((state) => state.register);
  const [form, setForm] = useState({ fullName: '', email: '', password: '', note: '' });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const update = (field: keyof typeof form) => (event: React.ChangeEvent<HTMLInputElement>) =>
    setForm((current) => ({ ...current, [field]: event.target.value }));

  const submit = async (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    const problem = registrationProblem(form);
    if (problem) {
      setError(problem);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      onSent(await register(form));
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : 'Không gửi được yêu cầu đăng ký.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <form onSubmit={(event) => void submit(event)} noValidate className="space-y-4">
      <Field
        label="Tên hiển thị"
        value={form.fullName}
        onChange={update('fullName')}
        autoComplete="name"
      />
      <Field
        label="E-mail"
        type="email"
        value={form.email}
        onChange={update('email')}
        autoComplete="email"
        autoCapitalize="none"
      />
      <Field
        label="Mật khẩu"
        type="password"
        value={form.password}
        onChange={update('password')}
        autoComplete="new-password"
        hint={`Ít nhất ${MIN_PASSWORD_LENGTH} ký tự.`}
      />
      <Field
        label="Lời nhắn cho quản trị viên (không bắt buộc)"
        value={form.note}
        onChange={update('note')}
        maxLength={200}
      />
      {error && (
        <p role="alert" className="text-sm text-warn">
          {error}
        </p>
      )}
      <Glass
        as="button"
        type="submit"
        variant="tinted"
        disabled={busy}
        optics={{ bezel: 12, refraction: 16 }}
        className={PRIMARY}
      >
        {busy ? 'Đang gửi…' : 'Gửi yêu cầu đăng ký'}
      </Glass>
    </form>
  );
}

function SignedOut() {
  const [mode, setMode] = useState<'sign-in' | 'register'>('sign-in');
  const [sent, setSent] = useState<string | null>(null);

  return (
    <div>
      <p className="text-ink-2">
        Thư viện của bạn đang được lưu trên thiết bị này và dùng được ngay. Đăng nhập để dùng các
        tính năng cần tài khoản.
      </p>
      <div
        role="group"
        aria-label="Hình thức"
        className="mt-6 inline-flex gap-1 rounded-full bg-wash p-1"
      >
        {(
          [
            ['sign-in', 'Đăng nhập'],
            ['register', 'Đăng ký'],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            aria-pressed={mode === id}
            onClick={() => {
              setMode(id);
              setSent(null);
            }}
            className={`rounded-full px-4 py-2 text-sm font-medium transition-colors ${
              mode === id ? 'bg-ink text-on-ink' : 'text-ink-2 hover:text-ink'
            }`}
          >
            {label}
          </button>
        ))}
      </div>
      <div className="mt-6">
        {mode === 'sign-in' ? (
          <SignInForm />
        ) : sent ? (
          <p role="status" className="rounded-3xl bg-wash p-5">
            {sent}
          </p>
        ) : (
          <RegisterForm onSent={setSent} />
        )}
      </div>
    </div>
  );
}

/** The picture, and the two things to do with it. */
function Picture({ name }: { name: string }) {
  const avatar = useAccount((state) => state.avatar);
  const allowed = useAccount((state) => state.user !== null && canHaveAvatar(state.user.id));
  const setAvatar = useAccount((state) => state.setAvatar);
  const removeAvatar = useAccount((state) => state.removeAvatar);
  const [busy, setBusy] = useState(false);
  const picker = useRef<HTMLInputElement>(null);

  const run = async (work: () => Promise<void>, done: string) => {
    setBusy(true);
    try {
      await work();
      toast(done);
    } catch (failure) {
      toast(failure instanceof Error ? failure.message : 'Không cập nhật được ảnh đại diện.');
    } finally {
      setBusy(false);
    }
  };

  const choose = (event: ChangeEvent<HTMLInputElement>) => {
    const [file] = event.target.files ?? [];
    // Let the same file be chosen again after a failure.
    event.target.value = '';
    if (file) void run(() => setAvatar(file), 'Đã đổi ảnh đại diện');
  };

  return (
    <div className="flex items-center gap-5">
      <Avatar
        name={name}
        src={avatar}
        className={`font-display size-24 text-3xl font-bold ${busy ? 'animate-pulse' : ''}`}
      />
      {allowed && (
        <div className="flex flex-wrap gap-2">
          <input
            ref={picker}
            type="file"
            accept="image/*"
            onChange={choose}
            className="sr-only"
            tabIndex={-1}
            aria-hidden="true"
          />
          <button
            type="button"
            disabled={busy}
            onClick={() => picker.current?.click()}
            className={ACTION}
          >
            <ImageUp aria-hidden="true" className="size-4" />
            {avatar ? 'Đổi ảnh' : 'Đặt ảnh đại diện'}
          </button>
          {avatar && (
            <button
              type="button"
              disabled={busy}
              onClick={() => void run(removeAvatar, 'Đã xóa ảnh đại diện')}
              className={ACTION}
            >
              <Trash2 aria-hidden="true" className="size-4" />
              Xóa ảnh
            </button>
          )}
        </div>
      )}
    </div>
  );
}

function SignedIn() {
  const user = useAccount((state) => state.user);
  const signOut = useAccount((state) => state.signOut);
  const favorites = useLibrary((state) => state.favorites.length);
  const playlists = useLibrary((state) => state.playlists.length);
  const downloads = useDownloads((state) => Object.keys(state.saved).length);
  if (!user) return null;
  const name = displayName(user);

  return (
    <div>
      <Picture name={name} />
      <p className="font-display mt-5 text-3xl font-bold [overflow-wrap:anywhere]">{name}</p>
      <p className="text-ink-2 [overflow-wrap:anywhere]">
        {user.email ?? user.user_name}
        {user.role === 'admin' && ' · Quản trị viên'}
      </p>

      <dl className="mt-8 grid grid-cols-3 gap-4">
        {(
          [
            ['Yêu thích', favorites],
            ['Playlist', playlists],
            ['Đã tải', downloads],
          ] as const
        ).map(([label, count]) => (
          <div key={label}>
            <dd className="font-display tabular text-4xl font-bold">{count}</dd>
            <dt className="text-sm text-ink-2">{label}</dt>
          </div>
        ))}
      </dl>
      <p className="mt-2 text-xs text-ink-3">Thư viện này nằm trên thiết bị đang dùng.</p>

      <button
        type="button"
        onClick={() => {
          void signOut();
          toast('Đã đăng xuất');
        }}
        className={`mt-8 ${ACTION}`}
      >
        <LogOut aria-hidden="true" className="size-4" />
        Đăng xuất
      </button>
    </div>
  );
}

export default function AccountPage() {
  const status = useAccount((state) => state.status);
  return (
    <Page title="Tài khoản">
      <PageTitle>Tài khoản</PageTitle>
      {/* Who you are on one side, what you have listened to on the other. */}
      <div className="mt-8 grid gap-x-16 gap-y-12 lg:grid-cols-[minmax(0,24rem)_minmax(0,1fr)]">
        <div className="min-w-0">
          {status === 'restoring' && (
            <div aria-hidden="true" className="h-24 animate-pulse rounded-3xl bg-wash" />
          )}
          {status === 'signed-out' && <SignedOut />}
          {status === 'signed-in' && <SignedIn />}
        </div>
        <div className="min-w-0">
          <Listening signedIn={status === 'signed-in'} />
        </div>
      </div>
    </Page>
  );
}
