import { Router } from 'express';
import { updatePowerConfig } from '../lib/serverHealth.js';
import {
  DEVICE_SESSION_TTL_SEC,
  getAdminBootstrapStatus,
  bootstrapAdminPassword,
  verifyAdminLogin,
  restoreAdminSession,
  verifySessionToken,
  verifySupabaseAdminBearer,
  verifySupabaseUserToken,
  refreshSupabaseSessionWithToken,
  encryptDeviceSession,
  decryptDeviceSession,
  submitRegistrationRequest,
  loginLocalUser,
  restoreLocalUserSession,
  recordLocalPlay,
  getAdminDashboardData,
  listAllUsersWithStats,
  syncWithDatabase,
  approveUserRequest,
  rejectUserRequest,
  createManagedUser,
  updateManagedUser,
  resetManagedUserPassword,
  deleteManagedUser,
  listAdminAnnouncements,
  createAdminAnnouncement,
  updateAdminAnnouncement,
  deleteAdminAnnouncement,
  listUnreadAnnouncementsForUser,
  listPublicBroadcastAnnouncements,
  markAnnouncementAsRead,
  recordUserActivity,
  listUserActivityLogs,
  sendYearlyWrapUp,
  getAdminWrapUpPreview,
} from '../lib/adminStore.js';

const DEVICE_COOKIE_NAME = 'musify_device_session';

function parseCookie(req, name) {
  const header = req.headers.cookie;
  if (!header || typeof header !== 'string') return null;
  const pairs = header.split(';');
  for (const pair of pairs) {
    const idx = pair.indexOf('=');
    if (idx <= 0) continue;
    const key = pair.slice(0, idx).trim();
    if (key === name) {
      return decodeURIComponent(pair.slice(idx + 1).trim());
    }
  }
  return null;
}

const NATIVE_ORIGINS = new Set([
  'capacitor://localhost',
  'ionic://localhost',
  'http://localhost',
  'https://localhost',
]);

function isNativeCapacitorRequest(req) {
  const clientFlag =
    String(req.body?.client || '') === 'capacitor-native' ||
    String(req.headers['x-musify-client'] || '') === 'capacitor-native';
  if (!clientFlag) {
    return false;
  }
  const origin = req.headers.origin;
  if (!origin || origin === 'null') return true;
  return NATIVE_ORIGINS.has(origin);
}

function setDeviceSessionCookie(res, payload) {
  const encrypted = encryptDeviceSession(payload, DEVICE_SESSION_TTL_SEC);
  const cookie = `${DEVICE_COOKIE_NAME}=${encodeURIComponent(encrypted)}; Path=/api; Max-Age=${DEVICE_SESSION_TTL_SEC}; HttpOnly; Secure; SameSite=None; Partitioned`;
  res.setHeader('Set-Cookie', cookie);
  return encrypted;
}

function clearDeviceSessionCookie(res) {
  const cookie = `${DEVICE_COOKIE_NAME}=; Path=/api; Max-Age=0; HttpOnly; Secure; SameSite=None; Partitioned`;
  res.setHeader('Set-Cookie', cookie);
}

function createRateLimiter({ maxAttempts, windowMs }) {
  const hits = new Map();
  return (req, res, next) => {
    const ip = req.ip || req.socket?.remoteAddress || 'unknown';
    const now = Date.now();
    if (hits.size > 5000) {
      for (const [k, rec] of hits.entries()) {
        if (rec.resetAt <= now) hits.delete(k);
      }
    }
    const record = hits.get(ip);
    if (!record || record.resetAt <= now) {
      hits.set(ip, { count: 1, resetAt: now + windowMs });
      return next();
    }
    record.count += 1;
    if (record.count > maxAttempts) {
      const retrySec = Math.ceil((record.resetAt - now) / 1000);
      res.setHeader('Retry-After', String(retrySec));
      return res.status(429).json({
        error: `Quá nhiều yêu cầu. Vui lòng thử lại sau ${retrySec} giây.`,
      });
    }
    return next();
  };
}

