import { Router } from 'express';
import {
  requestPasswordResetOtp,
  confirmPasswordReset,
} from '../lib/passwordReset.js';

function createIpLimiter({ maxAttempts, windowMs }) {
  const hits = new Map();
  return (req, res, next) => {
    const ip = req.ip || req.socket?.remoteAddress || 'unknown';
    const now = Date.now();
    const rec = hits.get(ip);
    if (!rec || rec.resetAt <= now) {
      hits.set(ip, { count: 1, resetAt: now + windowMs });
      return next();
    }
    rec.count += 1;
    if (rec.count > maxAttempts) {
      const waitSec = Math.ceil((rec.resetAt - now) / 1000);
      return res.status(429).json({
        error: `Bạn thao tác quá nhanh. Vui lòng thử lại sau ${waitSec} giây.`,
      });
    }
    return next();
  };
}

export function createPasswordResetRouter() {
  const router = Router();
  const forgotLimiter = createIpLimiter({ maxAttempts: 8, windowMs: 10 * 60 * 1000 });
  const resetLimiter = createIpLimiter({ maxAttempts: 15, windowMs: 10 * 60 * 1000 });

  // POST /api/auth/forgot-password  { email }
  router.post('/auth/forgot-password', forgotLimiter, async (req, res) => {
    try {
      const result = await requestPasswordResetOtp(req.body?.email);
      return res.json(result);
    } catch (err) {
      return res.status(err.statusCode || 500).json({
        error: err.message || 'Không thể gửi mã đặt lại mật khẩu.',
      });
    }
  });

  // POST /api/auth/reset-password  { email, code, newPassword }
  router.post('/auth/reset-password', resetLimiter, async (req, res) => {
    try {
      const result = await confirmPasswordReset({
        email: req.body?.email,
        code: req.body?.code,
        newPassword: req.body?.newPassword,
      });
      return res.json(result);
    } catch (err) {
      return res.status(err.statusCode || 500).json({
        error: err.message || 'Không thể đặt lại mật khẩu.',
      });
    }
  });

  return router;
}
