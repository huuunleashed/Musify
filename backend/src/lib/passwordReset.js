import crypto from 'node:crypto';
import nodemailer from 'nodemailer';
import { findUserByEmail, resetManagedUserPassword } from './adminStore.js';

const OTP_TTL_MS = 10 * 60 * 1000; // 10 minutes
const RESEND_COOLDOWN_MS = 60 * 1000; // 60 seconds
const MAX_VERIFY_ATTEMPTS = 5;

// In-memory OTP store: email (lowercased) -> { userId, salt, hash, expiresAt, sentAt, attempts }
const otpStore = new Map();

function hashOtp(code, salt) {
  return crypto
    .createHash('sha256')
    .update(`${salt}:${String(code)}`)
    .digest('hex');
}

function pruneExpired() {
  const now = Date.now();
  for (const [k, rec] of otpStore.entries()) {
    if (rec.expiresAt <= now) otpStore.delete(k);
  }
}

function createTransporter() {
  const user = (process.env.SMTP_USER || '').trim();
  const pass = (process.env.SMTP_PASS || '').trim();
  const host = (process.env.SMTP_HOST || 'smtp.gmail.com').trim();
  const port = Number(process.env.SMTP_PORT) || 465;
  const secure = process.env.SMTP_SECURE
    ? process.env.SMTP_SECURE === 'true'
    : port === 465;

  if (!user || !pass) {
    const err = new Error(
      'Máy chủ chưa cấu hình SMTP Gmail (SMTP_USER / SMTP_PASS trong backend/.env). Vui lòng liên hệ Admin.'
    );
    err.statusCode = 503;
    throw err;
  }

  return {
    from: (process.env.SMTP_FROM || `Musify Music <${user}>`).trim(),
    transporter: nodemailer.createTransport({
      host,
      port,
      secure,
      auth: { user, pass },
    }),
  };
}

function buildResetEmailHtml({ code, fullName }) {
  const greeting = fullName ? `Xin chào ${fullName},` : 'Xin chào,';
  return `<!doctype html>
<html lang="vi">
<head><meta charset="utf-8" /></head>
<body style="margin:0;padding:24px;background:#0b0b12;font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;color:#f3f4f6;">
  <div style="max-width:460px;margin:0 auto;background:#141422;border:1px solid rgba(255,255,255,0.1);border-radius:20px;padding:28px;">
    <p style="margin:0 0 6px;font-size:11px;font-weight:700;letter-spacing:0.25em;text-transform:uppercase;color:#22d3ee;">MUSIFY</p>
    <h1 style="margin:0 0 14px;font-size:22px;color:#ffffff;">Mã đặt lại mật khẩu</h1>
    <p style="margin:0 0 16px;font-size:14px;line-height:1.6;color:#cbd5e1;">
      ${greeting}<br/>
      Bạn vừa yêu cầu đặt lại mật khẩu tài khoản <strong>Musify Music</strong>. Hãy nhập mã xác nhận 6 chữ số bên dưới:
    </p>
    <div style="margin:20px 0;padding:18px;text-align:center;background:rgba(34,211,238,0.08);border:1px solid rgba(34,211,238,0.3);border-radius:16px;">
      <span style="font-size:32px;font-weight:800;letter-spacing:0.35em;color:#22d3ee;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;">${code}</span>
    </div>
    <p style="margin:0;font-size:12px;line-height:1.6;color:#94a3b8;">
      Mã có hiệu lực trong <strong>10 phút</strong>. Nếu bạn không yêu cầu đặt lại mật khẩu, hãy bỏ qua email này.
    </p>
  </div>
</body>
</html>`;
}

/**
 * Step 1: Verify email exists in DB, generate 6-digit OTP, and send it to the user's Gmail.
 */