function extractBearer(req) {
  const header = req.headers.authorization || '';
  if (!header.startsWith('Bearer ')) return null;
  return header.slice(7).trim() || null;
}

async function requireAdmin(req, res, next) {
  const token = extractBearer(req);
  if (!token) {
    return res.status(401).json({ error: 'Yêu cầu đăng nhập quyền Admin.' });
  }

  // 1) Custom signed Admin session token
  const payload = verifySessionToken(token);
  if (payload && payload.role === 'admin') {
    req.admin = payload;
    return next();
  }

  // 2) Real Supabase admin user token
  const sbAdmin = await verifySupabaseAdminBearer(token);
  if (sbAdmin) {
    req.admin = sbAdmin;
    return next();
  }

  return res.status(403).json({ error: 'Phiên Admin không hợp lệ hoặc đã hết hạn.' });
}

async function requireAuthenticatedUser(req, res, next) {
  const token = extractBearer(req);
  if (!token) {
    return res.status(401).json({ error: 'Yêu cầu đăng nhập.' });
  }

  // 1) Custom signed token (local user or custom admin)
  const payload = verifySessionToken(token);
  if (payload?.sub) {
    req.authUser = {
      id: payload.sub,
      email: payload.email || '',
      role: payload.role || 'user',
      isCustomAdmin: payload.kind === 'admin',
    };
    return next();
  }

  // 2) Real Supabase Auth user token
  const sbCheck = await verifySupabaseUserToken(token);
  if (sbCheck?.verified && sbCheck.user?.id) {
    req.authUser = {
      id: sbCheck.user.id,
      email: sbCheck.user.email || '',
      role: sbCheck.user.app_metadata?.role || 'user',
      isCustomAdmin: false,
    };
    return next();
  }

  return res.status(401).json({ error: 'Phiên đăng nhập không hợp lệ hoặc đã hết hạn.' });
}

function handleError(res, err, fallback = 'Đã xảy ra lỗi máy chủ.') {
  const status = err?.statusCode || 500;
  if (status >= 500) {
    console.error('[admin-api] internal error:', err?.message || err);
    return res.status(status).json({ error: fallback });
  }
  return res.status(status).json({
    error: err?.message || fallback,
    ...(err?.code ? { code: err.code } : {}),
  });
}

