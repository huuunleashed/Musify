import express, { Router } from 'express';
import { existsSync, mkdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { verifySupabaseUserToken, verifySessionToken } from '../lib/adminStore.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = dirname(__filename);
const AVATARS_DIR = resolve(
  process.env.AVATARS_DIR || join(__dirname, '..', '..', 'data', 'avatars')
);

const SAFE_ID_RE = /^[a-zA-Z0-9_-]{4,80}$/;
const EXT_MAP = {
  'image/webp': 'webp',
  'image/jpeg': 'jpg',
  'image/png': 'png',
};
const MIME_MAP = {
  webp: 'image/webp',
  jpg: 'image/jpeg',
  png: 'image/png',
};

function ensureAvatarsDir() {
  if (!existsSync(AVATARS_DIR)) {
    mkdirSync(AVATARS_DIR, { recursive: true });
  }
}

function findExistingAvatar(userId) {
  for (const ext of ['webp', 'jpg', 'png']) {
    const filePath = join(AVATARS_DIR, `${userId}.${ext}`);
    if (existsSync(filePath)) return { filePath, ext };
  }
  return null;
}

function clearExistingAvatars(userId) {
  for (const ext of ['webp', 'jpg', 'png']) {
    const filePath = join(AVATARS_DIR, `${userId}.${ext}`);
    if (existsSync(filePath)) {
      try {
        unlinkSync(filePath);
      } catch {
        // ignore
      }
    }
  }
}

async function resolveAuthenticatedUserId(req) {
  const header = req.headers.authorization || '';
  if (!header.startsWith('Bearer ')) return null;
  const token = header.slice(7).trim();
  if (!token) return null;

  // 1. Custom session token
  const custom = verifySessionToken(token);
  if (custom?.sub && SAFE_ID_RE.test(String(custom.sub))) {
    return String(custom.sub);
  }

  // 2. Real Supabase access token
  const sb = await verifySupabaseUserToken(token);
  if (sb?.verified && sb.user?.id && SAFE_ID_RE.test(String(sb.user.id))) {
    return String(sb.user.id);
  }
  return null;
}

export function createAvatarRouter() {
  const router = Router();
  const largeJson = express.json({ limit: '512kb' });

  // GET /api/avatars/:userId/meta — always 200 so browser DevTools never logs a 404 when unset
  router.get('/avatars/:userId/meta', (req, res) => {
    const userId = String(req.params.userId || '').trim();
    if (!SAFE_ID_RE.test(userId)) {
      return res.json({ exists: false, avatarUrl: null });
    }
    const found = findExistingAvatar(userId);
    if (!found) {
      return res.json({ exists: false, avatarUrl: null });
    }
    return res.json({
      exists: true,
      avatarUrl: `/api/avatars/${encodeURIComponent(userId)}`,
    });
  });

  // GET /api/avatars/:userId
  router.get('/avatars/:userId', (req, res) => {
    const userId = String(req.params.userId || '').trim();
    if (!SAFE_ID_RE.test(userId)) {
      return res.status(400).end();
    }
    const found = findExistingAvatar(userId);
    if (!found) {
      return res.status(404).end();
    }
    res.setHeader('Content-Type', MIME_MAP[found.ext] || 'image/webp');
    res.setHeader('Cache-Control', 'public, max-age=300');
    return res.sendFile(found.filePath);
  });

  // PUT /api/profile/avatar  { dataUrl: "data:image/webp;base64,..." }
  router.put('/profile/avatar', largeJson, async (req, res) => {
    const userId = await resolveAuthenticatedUserId(req);
    if (!userId) {
      return res.status(401).json({ error: 'Vui lòng đăng nhập lại để cập nhật ảnh đại diện.' });
    }

    const dataUrl = String(req.body?.dataUrl || '').trim();
    const m = dataUrl.match(/^data:(image\/(?:webp|jpeg|png));base64,([A-Za-z0-9+/=]+)$/);
    if (!m) {
      return res.status(400).json({ error: 'Định dạng ảnh không hợp lệ.' });
    }

    const ext = EXT_MAP[m[1]];
    const buf = Buffer.from(m[2], 'base64');
    if (buf.length === 0 || buf.length > 350 * 1024) {
      return res.status(400).json({ error: 'Ảnh quá lớn (tối đa 350 KB sau khi nén).' });
    }

    ensureAvatarsDir();
    clearExistingAvatars(userId);
    writeFileSync(join(AVATARS_DIR, `${userId}.${ext}`), buf);

    return res.json({
      ok: true,
      avatarUrl: `/api/avatars/${encodeURIComponent(userId)}?v=${Date.now()}`,
    });
  });

  // DELETE /api/profile/avatar
  router.delete('/profile/avatar', async (req, res) => {
    const userId = await resolveAuthenticatedUserId(req);
    if (!userId) {
      return res.status(401).json({ error: 'Vui lòng đăng nhập lại.' });
    }
    clearExistingAvatars(userId);
    return res.json({ ok: true });
  });

  return router;
}