export async function requestPasswordResetOtp(rawEmail) {
  pruneExpired();
  const cleanEmail = String(rawEmail || '').trim().toLowerCase();
  if (!cleanEmail || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(cleanEmail)) {
    const err = new Error('Vui lòng nhập địa chỉ Gmail hợp lệ.');
    err.statusCode = 400;
    throw err;
  }

  // Check if user exists
  const user = await findUserByEmail(cleanEmail);
  if (!user) {
    const err = new Error('Email này chưa được đăng ký tài khoản trên Musify.');
    err.statusCode = 404;
    throw err;
  }

  // Enforce resend cooldown
  const existing = otpStore.get(cleanEmail);
  if (existing && Date.now() - existing.sentAt < RESEND_COOLDOWN_MS) {
    const waitSec = Math.ceil(
      (RESEND_COOLDOWN_MS - (Date.now() - existing.sentAt)) / 1000
    );
    const err = new Error(`Vui lòng đợi ${waitSec} giây trước khi gửi lại mã.`);
    err.statusCode = 429;
    throw err;
  }

  // Ensure SMTP is configured before generating/saving OTP
  const { from, transporter } = createTransporter();

  const code = String(crypto.randomInt(100000, 1000000));
  const salt = crypto.randomBytes(12).toString('hex');
  const hash = hashOtp(code, salt);

  try {
    await transporter.sendMail({
      from,
      to: user.email,
      subject: `[Musify Music] Mã đặt lại mật khẩu: ${code}`,
      text: `Mã đặt lại mật khẩu Musify Music của bạn là: ${code} (có hiệu lực trong 10 phút).`,
      html: buildResetEmailHtml({ code, fullName: user.fullName }),
    });
  } catch (mailErr) {
    console.error('[password-reset] SMTP send failed:', mailErr.message);
    const err = new Error(
      'Không gửi được email xác nhận. Kiểm tra lại cấu hình SMTP Gmail (App Password) trên máy chủ.'
    );
    err.statusCode = 502;
    throw err;
  }

  const now = Date.now();
  otpStore.set(cleanEmail, {
    userId: user.id,
    salt,
    hash,
    sentAt: now,
    expiresAt: now + OTP_TTL_MS,
    attempts: 0,
  });

  return {
    ok: true,
    email: user.email,
    expiresInSec: Math.round(OTP_TTL_MS / 1000),
    cooldownSec: Math.round(RESEND_COOLDOWN_MS / 1000),
    message: `Đã gửi mã xác nhận 6 số về ${user.email}. Hãy kiểm tra hộp thư (kể cả mục Spam).`,
  };
}

/**
 * Step 2: Verify the 6-digit OTP and update the user's password.
 */
export async function confirmPasswordReset({ email, code, newPassword }) {
  pruneExpired();
  const cleanEmail = String(email || '').trim().toLowerCase();
  const cleanCode = String(code || '').trim();

  if (!cleanEmail || !cleanCode) {
    const err = new Error('Vui lòng nhập đầy đủ email và mã xác nhận 6 số.');
    err.statusCode = 400;
    throw err;
  }
  if (!/^\d{6}$/.test(cleanCode)) {
    const err = new Error('Mã xác nhận phải gồm đúng 6 chữ số.');
    err.statusCode = 400;
    throw err;
  }
  if (typeof newPassword !== 'string' || newPassword.length < 6 || newPassword.length > 128) {
    const err = new Error('Mật khẩu mới cần ít nhất 6 ký tự.');
    err.statusCode = 400;
    throw err;
  }

  const record = otpStore.get(cleanEmail);
  if (!record || record.expiresAt <= Date.now()) {
    otpStore.delete(cleanEmail);
    const err = new Error('Mã xác nhận đã hết hạn hoặc không tồn tại. Vui lòng gửi lại mã mới.');
    err.statusCode = 400;
    throw err;
  }

  const actualHash = Buffer.from(hashOtp(cleanCode, record.salt), 'hex');
  const expectedHash = Buffer.from(record.hash, 'hex');
  const valid =
    actualHash.length === expectedHash.length &&
    crypto.timingSafeEqual(actualHash, expectedHash);

  if (!valid) {
    record.attempts += 1;
    if (record.attempts >= MAX_VERIFY_ATTEMPTS) {
      otpStore.delete(cleanEmail);
      const err = new Error('Bạn đã nhập sai mã quá 5 lần. Vui lòng yêu cầu gửi lại mã mới.');
      err.statusCode = 400;
      throw err;
    }
    const left = MAX_VERIFY_ATTEMPTS - record.attempts;
    const err = new Error(`Mã xác nhận không đúng (còn ${left} lần thử).`);
    err.statusCode = 400;
    throw err;
  }

  await resetManagedUserPassword(record.userId, newPassword);
  otpStore.delete(cleanEmail);

  return {
    ok: true,
    message: 'Đặt lại mật khẩu thành công! Bạn có thể đăng nhập bằng mật khẩu mới.',
  };
}