export function createAdminRouter({ getDiagnostics, getServerHealth, isAllowedOrigin } = {}) {
  const router = Router();
  const authLimiter = createRateLimiter({ maxAttempts: 15, windowMs: 15 * 60 * 1000 });
  const sessionLimiter = createRateLimiter({ maxAttempts: 60, windowMs: 15 * 60 * 1000 });
  const registerLimiter = createRateLimiter({ maxAttempts: 10, windowMs: 15 * 60 * 1000 });

  function requireCookieCsrfCheck(req, res, next) {
    const xrw = String(req.headers['x-requested-with'] || '');
    if (xrw !== 'XMLHttpRequest') {
      return res.status(403).json({ error: 'Yêu cầu không hợp lệ.' });
    }
    const origin = req.headers.origin;
    if (origin) {
      if (typeof isAllowedOrigin === 'function') {
        if (!isAllowedOrigin(origin)) {
          return res.status(403).json({ error: 'Origin không được phép.' });
        }
      } else {
        const expectedHost = req.headers['x-forwarded-host'] || req.headers.host || '';
        try {
          const parsed = new URL(origin);
          if (expectedHost && parsed.host !== expectedHost) {
            return res.status(403).json({ error: 'Origin không khớp.' });
          }
        } catch {
          return res.status(403).json({ error: 'Origin không hợp lệ.' });
        }
      }
    }
    return next();
  }

  /* ------------------------ Public Auth Endpoints ------------------------ */

  router.get('/admin/bootstrap-status', (_req, res) => {
    res.json(getAdminBootstrapStatus());
  });

  router.post('/admin/bootstrap', authLimiter, (req, res) => {
    try {
      const { username, password } = req.body || {};
      const result = bootstrapAdminPassword(username, password);
      const envelope = setDeviceSessionCookie(res, {
        type: 'admin',
        username: result.user.user_name,
      });
      res.status(201).json({
        ...result,
        ...(isNativeCapacitorRequest(req) ? { deviceEnvelope: envelope } : {}),
      });
    } catch (err) {
      handleError(res, err, 'Không thể thiết lập tài khoản Admin.');
    }
  });

  router.post('/admin/login', authLimiter, (req, res) => {
    try {
      const { username, password } = req.body || {};
      const result = verifyAdminLogin(username, password);
      if (!result) {
        return res.status(401).json({ error: 'Tài khoản hoặc mật khẩu Admin không đúng.' });
      }
      const envelope = setDeviceSessionCookie(res, {
        type: 'admin',
        username: result.user.user_name,
      });
      res.json({
        ...result,
        ...(isNativeCapacitorRequest(req) ? { deviceEnvelope: envelope } : {}),
      });
    } catch (err) {
      handleError(res, err, 'Đăng nhập Admin thất bại.');
    }
  });

  router.post('/auth/register-request', registerLimiter, async (req, res) => {
    try {
      const { email, fullName, password, note } = req.body || {};
      const created = await submitRegistrationRequest({ email, fullName, password, note });
      res.status(201).json({
        ok: true,
        status: 'pending',
        request: created,
        message:
          'Yêu cầu đăng ký đã được gửi tới Admin. Bạn sẽ có thể đăng nhập sau khi Admin duyệt.',
      });
    } catch (err) {
      handleError(res, err, 'Không thể gửi yêu cầu đăng ký.');
    }
  });

  router.post('/auth/login', authLimiter, async (req, res) => {
    try {
      const { email, password } = req.body || {};
      const result = await loginLocalUser({ email, password });
      const envelope = setDeviceSessionCookie(res, {
        type: 'local',
        userId: result.user.id,
      });
      res.json({
        ...result,
        ...(isNativeCapacitorRequest(req) ? { deviceEnvelope: envelope } : {}),
      });
    } catch (err) {
      handleError(res, err, 'Đăng nhập thất bại.');
    }
  });

  // Persist a Supabase session's refresh token inside an encrypted HttpOnly device cookie (180 days)
  router.post('/auth/device-session', sessionLimiter, requireCookieCsrfCheck, async (req, res) => {
    try {
      const { refreshToken } = req.body || {};
      if (typeof refreshToken !== 'string' || refreshToken.trim().length < 10 || refreshToken.length > 4096) {
        return res.status(400).json({ error: 'Thiếu mã phiên thiết bị hợp lệ.' });
      }
      const accessToken = extractBearer(req);
      const check = await verifySupabaseUserToken(accessToken);
      if (!check.verified) {
        return res.status(401).json({ error: 'Phiên người dùng không hợp lệ.' });
      }
      const envelope = setDeviceSessionCookie(res, {
        type: 'supabase',
        refreshToken: refreshToken.trim(),
      });
      return res.json({
        ok: true,
        ...(isNativeCapacitorRequest(req) ? { deviceEnvelope: envelope } : {}),
      });
    } catch (err) {
      handleError(res, err, 'Không thể lưu phiên thiết bị.');
    }
  });

  // Restore session silently from the encrypted HttpOnly device cookie (or Capacitor native envelope)
  router.post('/auth/restore', sessionLimiter, requireCookieCsrfCheck, async (req, res) => {
    try {
      const isNative = isNativeCapacitorRequest(req);
      const cookieVal = parseCookie(req, DEVICE_COOKIE_NAME);
      const bodyEnvelope =
        isNative && typeof req.body?.deviceEnvelope === 'string'
          ? req.body.deviceEnvelope.trim()
          : null;
      const payload =
        (cookieVal ? decryptDeviceSession(cookieVal) : null) ||
        (bodyEnvelope ? decryptDeviceSession(bodyEnvelope) : null);
      if (!payload) {
        if (cookieVal) clearDeviceSessionCookie(res);
        return res.json({ authenticated: false });
      }

      if (payload.type === 'admin') {
        const restored = restoreAdminSession(payload.username);
        if (!restored) {
          clearDeviceSessionCookie(res);
          return res.json({ authenticated: false });
        }
        const nextEnvelope = setDeviceSessionCookie(res, {
          type: 'admin',
          username: restored.user.user_name,
        });
        return res.json({
          authenticated: true,
          type: 'admin',
          token: restored.token,
          user: restored.user,
          ...(isNative ? { deviceEnvelope: nextEnvelope } : {}),
        });
      }

      if (payload.type === 'local') {
        const restored = restoreLocalUserSession(payload.userId);
        if (!restored) {
          clearDeviceSessionCookie(res);
          return res.json({ authenticated: false });
        }
        const nextEnvelope = setDeviceSessionCookie(res, {
          type: 'local',
          userId: restored.user.id,
        });
        return res.json({
          authenticated: true,
          type: 'local',
          token: restored.token,
          user: restored.user,
          ...(isNative ? { deviceEnvelope: nextEnvelope } : {}),
        });
      }

      if (payload.type === 'supabase' && typeof payload.refreshToken === 'string') {
        const refreshed = await refreshSupabaseSessionWithToken(payload.refreshToken);
        if (refreshed.clientRefreshRequired) {
          return res.json({
            authenticated: true,
            type: 'supabase_refresh',
            refreshToken: refreshed.refreshToken,
          });
        }
        if (refreshed.ok && refreshed.session?.refresh_token) {
          const nextEnvelope = setDeviceSessionCookie(res, {
            type: 'supabase',
            refreshToken: refreshed.session.refresh_token,
          });
          return res.json({
            authenticated: true,
            type: 'supabase',
            session: refreshed.session,
            ...(isNative ? { deviceEnvelope: nextEnvelope } : {}),
          });
        }
        if (refreshed.invalid) {
          clearDeviceSessionCookie(res);
          return res.json({ authenticated: false });
        }
        // Transient upstream failure — keep device cookie intact
        return res.status(503).json({
          authenticated: false,
          transient: true,
          error: 'Tạm thời chưa kết nối được máy chủ xác thực.',
        });
      }

      clearDeviceSessionCookie(res);
      return res.json({ authenticated: false });
    } catch (err) {
      handleError(res, err, 'Không thể khôi phục phiên đăng nhập.');
    }
  });

  // Clear HttpOnly device session cookie on explicit sign-out
  router.post('/auth/logout', sessionLimiter, requireCookieCsrfCheck, (_req, res) => {
    clearDeviceSessionCookie(res);
    res.json({ ok: true });
  });

  router.post('/stats/play', (req, res) => {
    const token = extractBearer(req);
    const payload = verifySessionToken(token);
    if (!payload?.sub) {
      return res.status(401).json({ error: 'Unauthorized' });
    }
    const { trackId, duration, title, artist, thumbnail } = req.body || {};
    if (!trackId || typeof trackId !== 'string') {
      return res.status(400).json({ error: 'Invalid trackId' });
    }
    recordLocalPlay({ userId: payload.sub, trackId, duration, title, artist, thumbnail });
    return res.json({ ok: true });
  });

  // Record authenticated user presence & latest activity (readable only by Admin)
  router.post('/activity/heartbeat', requireAuthenticatedUser, (req, res) => {
    try {
      const { action, view, isPlaying, track, roomCode, roomName, offline, fullName } =
        req.body || {};
      recordUserActivity({
        userId: req.authUser.id,
        email: req.authUser.email || '',
        fullName: typeof fullName === 'string' ? fullName : '',
        action,
        view,
        isPlaying: Boolean(isPlaying),
        track: track || null,
        roomCode: roomCode || null,
        roomName: roomName || null,
        offline: Boolean(offline),
      });
      return res.json({ ok: true });
    } catch (err) {
      return handleError(res, err, 'Không thể ghi nhận hoạt động.');
    }
  });

  /* ----------------------- Protected Admin Endpoints --------------------- */

  // Strictly Admin-only: view live Online/Offline status, current track & recent activity logs
  router.get('/admin/activity', requireAdmin, async (_req, res) => {
    try {
      const data = await listUserActivityLogs();
      return res.json(data);
    } catch (err) {
      return handleError(res, err, 'Không tải được nhật ký hoạt động người dùng.');
    }
  });

  router.get('/admin/diagnostics', requireAdmin, (_req, res) => {
    if (typeof getDiagnostics !== 'function') {
      return res.json({ ok: true });
    }
    return res.json(getDiagnostics());
  });

  router.get('/admin/server-health', requireAdmin, async (_req, res) => {
    try {
      if (typeof getServerHealth !== 'function') {
        return res.json({ ok: true, status: 'healthy' });
      }
      const data = await getServerHealth();
      return res.json(data);
    } catch (err) {
      return handleError(res, err, 'Không thể đọc thông số sức khỏe máy chủ.');
    }
  });

  router.patch('/admin/server-health/power-config', requireAdmin, async (req, res) => {
    try {
      const { pricePerKwhVnd, systemOverheadWatts } = req.body || {};
      const energySummary = await updatePowerConfig({
        pricePerKwhVnd,
        systemOverheadWatts,
      });
      return res.json({ ok: true, energySummary });
    } catch (err) {
      return handleError(res, err, 'Không thể cập nhật cấu hình tính tiền điện.');
    }
  });

  router.get('/admin/dashboard', requireAdmin, async (_req, res) => {
    try {
      const data = await getAdminDashboardData();
      res.json(data);
    } catch (err) {
      handleError(res, err, 'Không tải được dữ liệu Dashboard.');
    }
  });

  router.post('/admin/sync', requireAdmin, async (_req, res) => {
    try {
      const result = await syncWithDatabase();
      res.json(result);
    } catch (err) {
      handleError(res, err, 'Không đồng bộ được dữ liệu từ database.');
    }
  });

  router.get('/admin/users', requireAdmin, async (_req, res) => {
    try {
      const users = await listAllUsersWithStats();
      res.json({ users });
    } catch (err) {
      handleError(res, err, 'Không tải được danh sách người dùng.');
    }
  });

  router.post('/admin/users', requireAdmin, async (req, res) => {
    try {
      const { email, fullName, password, role } = req.body || {};
      const user = await createManagedUser({ email, fullName, password, role });
      res.status(201).json({ user });
    } catch (err) {
      handleError(res, err, 'Không tạo được tài khoản người dùng.');
    }
  });

  router.patch('/admin/users/:id', requireAdmin, async (req, res) => {
    try {
      const { email, fullName, role, status } = req.body || {};
      const user = await updateManagedUser(req.params.id, {
        email,
        fullName,
        role,
        status,
      });
      res.json({ user });
    } catch (err) {
      handleError(res, err, 'Không cập nhật được thông tin người dùng.');
    }
  });

  router.post('/admin/users/:id/password', requireAdmin, async (req, res) => {
    try {
      const { password } = req.body || {};
      const result = await resetManagedUserPassword(req.params.id, password);
      res.json(result);
    } catch (err) {
      handleError(res, err, 'Không cập nhật được mật khẩu.');
    }
  });

  router.delete('/admin/users/:id', requireAdmin, async (req, res) => {
    try {
      if (req.admin?.sub === req.params.id || req.admin?.id === req.params.id) {
        return res.status(400).json({ error: 'Không thể tự xóa tài khoản đang đăng nhập.' });
      }
      const result = await deleteManagedUser(req.params.id);
      res.json(result);
    } catch (err) {
      handleError(res, err, 'Không xóa được người dùng.');
    }
  });

  router.post('/admin/requests/:id/approve', requireAdmin, async (req, res) => {
    try {
      const user = await approveUserRequest(req.params.id);
      res.json({ ok: true, user });
    } catch (err) {
      handleError(res, err, 'Không duyệt được yêu cầu.');
    }
  });

  router.post('/admin/requests/:id/reject', requireAdmin, async (req, res) => {
    try {
      const { reason } = req.body || {};
      const user = await rejectUserRequest(req.params.id, reason);
      res.json({ ok: true, user });
    } catch (err) {
      handleError(res, err, 'Không từ chối được yêu cầu.');
    }
  });

  /* -------------------- Admin Announcement Management -------------------- */

  router.get('/admin/announcements', requireAdmin, async (_req, res) => {
    try {
      const result = await listAdminAnnouncements();
      res.json(result);
    } catch (err) {
      handleError(res, err, 'Không tải được danh sách thông báo.');
    }
  });

  router.post('/admin/announcements', requireAdmin, async (req, res) => {
    try {
      const { title, message, level, targetUserId } = req.body || {};
      const announcement = await createAdminAnnouncement({
        title,
        message,
        level,
        targetUserId,
        createdBy: req.admin?.username || req.admin?.email || 'Admin',
      });
      res.status(201).json({ announcement });
    } catch (err) {
      handleError(res, err, 'Không tạo được thông báo.');
    }
  });

  router.patch('/admin/announcements/:id', requireAdmin, async (req, res) => {
    try {
      const { title, message, level, isActive } = req.body || {};
      const announcement = await updateAdminAnnouncement(req.params.id, {
        title,
        message,
        level,
        isActive,
      });
      res.json({ announcement });
    } catch (err) {
      handleError(res, err, 'Không cập nhật được thông báo.');
    }
  });

  router.delete('/admin/announcements/:id', requireAdmin, async (req, res) => {
    try {
      const result = await deleteAdminAnnouncement(req.params.id);
      res.json(result);
    } catch (err) {
      handleError(res, err, 'Không xóa được thông báo.');
    }
  });

  // Admin-only interactive 3D Wrap-Up preview endpoint (testing before public year-end release)
  router.get('/admin/wrap-up/preview', requireAdmin, async (req, res) => {
    try {
      const rawYear = req.query.year;
      const year = rawYear === 'all' ? 'all' : Number(rawYear) || new Date().getFullYear();
      const targetUserId = typeof req.query.userId === 'string' ? req.query.userId : 'me';
      const result = await getAdminWrapUpPreview({
        year,
        targetUserId,
        adminIdentity: req.admin || null,
      });
      res.json(result);
    } catch (err) {
      handleError(res, err, 'Không tải được dữ liệu Wrap-Up.');
    }
  });

  // 1-click Year-End Wrap-Up broadcast (personalized per user from listening history)
  router.post('/admin/wrap-up/send', requireAdmin, async (req, res) => {
    try {
      const { year, targetUserId } = req.body || {};
      const result = await sendYearlyWrapUp({
        year: year ?? new Date().getFullYear(),
        targetUserId: targetUserId || 'all',
        createdBy: req.admin?.username || req.admin?.email || 'Admin',
      });
      res.status(201).json(result);
    } catch (err) {
      handleError(res, err, 'Không gửi được tổng kết Wrap-Up.');
    }
  });

  /* ------------------- Authenticated User Announcements ------------------ */

  // Lightweight public broadcast feed (global target_user_id=null only) used by
  // Android background JobScheduler fallback when the short-lived JWT has expired.
  router.get('/announcements/public', async (_req, res) => {
    try {
      const announcements = await listPublicBroadcastAnnouncements();
      return res.json({ announcements });
    } catch (err) {
      return handleError(res, err, 'Không tải được thông báo chung.');
    }
  });

  router.get('/announcements/unread', requireAuthenticatedUser, async (req, res) => {
    try {
      if (req.authUser.isCustomAdmin) {
        return res.json({ announcements: [] });
      }
      const announcements = await listUnreadAnnouncementsForUser(req.authUser.id);
      return res.json({ announcements });
    } catch (err) {
      return handleError(res, err, 'Không tải được thông báo mới.');
    }
  });

  router.post('/announcements/:id/read', requireAuthenticatedUser, async (req, res) => {
    try {
      const result = await markAnnouncementAsRead({
        announcementId: req.params.id,
        userId: req.authUser.id,
      });
      return res.json(result);
    } catch (err) {
      return handleError(res, err, 'Không lưu được trạng thái đã đọc.');
    }
  });

  return router;
}
