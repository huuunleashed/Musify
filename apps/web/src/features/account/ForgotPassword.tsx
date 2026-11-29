import { useState, type SubmitEvent } from 'react';
import { MIN_PASSWORD_LENGTH } from '@/account/model';
import { toast } from '@/design/toast';
import { Glass } from '@/glass';
import { requestResetCode, resetPassword } from './api';
import { Field, LINK, message, PRIMARY, Problem } from './ui';

const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

/** Two steps: an address to send a code to, then the code and a new password. */
export function ForgotPassword({ onDone }: { onDone: () => void }) {
  const [email, setEmail] = useState('');
  const [sent, setSent] = useState<string | null>(null);
  const [code, setCode] = useState('');
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const ask = async (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!EMAIL.test(email.trim())) {
      setProblem('Nhập một địa chỉ e-mail hợp lệ.');
      return;
    }
    setBusy(true);
    setProblem(null);
    try {
      setSent(await requestResetCode(email.trim()));
    } catch (failure) {
      setProblem(message(failure, 'Không gửi được mã xác nhận.'));
    } finally {
      setBusy(false);
    }
  };

  const confirm = async (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!/^\d{6}$/.test(code.trim())) {
      setProblem('Mã xác nhận gồm 6 chữ số.');
      return;
    }
    if (password.length < MIN_PASSWORD_LENGTH) {
      setProblem(`Mật khẩu cần ít nhất ${MIN_PASSWORD_LENGTH} ký tự.`);
      return;
    }
    if (password !== again) {
      setProblem('Hai lần nhập mật khẩu không khớp nhau.');
      return;
    }
    setBusy(true);
    setProblem(null);
    try {
      toast(await resetPassword(email.trim(), code.trim(), password));
      onDone();
    } catch (failure) {
      setProblem(message(failure, 'Không đặt lại được mật khẩu.'));
    } finally {
      setBusy(false);
    }
  };

  const submitButton = (idle: string, working: string) => (
    <Glass
      as="button"
      type="submit"
      variant="tinted"
      disabled={busy}
      optics={{ bezel: 12, refraction: 16 }}
      className={PRIMARY}
    >
      {busy ? working : idle}
    </Glass>
  );

  return (
    <div className="space-y-4">
      {sent === null ? (
        <form onSubmit={(event) => void ask(event)} noValidate className="space-y-4">
          <p className="text-sm text-ink-2">
            Nhập e-mail của tài khoản. Musify sẽ gửi tới đó một mã 6 chữ số để đặt mật khẩu mới.
          </p>
          <Field
            label="E-mail"
            type="email"
            value={email}
            onChange={(event) => setEmail(event.target.value)}
            autoComplete="email"
            autoCapitalize="none"
            spellCheck={false}
            required
          />
          <Problem>{problem}</Problem>
          {submitButton('Gửi mã xác nhận', 'Đang gửi…')}
        </form>
      ) : (
        <form onSubmit={(event) => void confirm(event)} noValidate className="space-y-4">
          <p role="status" className="rounded-3xl bg-wash p-4 text-sm">
            {sent}
          </p>
          <Field
            label="Mã xác nhận"
            value={code}
            onChange={(event) => setCode(event.target.value.replace(/\D/g, '').slice(0, 6))}
            inputMode="numeric"
            autoComplete="one-time-code"
            hint="Mã có hiệu lực trong 10 phút."
            required
          />
          <Field
            label="Mật khẩu mới"
            type="password"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            autoComplete="new-password"
            hint={`Ít nhất ${MIN_PASSWORD_LENGTH} ký tự.`}
            required
          />
          <Field
            label="Nhập lại mật khẩu mới"
            type="password"
            value={again}
            onChange={(event) => setAgain(event.target.value)}
            autoComplete="new-password"
            required
          />
          <Problem>{problem}</Problem>
          {submitButton('Đặt mật khẩu mới', 'Đang lưu…')}
          <button
            type="button"
            className={LINK}
            onClick={() => {
              setSent(null);
              setProblem(null);
            }}
          >
            Gửi lại mã hoặc dùng e-mail khác
          </button>
        </form>
      )}
      <button type="button" className={LINK} onClick={onDone}>
        Quay lại đăng nhập
      </button>
    </div>
  );
}
