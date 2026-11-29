import { Check, CloudOff, ImageUp, LogOut, Pencil, Trash2, X } from 'lucide-react';
import { useRef, useState, type ChangeEvent, type SubmitEvent } from 'react';
import { Avatar } from '@/account/Picture';
import { displayName, registrationProblem, MIN_PASSWORD_LENGTH } from '@/account/model';
import { useServerOptions } from '@/account/serverOptions';
import { useAccount } from '@/account/store';
import { Page, PageTitle } from '@/design/Page';
import { toast } from '@/design/toast';
import { useDownloads } from '@/downloads/store';
import { Glass } from '@/glass';
import { useLibrary } from '@/library/store';
import { useSyncStatus } from '@/sync/engine';
import { ForgotPassword } from './ForgotPassword';
import { Listening } from './Listening';
import { Security } from './Security';
import { ACTION, Field, FIELD, LINK, message, PRIMARY } from './ui';

function SignInForm({ onForgot }: { onForgot: (() => void) | null }) {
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
      {onForgot && (
        <button type="button" onClick={onForgot} className={LINK}>
          Quên mật khẩu?
        </button>
      )}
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

/** Signed in on this device, but the server cannot be reached to show the account. */
function Offline() {
  return (
    <div>
      <p className="flex items-center gap-2 font-display text-xl font-bold">
        <CloudOff aria-hidden="true" className="size-5" />
        Đang ngoại tuyến
      </p>
      <p className="mt-2 text-ink-2">
        Bạn vẫn đăng nhập trên thiết bị này. Khi có mạng lại, Musify tự kết nối lại tài khoản; trong
        lúc này nhạc đã tải về vẫn phát được.
      </p>
    </div>
  );
}

function SignedOut() {
  const [mode, setMode] = useState<'sign-in' | 'register' | 'reset'>('sign-in');
  const [sent, setSent] = useState<string | null>(null);
  // Offered only when the server can send the codes.
  const canReset = useServerOptions((state) => state.passwordReset);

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
            aria-pressed={mode === id || (id === 'sign-in' && mode === 'reset')}
            onClick={() => {
              setMode(id);
              setSent(null);
            }}
            className={`rounded-full px-4 py-2 text-sm font-medium transition-colors ${
              mode === id || (id === 'sign-in' && mode === 'reset')
                ? 'bg-ink text-on-ink'
                : 'text-ink-2 hover:text-ink'
            }`}
          >
            {label}
          </button>
        ))}
      </div>
      <div className="mt-6">
        {mode === 'sign-in' ? (
          <SignInForm onForgot={canReset ? () => setMode('reset') : null} />
        ) : mode === 'reset' ? (
          <ForgotPassword onDone={() => setMode('sign-in')} />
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
    </div>
  );
}

/** The name, with a way to change it in place. */
function Name({ name }: { name: string }) {
  const rename = useAccount((state) => state.rename);
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState(name);
  const [busy, setBusy] = useState(false);

  const save = async (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    const clean = value.trim();
    if (clean.length < 2) {
      toast('Tên hiển thị cần ít nhất 2 ký tự.');
      return;
    }
    setBusy(true);
    try {
      await rename(clean);
      setEditing(false);
      toast('Đã đổi tên hiển thị');
    } catch (failure) {
      toast(message(failure, 'Không đổi được tên.'));
    } finally {
      setBusy(false);
    }
  };

  if (!editing) {
    return (
      <div className="mt-5 flex items-start gap-2">
        <p className="font-display text-3xl font-bold [overflow-wrap:anywhere]">{name}</p>
        <button
          type="button"
          onClick={() => {
            setValue(name);
            setEditing(true);
          }}
          aria-label="Đổi tên hiển thị"
          className="mt-1 rounded-full p-2 text-ink-2 transition-colors hover:bg-wash hover:text-ink"
        >
          <Pencil aria-hidden="true" className="size-4" />
        </button>
      </div>
    );
  }
  return (
    <form onSubmit={(event) => void save(event)} className="mt-5 flex items-center gap-2">
      <label className="sr-only" htmlFor="display-name">
        Tên hiển thị
      </label>
      <input
        id="display-name"
        value={value}
        onChange={(event) => setValue(event.target.value)}
        maxLength={120}
        autoComplete="name"
        autoFocus
        className={`${FIELD} mt-0 min-w-0 flex-1`}
      />
      <button
        type="submit"
        disabled={busy}
        aria-label="Lưu tên"
        className="rounded-full p-3 text-ink transition-colors hover:bg-wash"
      >
        <Check aria-hidden="true" className="size-5" />
      </button>
      <button
        type="button"
        disabled={busy}
        onClick={() => setEditing(false)}
        aria-label="Huỷ đổi tên"
        className="rounded-full p-3 text-ink-2 transition-colors hover:bg-wash"
      >
        <X aria-hidden="true" className="size-5" />
      </button>
    </form>
  );
}

const SYNCED_AT = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit' });

/** Where the library lives now that there is an account. */
function SyncLine() {
  const { state, lastSyncedAt, message: problem } = useSyncStatus();
  const text =
    state === 'syncing'
      ? 'Đang đồng bộ thư viện và cài đặt…'
      : state === 'offline'
        ? 'Ngoại tuyến: thư viện sẽ đồng bộ khi có mạng.'
        : state === 'error'
          ? `Chưa đồng bộ được${problem ? `: ${problem}` : '.'}`
          : lastSyncedAt !== null
            ? `Thư viện và cài đặt đồng bộ với tài khoản · lúc ${SYNCED_AT.format(lastSyncedAt)}`
            : 'Thư viện và cài đặt đồng bộ với tài khoản.';
  return (
    <p
      className={`mt-2 text-xs ${state === 'error' ? 'text-warn' : 'text-ink-3'}`}
      aria-live="polite"
    >
      {text}
    </p>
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
      <Name key={name} name={name} />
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
      <SyncLine />

      <button
        type="button"
        onClick={() => {
          void signOut().then(() => toast('Đã đăng xuất'));
        }}
        className={`mt-8 ${ACTION}`}
      >
        <LogOut aria-hidden="true" className="size-4" />
        Đăng xuất
      </button>

      <Security />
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
          {status === 'offline' && <Offline />}
          {status === 'signed-in' && <SignedIn />}
        </div>
        <div className="min-w-0">
          <Listening signedIn={status === 'signed-in'} />
        </div>
      </div>
    </Page>
  );
}
