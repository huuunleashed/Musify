import crypto from 'node:crypto';
import {
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  writeFileSync,
} from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = dirname(__filename);

const DEFAULT_DATA_DIR = resolve(__dirname, '..', '..', 'data');
const DATA_DIR = resolve(process.env.ADMIN_DATA_DIR || DEFAULT_DATA_DIR);
const AVATARS_DIR = resolve(process.env.AVATARS_DIR || join(DEFAULT_DATA_DIR, 'avatars'));
const STORE_PATH = join(DATA_DIR, 'admin-store.json');

const SAFE_AVATAR_ID_RE = /^[a-zA-Z0-9_-]{4,80}$/;

function resolveUserAvatarUrl(userId, profile = null, authUser = null) {
  const id = String(userId || '').trim();
  if (id && SAFE_AVATAR_ID_RE.test(id)) {
    for (const ext of ['webp', 'jpg', 'png']) {
      if (existsSync(join(AVATARS_DIR, `${id}.${ext}`))) {
        return `/api/avatars/${encodeURIComponent(id)}`;
      }
    }
  }
  const fallback = profile?.avatar_url || authUser?.user_metadata?.avatar_url || null;
  return typeof fallback === 'string' && fallback.trim() ? fallback.trim() : null;
}

export const ADMIN_USERNAME = (process.env.ADMIN_USERNAME || 'admin').trim();
const SESSION_TTL_SEC = 24 * 60 * 60; // 24 hours
export const DEVICE_SESSION_TTL_SEC = 180 * 24 * 60 * 60; // 180 days sliding device login

// Ephemeral fallback secret kept strictly in process memory (never written to disk)
const FALLBACK_SIGNING_SECRET = crypto.randomBytes(32).toString('hex');

function getSigningSecret() {
  return (
    process.env.ADMIN_SESSION_SECRET ||
    process.env.JWT_SECRET ||
    FALLBACK_SIGNING_SECRET
  );
}

function getSupabaseConfig() {
  const url = (
    process.env.SUPABASE_URL ||
    process.env.VITE_SUPABASE_URL ||
    ''
  )
    .trim()
    .replace(/\/+$/, '');
  const serviceKey = (
    process.env.SUPABASE_SERVICE_ROLE_KEY ||
    process.env.SERVICE_ROLE_KEY ||
    ''
  ).trim();
  if (!url || !serviceKey) return null;
  return { url, serviceKey };
}

export function isSupabaseAdminEnabled() {
  return Boolean(getSupabaseConfig());
}

export function getAdminDbStatus() {
  const cfg = getSupabaseConfig();
  let host = null;
  if (cfg?.url) {
    try {
      host = new URL(cfg.url).host;
    } catch {
      host = null;
    }
  }
  return {
    mode: cfg ? 'supabase' : 'local',
    supabaseConfigured: Boolean(cfg),
    supabaseHost: host,
  };
}

/* -------------------------- Password hashing -------------------------- */

function hashPassword(password) {
  const salt = crypto.randomBytes(16).toString('hex');
  const derived = crypto.scryptSync(password, salt, 64).toString('hex');
  return `scrypt$${salt}$${derived}`;
}

function verifyPasswordHash(password, storedHash) {
  if (typeof password !== 'string' || typeof storedHash !== 'string') return false;
  const parts = storedHash.split('$');
  if (parts.length !== 3 || parts[0] !== 'scrypt') return false;
  const [, salt, hex] = parts;
  try {
    const derived = crypto.scryptSync(password, salt, 64);
    const expected = Buffer.from(hex, 'hex');
    if (derived.length !== expected.length) return false;
    return crypto.timingSafeEqual(derived, expected);
  } catch {
    return false;
  }
}

function timingSafeTextEqual(a, b) {
  const digestA = crypto.createHash('sha256').update(String(a)).digest();
  const digestB = crypto.createHash('sha256').update(String(b)).digest();
  return crypto.timingSafeEqual(digestA, digestB);
}

/* ---------------------------- Token signing --------------------------- */

function b64urlEncode(input) {
  return Buffer.from(input).toString('base64url');
}

function b64urlDecode(input) {
  return Buffer.from(input, 'base64url').toString('utf8');
}

export function signSessionToken(payload, ttlSec = SESSION_TTL_SEC) {
  const now = Math.floor(Date.now() / 1000);
  const body = {
    ...payload,
    iat: now,
    exp: now + ttlSec,
  };
  const encoded = b64urlEncode(JSON.stringify(body));
  const sig = crypto
    .createHmac('sha256', getSigningSecret())
    .update(encoded)
    .digest('base64url');
  return `${encoded}.${sig}`;
}

export function verifySessionToken(token) {
  if (typeof token !== 'string' || !token.includes('.')) return null;
  const parts = token.split('.');
  if (parts.length !== 2) return null;
  const [encoded, sig] = parts;
  const expectedSig = crypto
    .createHmac('sha256', getSigningSecret())
    .update(encoded)
    .digest('base64url');

  const sigBuf = Buffer.from(sig);
  const expBuf = Buffer.from(expectedSig);
  if (sigBuf.length !== expBuf.length || !crypto.timingSafeEqual(sigBuf, expBuf)) {
    return null;
  }

  try {
    const payload = JSON.parse(b64urlDecode(encoded));
    const now = Math.floor(Date.now() / 1000);
    if (!payload.exp || payload.exp < now) return null;
    return payload;
  } catch {
    return null;
  }
}

function getDeviceCookieKey() {
  return crypto
    .createHash('sha256')
    .update(`musify-device-session-v1:${getSigningSecret()}`)
    .digest();
}

export function encryptDeviceSession(payload, ttlSec = DEVICE_SESSION_TTL_SEC) {
  const now = Math.floor(Date.now() / 1000);
  const body = JSON.stringify({
    ...payload,
    iat: now,
    exp: now + ttlSec,
  });
  const iv = crypto.randomBytes(12);
  const cipher = crypto.createCipheriv('aes-256-gcm', getDeviceCookieKey(), iv);
  const encrypted = Buffer.concat([cipher.update(body, 'utf8'), cipher.final()]);
  const tag = cipher.getAuthTag();
  return `${iv.toString('base64url')}.${tag.toString('base64url')}.${encrypted.toString('base64url')}`;
}

export function decryptDeviceSession(rawCookie) {
  if (typeof rawCookie !== 'string' || rawCookie.length < 20 || rawCookie.length > 8192) {
    return null;
  }
  const parts = rawCookie.split('.');
  if (parts.length !== 3) return null;
  try {
    const [ivB64, tagB64, dataB64] = parts;
    const iv = Buffer.from(ivB64, 'base64url');
    const tag = Buffer.from(tagB64, 'base64url');
    const data = Buffer.from(dataB64, 'base64url');
    if (iv.length !== 12 || tag.length !== 16 || data.length === 0) return null;
    const decipher = crypto.createDecipheriv('aes-256-gcm', getDeviceCookieKey(), iv);
    decipher.setAuthTag(tag);
    const decrypted = Buffer.concat([decipher.update(data), decipher.final()]).toString('utf8');
    const parsed = JSON.parse(decrypted);
    const now = Math.floor(Date.now() / 1000);
    if (!parsed || typeof parsed !== 'object' || !parsed.exp || parsed.exp < now) {
      return null;
    }
    return parsed;
  } catch {
    return null;
  }
}

/* ------------------------ Local persistent store ---------------------- */

function defaultStore() {
  return {
    adminCredential: null,
    users: [],
    history: [],
    announcements: [],
    announcementReads: [],
    userActivity: {},
  };
}

let cachedStore = null;

function loadStore() {
  if (cachedStore) return cachedStore;
  try {
    if (existsSync(STORE_PATH)) {
      const parsed = JSON.parse(readFileSync(STORE_PATH, 'utf8'));
      cachedStore = {
        adminCredential: parsed.adminCredential || null,
        users: Array.isArray(parsed.users) ? parsed.users : [],
        history: Array.isArray(parsed.history) ? parsed.history : [],
        announcements: Array.isArray(parsed.announcements) ? parsed.announcements : [],
        announcementReads: Array.isArray(parsed.announcementReads)
          ? parsed.announcementReads
          : [],
        userActivity:
          parsed.userActivity && typeof parsed.userActivity === 'object' && !Array.isArray(parsed.userActivity)
            ? parsed.userActivity
            : {},
      };
      return cachedStore;
    }
  } catch {
    // Fall through to clean store
  }
  cachedStore = defaultStore();
  return cachedStore;
}

function saveStore(store) {
  cachedStore = store;
  mkdirSync(DATA_DIR, { recursive: true, mode: 0o700 });
  const tmpPath = `${STORE_PATH}.${process.pid}.${Date.now()}.tmp`;
  writeFileSync(tmpPath, JSON.stringify(store, null, 2), { mode: 0o600 });
  renameSync(tmpPath, STORE_PATH);
}

/* ----------------------- Admin credential logic ----------------------- */

export function getAdminBootstrapStatus() {
  const envConfigured = Boolean((process.env.ADMIN_PASSWORD || '').trim());
  const store = loadStore();
  const hasClaimed = Boolean(store.adminCredential?.passwordHash);
  return {
    needsSetup: !envConfigured && !hasClaimed,
    mode: isSupabaseAdminEnabled() ? 'supabase' : 'local',
  };
}

export function bootstrapAdminPassword(username, password) {
  const status = getAdminBootstrapStatus();
  if (!status.needsSetup) {
    const err = new Error('Tài khoản quản trị đã được thiết lập trước đó.');
    err.statusCode = 409;
    throw err;
  }
  if (
    typeof username !== 'string' ||
    username.trim().toLowerCase() !== ADMIN_USERNAME.toLowerCase()
  ) {
    const err = new Error('Tên tài khoản quản trị không hợp lệ.');
    err.statusCode = 400;
    throw err;
  }
  if (typeof password !== 'string' || password.length < 8) {
    const err = new Error('Mật khẩu Admin cần ít nhất 8 ký tự.');
    err.statusCode = 400;
    throw err;
  }

  const store = loadStore();
  store.adminCredential = {
    username: ADMIN_USERNAME,
    passwordHash: hashPassword(password),
    claimedAt: new Date().toISOString(),
  };
  saveStore(store);

  return createAdminAuthResult();
}

function createAdminAuthResult() {
  const user = {
    id: `admin:${ADMIN_USERNAME}`,
    email: `${ADMIN_USERNAME.toLowerCase()}@admin.musify.local`,
    user_name: ADMIN_USERNAME,
    full_name: ADMIN_USERNAME,
    role: 'admin',
    isCustomAdmin: true,
  };
  const token = signSessionToken({
    sub: user.id,
    username: ADMIN_USERNAME,
    role: 'admin',
    kind: 'admin',
  });
  return { token, user };
}

export function verifyAdminLogin(username, password) {
  if (typeof username !== 'string' || typeof password !== 'string') {
    return null;
  }
  if (username.trim().toLowerCase() !== ADMIN_USERNAME.toLowerCase()) {
    return null;
  }

  const envPassword = (process.env.ADMIN_PASSWORD || '').trim();
  if (envPassword) {
    if (!timingSafeTextEqual(password, envPassword)) return null;
    return createAdminAuthResult();
  }

  const store = loadStore();
  if (!store.adminCredential?.passwordHash) {
    const err = new Error('ADMIN_NEEDS_SETUP');
    err.statusCode = 428;
    err.code = 'ADMIN_NEEDS_SETUP';
    throw err;
  }

  if (!verifyPasswordHash(password, store.adminCredential.passwordHash)) {
    return null;
  }
  return createAdminAuthResult();
}

export function restoreAdminSession(username) {
  if (
    typeof username !== 'string' ||
    username.trim().toLowerCase() !== ADMIN_USERNAME.toLowerCase()
  ) {
    return null;
  }
  return createAdminAuthResult();
}

/* --------------------- Supabase Admin REST helpers -------------------- */

async function sbFetch(path, { method = 'GET', body, headers = {} } = {}) {
  const cfg = getSupabaseConfig();
  if (!cfg) {
    throw new Error('Supabase Admin chưa được cấu hình.');
  }

  const res = await fetch(`${cfg.url}${path}`, {
    method,
    headers: {
      apikey: cfg.serviceKey,
      Authorization: `Bearer ${cfg.serviceKey}`,
      ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}),
      ...headers,
    },
    ...(body !== undefined ? { body: JSON.stringify(body) } : {}),
  });

  const text = await res.text();
  let json = null;
  if (text) {
    try {
      json = JSON.parse(text);
    } catch {
      json = { raw: text };
    }
  }

  if (!res.ok) {
    const msg =
      json?.msg ||
      json?.error_description ||
      json?.message ||
      json?.error ||
      `Supabase Admin error (${res.status})`;
    const err = new Error(msg);
    err.statusCode = res.status;
    throw err;
  }

  return json;
}

export async function verifySupabaseAdminBearer(token) {
  const cfg = getSupabaseConfig();
  if (!cfg || !token) return null;

  try {
    const res = await fetch(`${cfg.url}/auth/v1/user`, {
      headers: {
        apikey: cfg.serviceKey,
        Authorization: `Bearer ${token}`,
      },
    });
    if (!res.ok) return null;
    const user = await res.json();
    if (!user?.id) return null;

    if (user.app_metadata?.role === 'admin') {
      return { id: user.id, email: user.email, role: 'admin', kind: 'supabase-admin' };
    }

    const profiles = await sbFetch(
      `/rest/v1/profiles?select=id,role,email,full_name&id=eq.${encodeURIComponent(user.id)}`
    );
    const profile = Array.isArray(profiles) ? profiles[0] : null;
    if (profile?.role === 'admin') {
      return { id: user.id, email: user.email, role: 'admin', kind: 'supabase-admin' };
    }
    return null;
  } catch {
    return null;
  }
}

export async function verifySupabaseUserToken(accessToken) {
  const cfg = getSupabaseConfig();
  if (!cfg) {
    return { skipped: true, verified: true };
  }
  if (!accessToken || typeof accessToken !== 'string') {
    return { verified: false };
  }
  try {
    const res = await fetch(`${cfg.url}/auth/v1/user`, {
      headers: {
        apikey: cfg.serviceKey,
        Authorization: `Bearer ${accessToken}`,
      },
    });
    if (!res.ok) return { verified: false };
    const user = await res.json();
    if (!user?.id) return { verified: false };
    const status = deriveSupabaseUserStatus(user);
    if (status !== 'approved') return { verified: false };
    return { verified: true, user };
  } catch {
    return { verified: false };
  }
}

export async function refreshSupabaseSessionWithToken(refreshToken) {
  if (!refreshToken || typeof refreshToken !== 'string') {
    return { ok: false, invalid: true };
  }
  const cfg = getSupabaseConfig();
  if (!cfg) {
    // Preview / local mode without backend Supabase service key: let client refresh directly.
    return { ok: true, clientRefreshRequired: true, refreshToken };
  }
  try {
    const res = await fetch(`${cfg.url}/auth/v1/token?grant_type=refresh_token`, {
      method: 'POST',
      headers: {
        apikey: cfg.serviceKey,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({ refresh_token: refreshToken }),
    });
    const data = await res.json().catch(() => null);
    if (!res.ok) {
      const invalid = res.status === 400 || res.status === 401 || res.status === 403;
      return { ok: false, invalid };
    }
    if (!data?.access_token || !data?.refresh_token || !data?.user?.id) {
      return { ok: false, invalid: true };
    }
    const status = deriveSupabaseUserStatus(data.user);
    if (status !== 'approved') {
      return { ok: false, invalid: true };
    }
    return { ok: true, session: data };
  } catch {
    // Transient network error: preserve device cookie so next wake retries cleanly.
    return { ok: false, invalid: false };
  }
}

function deriveSupabaseUserStatus(u) {
  const metaStatus = u.app_metadata?.approval_status;
  if (metaStatus === 'pending' || metaStatus === 'rejected' || metaStatus === 'suspended') {
    return metaStatus;
  }
  if (u.banned_until && new Date(u.banned_until).getTime() > Date.now()) {
    return 'suspended';
  }
  return 'approved';
}

/**
 * Paginate through ALL users in Supabase GoTrue `auth.users` so pre-existing
 * registered accounts are never truncated even if GoTrue clamps `per_page`.
 */
async function listAllSupabaseAuthUsers() {
  const perPage = 200;
  const maxPages = 50; // up to 10,000 users
  const all = [];
  const seen = new Set();

  for (let page = 1; page <= maxPages; page += 1) {
    const data = await sbFetch(`/auth/v1/admin/users?page=${page}&per_page=${perPage}`);
    const batch = Array.isArray(data?.users) ? data.users : [];
    for (const u of batch) {
      if (u?.id && !seen.has(u.id)) {
        seen.add(u.id);
        all.push(u);
      }
    }
    if (batch.length < perPage) break;
  }

  return all;
}

/**
 * Paginate through ALL rows in `public.profiles` via PostgREST.
 */
async function fetchAllSupabaseProfiles() {
  const pageSize = 1000;
  const maxPages = 20;
  const all = [];

  for (let page = 0; page < maxPages; page += 1) {
    const offset = page * pageSize;
    const rows = await sbFetch(
      `/rest/v1/profiles?select=id,email,full_name,role,created_at&order=created_at.desc&limit=${pageSize}&offset=${offset}`
    ).catch(() => []);
    if (!Array.isArray(rows) || rows.length === 0) break;
    all.push(...rows);
    if (rows.length < pageSize) break;
  }

  return all;
}

/**
 * Paginate through `public.history` in 1000-row chunks so total songs and total
 * listening hours include every historical play in the database.
 */
async function fetchSupabaseHistoryRows() {
  const pageSize = 1000;
  const maxPages = 50; // up to 50,000 plays
  const all = [];

  for (let page = 0; page < maxPages; page += 1) {
    const offset = page * pageSize;
    try {
      const rows = await sbFetch(
        `/rest/v1/history?select=user_id,track_id,title,artist,thumbnail,duration,played_at&order=played_at.desc&limit=${pageSize}&offset=${offset}`
      );
      if (!Array.isArray(rows) || rows.length === 0) break;
      all.push(...rows);
      if (rows.length < pageSize) break;
    } catch {
      break;
    }
  }

  return all;
}

async function listSupabaseUsersAndProfiles({ backfillMissingProfiles = false } = {}) {
  const [authUsers, profiles] = await Promise.all([
    listAllSupabaseAuthUsers(),
    fetchAllSupabaseProfiles(),
  ]);

  const profileMap = new Map(profiles.map((p) => [p.id, p]));
  const missingProfiles = [];

  const merged = authUsers.map((u) => {
    const profile = profileMap.get(u.id);
    const status = deriveSupabaseUserStatus(u);
    const email = u.email || profile?.email || '';
    const fullName =
      profile?.full_name ||
      u.user_metadata?.full_name ||
      (email ? email.split('@')[0] : '');
    const role = profile?.role || u.app_metadata?.role || 'user';

    if (backfillMissingProfiles && (!profile || !profile.email || !profile.full_name)) {
      missingProfiles.push({
        id: u.id,
        email,
        full_name: fullName,
        role,
      });
    }

    return {
      id: u.id,
      email,
      fullName,
      avatarUrl: resolveUserAvatarUrl(u.id, profile, u),
      role,
      status,
      note: u.user_metadata?.approval_note || '',
      rejectReason: u.app_metadata?.reject_reason || '',
      createdAt: u.created_at || profile?.created_at || null,
      lastSignInAt: u.last_sign_in_at || null,
    };
  });

  let backfilledProfiles = 0;
  if (backfillMissingProfiles && missingProfiles.length > 0) {
    try {
      await sbFetch('/rest/v1/profiles?on_conflict=id', {
        method: 'POST',
        headers: { Prefer: 'resolution=merge-duplicates,return=minimal' },
        body: missingProfiles,
      });
      backfilledProfiles = missingProfiles.length;
    } catch {
      // Best-effort backfill; ignore if profiles table has custom constraints
    }
  }

  return { users: merged, backfilledProfiles };
}

async function upsertSupabaseProfile({ id, email, fullName, role }) {
  await sbFetch('/rest/v1/profiles?on_conflict=id', {
    method: 'POST',
    headers: { Prefer: 'resolution=merge-duplicates,return=minimal' },
    body: {
      id,
      email,
      full_name: fullName,
      role: role || 'user',
    },
  }).catch(() => {
    // Profile trigger already creates row; ignore if table lacks optional policies
  });
}

/* --------------------- Unified Business Operations -------------------- */

export function validateEmail(email) {
  if (typeof email !== 'string') return null;
  const normalized = email.trim().toLowerCase();
  if (
    normalized.length < 5 ||
    normalized.length > 200 ||
    !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(normalized)
  ) {
    return null;
  }
  return normalized;
}

export async function submitRegistrationRequest({ email, fullName, password, note = '' }) {
  const cleanEmail = validateEmail(email);
  if (!cleanEmail) {
    const err = new Error('Email không hợp lệ.');
    err.statusCode = 400;
    throw err;
  }
  const cleanName = String(fullName || '').trim().slice(0, 120);
  if (!cleanName) {
    const err = new Error('Vui lòng nhập họ và tên.');
    err.statusCode = 400;
    throw err;
  }
  if (typeof password !== 'string' || password.length < 6 || password.length > 128) {
    const err = new Error('Mật khẩu cần từ 6 đến 128 ký tự.');
    err.statusCode = 400;
    throw err;
  }
  const cleanNote = String(note || '').trim().slice(0, 300);

  if (isSupabaseAdminEnabled()) {
    try {
      const created = await sbFetch('/auth/v1/admin/users', {
        method: 'POST',
        body: {
          email: cleanEmail,
          password,
          email_confirm: true,
          ban_duration: '876000h',
          user_metadata: {
            full_name: cleanName,
            approval_note: cleanNote,
          },
          app_metadata: {
            role: 'user',
            approval_status: 'pending',
            requested_at: new Date().toISOString(),
          },
        },
      });

      if (created?.id) {
        await upsertSupabaseProfile({
          id: created.id,
          email: cleanEmail,
          fullName: cleanName,
          role: 'user',
        });
      }

      return {
        id: created?.id,
        email: cleanEmail,
        fullName: cleanName,
        status: 'pending',
      };
    } catch (err) {
      const msg = (err.message || '').toLowerCase();
      if (msg.includes('already') || msg.includes('exists') || msg.includes('registered')) {
        const conflict = new Error(
          'Email này đã đăng ký hoặc đang chờ Admin duyệt.'
        );
        conflict.statusCode = 409;
        throw conflict;
      }
      throw err;
    }
  }

  // Local store mode
  const store = loadStore();
  const existing = store.users.find((u) => u.email === cleanEmail);
  if (existing) {
    const err = new Error(
      existing.status === 'pending'
        ? 'Email này đã gửi yêu cầu và đang chờ Admin duyệt.'
        : 'Email này đã được đăng ký.'
    );
    err.statusCode = 409;
    throw err;
  }

  const user = {
    id: crypto.randomUUID(),
    email: cleanEmail,
    fullName: cleanName,
    role: 'user',
    status: 'pending',
    note: cleanNote,
    rejectReason: '',
    passwordHash: hashPassword(password),
    createdAt: new Date().toISOString(),
    lastSignInAt: null,
  };

  store.users.push(user);
  saveStore(store);

  return {
    id: user.id,
    email: user.email,
    fullName: user.fullName,
    status: user.status,
  };
}

export async function loginLocalUser({ email, password }) {
  const cleanEmail = validateEmail(email);
  if (!cleanEmail || typeof password !== 'string') {
    const err = new Error('Email hoặc mật khẩu không đúng.');
    err.statusCode = 401;
    throw err;
  }

  const store = loadStore();
  const user = store.users.find((u) => u.email === cleanEmail);
  if (!user || !verifyPasswordHash(password, user.passwordHash)) {
    const err = new Error('Email hoặc mật khẩu không đúng.');
    err.statusCode = 401;
    throw err;
  }

  if (user.status === 'pending') {
    const err = new Error(
      'Tài khoản của bạn đang chờ Admin duyệt. Vui lòng đợi Admin xác nhận để sử dụng.'
    );
    err.statusCode = 403;
    err.code = 'PENDING_APPROVAL';
    throw err;
  }
  if (user.status === 'rejected') {
    const err = new Error(
      user.rejectReason
        ? `Yêu cầu đăng ký của bạn đã bị từ chối: ${user.rejectReason}`
        : 'Yêu cầu đăng ký của bạn đã bị Admin từ chối.'
    );
    err.statusCode = 403;
    err.code = 'REJECTED';
    throw err;
  }
  if (user.status === 'suspended') {
    const err = new Error('Tài khoản của bạn đã bị tạm khóa bởi Admin.');
    err.statusCode = 403;
    err.code = 'SUSPENDED';
    throw err;
  }

  user.lastSignInAt = new Date().toISOString();
  saveStore(store);

  const token = signSessionToken({
    sub: user.id,
    email: user.email,
    role: user.role,
    kind: 'local-user',
  });

  return {
    token,
    user: {
      id: user.id,
      email: user.email,
      full_name: user.fullName,
      user_name: user.fullName,
      role: user.role,
      created_at: user.createdAt,
      isLocalUser: true,
    },
  };
}

export function restoreLocalUserSession(userId) {
  if (!userId || typeof userId !== 'string') return null;
  const store = loadStore();
  const user = store.users.find((u) => u.id === userId);
  if (!user || user.status !== 'approved') return null;

  user.lastSignInAt = new Date().toISOString();
  saveStore(store);

  const token = signSessionToken({
    sub: user.id,
    email: user.email,
    role: user.role,
    kind: 'local-user',
  });

  return {
    token,
    user: {
      id: user.id,
      email: user.email,
      full_name: user.fullName,
      user_name: user.fullName,
      role: user.role,
      created_at: user.createdAt,
      isLocalUser: true,
    },
  };
}

// Names are kept with each play so summaries read "Lạc Trôi — Sơn Tùng M-TP"
// rather than a video id. Older rows have none; readers fall back to the id.
function playText(value, max) {
  if (typeof value !== 'string') return '';
  return value.replace(/[\u0000-\u001f\u007f]+/g, ' ').trim().slice(0, max);
}

function playThumbnail(value) {
  const text = playText(value, 500);
  return /^https:\/\//i.test(text) ? text : '';
}

export function recordLocalPlay({ userId, trackId, duration, title, artist, thumbnail }) {
  if (!userId || !trackId) return;
  const store = loadStore();
  const row = {
    user_id: String(userId),
    track_id: String(trackId),
    duration: Number.isFinite(Number(duration)) ? Math.max(0, Number(duration)) : 0,
    played_at: new Date().toISOString(),
  };
  const name = playText(title, 200);
  const credit = playText(artist, 200);
  const picture = playThumbnail(thumbnail);
  if (name) row.title = name;
  if (credit) row.artist = credit;
  if (picture) row.thumbnail = picture;
  store.history.push(row);
  if (store.history.length > 20000) {
    store.history = store.history.slice(-20000);
  }
  saveStore(store);
}

function buildListeningStats(users, historyRows) {
  const byUser = new Map();
  const globalDistinctTracks = new Set();
  let totalPlays = 0;
  let totalSeconds = 0;

  for (const row of historyRows) {
    const uid = row.user_id;
    const tid = row.track_id;
    const dur = Number(row.duration) || 0;
    const playedAt = row.played_at || null;
    totalPlays += 1;
    totalSeconds += dur;
    if (tid) globalDistinctTracks.add(tid);

    if (!uid) continue;
    let bucket = byUser.get(uid);
    if (!bucket) {
      bucket = { totalPlays: 0, totalSeconds: 0, tracks: new Set(), lastPlayedAt: null };
      byUser.set(uid, bucket);
    }
    bucket.totalPlays += 1;
    bucket.totalSeconds += dur;
    if (tid) bucket.tracks.add(tid);
    if (
      playedAt &&
      (!bucket.lastPlayedAt || new Date(playedAt).getTime() > new Date(bucket.lastPlayedAt).getTime())
    ) {
      bucket.lastPlayedAt = playedAt;
    }
  }

  const perUserStats = users.map((u) => {
    const bucket = byUser.get(u.id);
    const plays = bucket?.totalPlays || 0;
    const distinct = bucket?.tracks.size || 0;
    const seconds = bucket?.totalSeconds || 0;
    return {
      userId: u.id,
      email: u.email,
      fullName: u.fullName,
      avatarUrl: u.avatarUrl || resolveUserAvatarUrl(u.id),
      role: u.role,
      status: u.status,
      totalPlays: plays,
      distinctSongs: distinct,
      totalHours: seconds / 3600,
      lastPlayedAt: bucket?.lastPlayedAt || null,
    };
  });

  perUserStats.sort((a, b) => b.totalPlays - a.totalPlays || b.totalHours - a.totalHours);

  const approvedUsers = users.filter((u) => u.status === 'approved').length;
  const pendingRequests = users.filter((u) => u.status === 'pending').length;
  const rejectedRequests = users.filter((u) => u.status === 'rejected').length;

  return {
    ...getAdminDbStatus(),
    syncedAt: new Date().toISOString(),
    summary: {
      totalUsers: users.length,
      approvedUsers,
      pendingRequests,
      rejectedRequests,
      totalPlays,
      distinctSongs: globalDistinctTracks.size,
      totalHours: totalSeconds / 3600,
    },
    perUserStats,
  };
}

function mergeUsersWithStats(rawUsers, dashboard) {
  const statMap = new Map(dashboard.perUserStats.map((s) => [s.userId, s]));
  return rawUsers
    .map((u) => {
      const s = statMap.get(u.id);
      return {
        ...u,
        totalPlays: s?.totalPlays || 0,
        distinctSongs: s?.distinctSongs || 0,
        totalHours: s?.totalHours || 0,
        lastPlayedAt: s?.lastPlayedAt || null,
      };
    })
    .sort((a, b) => {
      const ta = a.createdAt ? new Date(a.createdAt).getTime() : 0;
      const tb = b.createdAt ? new Date(b.createdAt).getTime() : 0;
      return tb - ta;
    });
}

export async function getAdminDashboardData() {
  if (isSupabaseAdminEnabled()) {
    const [{ users }, historyRows] = await Promise.all([
      listSupabaseUsersAndProfiles({ backfillMissingProfiles: false }),
      fetchSupabaseHistoryRows(),
    ]);
    return buildListeningStats(users, historyRows);
  }

  const store = loadStore();
  const users = store.users.map(({ passwordHash: _ph, ...u }) => ({
    ...u,
    avatarUrl: u.avatarUrl || resolveUserAvatarUrl(u.id),
  }));
  return buildListeningStats(users, store.history);
}

export async function listAllUsersWithStats() {
  if (isSupabaseAdminEnabled()) {
    const [{ users }, historyRows] = await Promise.all([
      listSupabaseUsersAndProfiles({ backfillMissingProfiles: false }),
      fetchSupabaseHistoryRows(),
    ]);
    const dashboard = buildListeningStats(users, historyRows);
    return mergeUsersWithStats(users, dashboard);
  }

  const store = loadStore();
  const users = store.users.map(({ passwordHash: _ph, ...u }) => ({
    ...u,
    avatarUrl: u.avatarUrl || resolveUserAvatarUrl(u.id),
  }));
  const dashboard = buildListeningStats(users, store.history);
  return mergeUsersWithStats(users, dashboard);
}

/**
 * Full database sync: pulls every existing user from Supabase `auth.users`,
 * backfills any missing rows into `public.profiles`, and aggregates all
 * historical plays & listening hours from `public.history`.
 */
export async function syncWithDatabase() {
  if (isSupabaseAdminEnabled()) {
    const [{ users: rawUsers, backfilledProfiles }, historyRows] = await Promise.all([
      listSupabaseUsersAndProfiles({ backfillMissingProfiles: true }),
      fetchSupabaseHistoryRows(),
    ]);
    const dashboard = buildListeningStats(rawUsers, historyRows);
    const users = mergeUsersWithStats(rawUsers, dashboard);
    return {
      ok: true,
      syncedAt: dashboard.syncedAt,
      mode: dashboard.mode,
      supabaseHost: dashboard.supabaseHost,
      backfilledProfiles,
      dashboard,
      users,
    };
  }

  const store = loadStore();
  const rawUsers = store.users.map(({ passwordHash: _ph, ...u }) => u);
  const dashboard = buildListeningStats(rawUsers, store.history);
  const users = mergeUsersWithStats(rawUsers, dashboard);
  return {
    ok: true,
    syncedAt: dashboard.syncedAt,
    mode: dashboard.mode,
    supabaseHost: null,
    backfilledProfiles: 0,
    dashboard,
    users,
  };
}

export async function approveUserRequest(userId) {
  if (!userId) {
    const err = new Error('Thiếu mã người dùng.');
    err.statusCode = 400;
    throw err;
  }

  if (isSupabaseAdminEnabled()) {
    const existing = await sbFetch(`/auth/v1/admin/users/${encodeURIComponent(userId)}`);
    const nextAppMeta = {
      ...(existing?.app_metadata || {}),
      role: existing?.app_metadata?.role || 'user',
      approval_status: 'approved',
      approved_at: new Date().toISOString(),
      reject_reason: '',
    };
    const updated = await sbFetch(`/auth/v1/admin/users/${encodeURIComponent(userId)}`, {
      method: 'PUT',
      body: {
        ban_duration: 'none',
        email_confirm: true,
        app_metadata: nextAppMeta,
      },
    });
    await upsertSupabaseProfile({
      id: userId,
      email: updated?.email || existing?.email || '',
      fullName:
        updated?.user_metadata?.full_name ||
        existing?.user_metadata?.full_name ||
        existing?.email ||
        '',
      role: nextAppMeta.role,
    });
    return {
      id: userId,
      email: updated?.email || existing?.email || '',
      status: 'approved',
    };
  }

  const store = loadStore();
  const user = store.users.find((u) => u.id === userId);
  if (!user) {
    const err = new Error('Không tìm thấy yêu cầu đăng ký.');
    err.statusCode = 404;
    throw err;
  }
  user.status = 'approved';
  user.rejectReason = '';
  saveStore(store);
  const { passwordHash: _ph, ...safe } = user;
  return safe;
}

export async function rejectUserRequest(userId, reason = '') {
  if (!userId) {
    const err = new Error('Thiếu mã người dùng.');
    err.statusCode = 400;
    throw err;
  }
  const cleanReason = String(reason || '').trim().slice(0, 300);

  if (isSupabaseAdminEnabled()) {
    const existing = await sbFetch(`/auth/v1/admin/users/${encodeURIComponent(userId)}`);
    const nextAppMeta = {
      ...(existing?.app_metadata || {}),
      approval_status: 'rejected',
      reject_reason: cleanReason,
      rejected_at: new Date().toISOString(),
    };
    await sbFetch(`/auth/v1/admin/users/${encodeURIComponent(userId)}`, {
      method: 'PUT',
      body: {
        ban_duration: '876000h',
        app_metadata: nextAppMeta,
      },
    });
    return { id: userId, status: 'rejected', rejectReason: cleanReason };
  }

  const store = loadStore();
  const user = store.users.find((u) => u.id === userId);
  if (!user) {
    const err = new Error('Không tìm thấy yêu cầu đăng ký.');
    err.statusCode = 404;
    throw err;
  }
  user.status = 'rejected';
  user.rejectReason = cleanReason;
  saveStore(store);
  const { passwordHash: _ph, ...safe } = user;
  return safe;
}

export async function createManagedUser({ email, fullName, password, role = 'user' }) {
  const cleanEmail = validateEmail(email);
  if (!cleanEmail) {
    const err = new Error('Email không hợp lệ.');
    err.statusCode = 400;
    throw err;
  }
  const cleanName = String(fullName || '').trim().slice(0, 120) || cleanEmail.split('@')[0];
  if (typeof password !== 'string' || password.length < 6 || password.length > 128) {
    const err = new Error('Mật khẩu cần từ 6 đến 128 ký tự.');
    err.statusCode = 400;
    throw err;
  }
  const cleanRole = role === 'admin' ? 'admin' : 'user';

  if (isSupabaseAdminEnabled()) {
    const created = await sbFetch('/auth/v1/admin/users', {
      method: 'POST',
      body: {
        email: cleanEmail,
        password,
        email_confirm: true,
        user_metadata: { full_name: cleanName },
        app_metadata: {
          role: cleanRole,
          approval_status: 'approved',
          approved_at: new Date().toISOString(),
        },
      },
    });
    await upsertSupabaseProfile({
      id: created.id,
      email: cleanEmail,
      fullName: cleanName,
      role: cleanRole,
    });
    return {
      id: created.id,
      email: cleanEmail,
      fullName: cleanName,
      role: cleanRole,
      status: 'approved',
      createdAt: created.created_at || new Date().toISOString(),
    };
  }

  const store = loadStore();
  if (store.users.some((u) => u.email === cleanEmail)) {
    const err = new Error('Email này đã tồn tại trong hệ thống.');
    err.statusCode = 409;
    throw err;
  }
  const user = {
    id: crypto.randomUUID(),
    email: cleanEmail,
    fullName: cleanName,
    role: cleanRole,
    status: 'approved',
    note: '',
    rejectReason: '',
    passwordHash: hashPassword(password),
    createdAt: new Date().toISOString(),
    lastSignInAt: null,
  };
  store.users.push(user);
  saveStore(store);
  const { passwordHash: _ph, ...safe } = user;
  return safe;
}

export async function updateManagedUser(userId, { email, fullName, role, status }) {
  if (!userId) {
    const err = new Error('Thiếu mã người dùng.');
    err.statusCode = 400;
    throw err;
  }

  const allowedStatuses = new Set(['approved', 'pending', 'rejected', 'suspended']);
  const nextStatus = status && allowedStatuses.has(status) ? status : undefined;
  const nextRole = role === 'admin' || role === 'user' ? role : undefined;
  const nextEmail = email !== undefined ? validateEmail(email) : undefined;
  if (email !== undefined && !nextEmail) {
    const err = new Error('Email không hợp lệ.');
    err.statusCode = 400;
    throw err;
  }
  const nextName =
    fullName !== undefined ? String(fullName).trim().slice(0, 120) : undefined;

  if (isSupabaseAdminEnabled()) {
    const existing = await sbFetch(`/auth/v1/admin/users/${encodeURIComponent(userId)}`);
    const appMeta = {
      ...(existing?.app_metadata || {}),
      ...(nextRole ? { role: nextRole } : {}),
      ...(nextStatus ? { approval_status: nextStatus } : {}),
    };
    const userMeta = {
      ...(existing?.user_metadata || {}),
      ...(nextName !== undefined ? { full_name: nextName } : {}),
    };

    const payload = {
      app_metadata: appMeta,
      user_metadata: userMeta,
      ...(nextEmail ? { email: nextEmail, email_confirm: true } : {}),
    };
    if (nextStatus === 'approved') {
      payload.ban_duration = 'none';
    } else if (nextStatus === 'suspended' || nextStatus === 'pending' || nextStatus === 'rejected') {
      payload.ban_duration = '876000h';
    }

    const updated = await sbFetch(`/auth/v1/admin/users/${encodeURIComponent(userId)}`, {
      method: 'PUT',
      body: payload,
    });

    await upsertSupabaseProfile({
      id: userId,
      email: nextEmail || updated?.email || existing?.email || '',
      fullName: nextName ?? userMeta.full_name ?? '',
      role: appMeta.role || 'user',
    });

    return {
      id: userId,
      email: nextEmail || updated?.email || existing?.email || '',
      fullName: nextName ?? userMeta.full_name ?? '',
      role: appMeta.role || 'user',
      status: deriveSupabaseUserStatus(updated || existing),
    };
  }

  const store = loadStore();
  const user = store.users.find((u) => u.id === userId);
  if (!user) {
    const err = new Error('Không tìm thấy người dùng.');
    err.statusCode = 404;
    throw err;
  }
  if (nextEmail && nextEmail !== user.email) {
    if (store.users.some((u) => u.email === nextEmail && u.id !== userId)) {
      const err = new Error('Email này đã được dùng bởi tài khoản khác.');
      err.statusCode = 409;
      throw err;
    }
    user.email = nextEmail;
  }
  if (nextName !== undefined) user.fullName = nextName;
  if (nextRole) user.role = nextRole;
  if (nextStatus) user.status = nextStatus;
  saveStore(store);

  const { passwordHash: _ph, ...safe } = user;
  return safe;
}

export async function resetManagedUserPassword(userId, newPassword) {
  if (!userId) {
    const err = new Error('Thiếu mã người dùng.');
    err.statusCode = 400;
    throw err;
  }
  if (typeof newPassword !== 'string' || newPassword.length < 6 || newPassword.length > 128) {
    const err = new Error('Mật khẩu mới cần từ 6 đến 128 ký tự.');
    err.statusCode = 400;
    throw err;
  }

  if (isSupabaseAdminEnabled()) {
    await sbFetch(`/auth/v1/admin/users/${encodeURIComponent(userId)}`, {
      method: 'PUT',
      body: { password: newPassword },
    });
    return { ok: true };
  }

  const store = loadStore();
  const user = store.users.find((u) => u.id === userId);
  if (!user) {
    const err = new Error('Không tìm thấy người dùng.');
    err.statusCode = 404;
    throw err;
  }
  user.passwordHash = hashPassword(newPassword);
  saveStore(store);
  return { ok: true };
}

export async function deleteManagedUser(userId) {
  if (!userId) {
    const err = new Error('Thiếu mã người dùng.');
    err.statusCode = 400;
    throw err;
  }

  if (isSupabaseAdminEnabled()) {
    await sbFetch(`/auth/v1/admin/users/${encodeURIComponent(userId)}`, {
      method: 'DELETE',
    });
    return { ok: true };
  }

  const store = loadStore();
  const idx = store.users.findIndex((u) => u.id === userId);
  if (idx === -1) {
    const err = new Error('Không tìm thấy người dùng.');
    err.statusCode = 404;
    throw err;
  }
  store.users.splice(idx, 1);
  store.history = store.history.filter((h) => h.user_id !== userId);
  store.announcementReads = store.announcementReads.filter((r) => r.userId !== userId);
  saveStore(store);
  return { ok: true };
}

/* ------------------ Admin Announcements & Read Receipts ----------------- */

const ALLOWED_ANNOUNCEMENT_LEVELS = new Set(['info', 'update', 'warning', 'urgent']);
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function isMissingSupabaseTableError(err) {
  const status = err?.statusCode;
  const msg = String(err?.message || '').toLowerCase();
  return (
    status === 404 ||
    msg.includes('could not find the table') ||
    msg.includes('does not exist') ||
    msg.includes('pgrst205') ||
    msg.includes('42p01') ||
    msg.includes('schema cache')
  );
}

function normalizeAnnouncementRow(row) {
  return {
    id: row.id,
    title: row.title || '',
    message: row.message || '',
    level: ALLOWED_ANNOUNCEMENT_LEVELS.has(row.level) ? row.level : 'info',
    targetUserId: row.target_user_id ?? row.targetUserId ?? null,
    isActive: row.is_active !== undefined ? Boolean(row.is_active) : row.isActive !== false,
    createdBy: row.created_by ?? row.createdBy ?? ADMIN_USERNAME,
    createdAt: row.created_at ?? row.createdAt ?? new Date().toISOString(),
  };
}

function validateAnnouncementInput({ title, message, level, targetUserId }) {
  const cleanTitle = String(title || '').trim().slice(0, 160);
  if (!cleanTitle) {
    const err = new Error('Vui lòng nhập tiêu đề thông báo.');
    err.statusCode = 400;
    throw err;
  }
  const cleanMessage = String(message || '').trim().slice(0, 2000);
  if (!cleanMessage) {
    const err = new Error('Vui lòng nhập nội dung thông báo.');
    err.statusCode = 400;
    throw err;
  }
  const cleanLevel = ALLOWED_ANNOUNCEMENT_LEVELS.has(level) ? level : 'info';
  const rawTarget =
    targetUserId && targetUserId !== 'all' ? String(targetUserId).trim() : null;
  if (rawTarget && rawTarget.length > 128) {
    const err = new Error('Người nhận không hợp lệ.');
    err.statusCode = 400;
    throw err;
  }
  return { cleanTitle, cleanMessage, cleanLevel, targetUserId: rawTarget };
}

export async function listAdminAnnouncements() {
  if (isSupabaseAdminEnabled()) {
    try {
      const [rows, reads] = await Promise.all([
        sbFetch(
          '/rest/v1/admin_announcements?select=id,title,message,level,target_user_id,is_active,created_by,created_at&order=created_at.desc&limit=200'
        ),
        sbFetch(
          '/rest/v1/announcement_reads?select=announcement_id,user_id,read_at&limit=10000'
        ).catch(() => []),
      ]);
      const readsByAnnouncement = new Map();
      for (const r of Array.isArray(reads) ? reads : []) {
        if (!r?.announcement_id) continue;
        if (!readsByAnnouncement.has(r.announcement_id)) {
          readsByAnnouncement.set(r.announcement_id, []);
        }
        readsByAnnouncement.get(r.announcement_id).push({
          userId: r.user_id,
          readAt: r.read_at,
        });
      }
      return {
        storage: 'supabase',
        announcements: (Array.isArray(rows) ? rows : []).map((row) => {
          const item = normalizeAnnouncementRow(row);
          const itemReads = readsByAnnouncement.get(item.id) || [];
          return {
            ...item,
            readCount: itemReads.length,
            readUserIds: itemReads.map((r) => r.userId),
          };
        }),
      };
    } catch (err) {
      if (!isMissingSupabaseTableError(err)) {
        throw err;
      }
      // Tables not applied in Supabase yet — seamlessly use persistent local volume store.
    }
  }

  const store = loadStore();
  const readsByAnnouncement = new Map();
  for (const r of store.announcementReads) {
    if (!r?.announcementId) continue;
    if (!readsByAnnouncement.has(r.announcementId)) {
      readsByAnnouncement.set(r.announcementId, []);
    }
    readsByAnnouncement.get(r.announcementId).push(r);
  }
  const sorted = [...store.announcements]
    .sort((a, b) => new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime())
    .map((row) => {
      const item = normalizeAnnouncementRow(row);
      const itemReads = readsByAnnouncement.get(item.id) || [];
      return {
        ...item,
        readCount: itemReads.length,
        readUserIds: itemReads.map((r) => r.userId),
      };
    });
  return { storage: 'local', announcements: sorted };
}

export async function createAdminAnnouncement({
  title,
  message,
  level = 'info',
  targetUserId = null,
  createdBy = ADMIN_USERNAME,
}) {
  const { cleanTitle, cleanMessage, cleanLevel, targetUserId: cleanTarget } =
    validateAnnouncementInput({ title, message, level, targetUserId });
  const cleanCreator = String(createdBy || ADMIN_USERNAME).trim().slice(0, 120);

  if (isSupabaseAdminEnabled()) {
    if (cleanTarget && !UUID_RE.test(cleanTarget)) {
      const err = new Error('Mã người nhận không hợp lệ.');
      err.statusCode = 400;
      throw err;
    }
    try {
      const inserted = await sbFetch('/rest/v1/admin_announcements', {
        method: 'POST',
        headers: { Prefer: 'return=representation' },
        body: {
          title: cleanTitle,
          message: cleanMessage,
          level: cleanLevel,
          target_user_id: cleanTarget,
          is_active: true,
          created_by: cleanCreator,
        },
      });
      const row = Array.isArray(inserted) ? inserted[0] : inserted;
      return {
        ...normalizeAnnouncementRow(row),
        readCount: 0,
        readUserIds: [],
      };
    } catch (err) {
      if (!isMissingSupabaseTableError(err)) {
        throw err;
      }
    }
  }

  const store = loadStore();
  const created = {
    id: crypto.randomUUID(),
    title: cleanTitle,
    message: cleanMessage,
    level: cleanLevel,
    targetUserId: cleanTarget,
    isActive: true,
    createdBy: cleanCreator,
    createdAt: new Date().toISOString(),
  };
  store.announcements.unshift(created);
  if (store.announcements.length > 500) {
    const keepIds = new Set(store.announcements.slice(0, 500).map((a) => a.id));
    store.announcements = store.announcements.slice(0, 500);
    store.announcementReads = store.announcementReads.filter((r) =>
      keepIds.has(r.announcementId)
    );
  }
  saveStore(store);
  return { ...created, readCount: 0, readUserIds: [] };
}

export async function updateAdminAnnouncement(id, { title, message, level, isActive }) {
  if (!id || typeof id !== 'string') {
    const err = new Error('Thiếu mã thông báo.');
    err.statusCode = 400;
    throw err;
  }

  const patch = {};
  const sbPatch = {};
  if (title !== undefined) {
    const cleanTitle = String(title).trim().slice(0, 160);
    if (!cleanTitle) {
      const err = new Error('Tiêu đề không được để trống.');
      err.statusCode = 400;
      throw err;
    }
    patch.title = cleanTitle;
    sbPatch.title = cleanTitle;
  }
  if (message !== undefined) {
    const cleanMessage = String(message).trim().slice(0, 2000);
    if (!cleanMessage) {
      const err = new Error('Nội dung không được để trống.');
      err.statusCode = 400;
      throw err;
    }
    patch.message = cleanMessage;
    sbPatch.message = cleanMessage;
  }
  if (level !== undefined && ALLOWED_ANNOUNCEMENT_LEVELS.has(level)) {
    patch.level = level;
    sbPatch.level = level;
  }
  if (typeof isActive === 'boolean') {
    patch.isActive = isActive;
    sbPatch.is_active = isActive;
  }

  if (isSupabaseAdminEnabled() && UUID_RE.test(id)) {
    try {
      const updated = await sbFetch(
        `/rest/v1/admin_announcements?id=eq.${encodeURIComponent(id)}`,
        {
          method: 'PATCH',
          headers: { Prefer: 'return=representation' },
          body: sbPatch,
        }
      );
      const row = Array.isArray(updated) ? updated[0] : updated;
      if (!row) {
        const err = new Error('Không tìm thấy thông báo.');
        err.statusCode = 404;
        throw err;
      }
      return normalizeAnnouncementRow(row);
    } catch (err) {
      if (!isMissingSupabaseTableError(err)) {
        throw err;
      }
    }
  }

  const store = loadStore();
  const item = store.announcements.find((a) => a.id === id);
  if (!item) {
    const err = new Error('Không tìm thấy thông báo.');
    err.statusCode = 404;
    throw err;
  }
  Object.assign(item, patch);
  saveStore(store);
  return normalizeAnnouncementRow(item);
}

export async function deleteAdminAnnouncement(id) {
  if (!id || typeof id !== 'string') {
    const err = new Error('Thiếu mã thông báo.');
    err.statusCode = 400;
    throw err;
  }

  if (isSupabaseAdminEnabled() && UUID_RE.test(id)) {
    try {
      await sbFetch(`/rest/v1/admin_announcements?id=eq.${encodeURIComponent(id)}`, {
        method: 'DELETE',
        headers: { Prefer: 'return=minimal' },
      });
      return { ok: true };
    } catch (err) {
      if (!isMissingSupabaseTableError(err)) {
        throw err;
      }
    }
  }

  const store = loadStore();
  const idx = store.announcements.findIndex((a) => a.id === id);
  if (idx === -1) {
    const err = new Error('Không tìm thấy thông báo.');
    err.statusCode = 404;
    throw err;
  }
  store.announcements.splice(idx, 1);
  store.announcementReads = store.announcementReads.filter((r) => r.announcementId !== id);
  saveStore(store);
  return { ok: true };
}

export async function listUnreadAnnouncementsForUser(userId) {
  if (!userId || typeof userId !== 'string') return [];

  if (isSupabaseAdminEnabled() && UUID_RE.test(userId)) {
    try {
      const [rows, reads] = await Promise.all([
        sbFetch(
          `/rest/v1/admin_announcements?select=id,title,message,level,target_user_id,is_active,created_by,created_at&is_active=eq.true&or=(target_user_id.is.null,target_user_id.eq.${encodeURIComponent(userId)})&order=created_at.desc&limit=50`
        ),
        sbFetch(
          `/rest/v1/announcement_reads?select=announcement_id&user_id=eq.${encodeURIComponent(userId)}&limit=1000`
        ).catch(() => []),
      ]);
      const readSet = new Set(
        (Array.isArray(reads) ? reads : []).map((r) => r.announcement_id).filter(Boolean)
      );
      return (Array.isArray(rows) ? rows : [])
        .map(normalizeAnnouncementRow)
        .filter((a) => !readSet.has(a.id));
    } catch (err) {
      if (!isMissingSupabaseTableError(err)) {
        throw err;
      }
    }
  }

  const store = loadStore();
  const readSet = new Set(
    store.announcementReads
      .filter((r) => r.userId === userId)
      .map((r) => r.announcementId)
  );
  return store.announcements
    .map(normalizeAnnouncementRow)
    .filter(
      (a) =>
        a.isActive &&
        (a.targetUserId === null || a.targetUserId === userId) &&
        !readSet.has(a.id)
    )
    .sort((a, b) => new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime())
    .slice(0, 50);
}

export async function listPublicBroadcastAnnouncements() {
  if (isSupabaseAdminEnabled()) {
    try {
      const rows = await sbFetch(
        '/rest/v1/admin_announcements?select=id,title,message,level,is_active,created_at&is_active=eq.true&target_user_id=is.null&order=created_at.desc&limit=15'
      );
      return (Array.isArray(rows) ? rows : []).map((row) => ({
        id: row.id,
        title: row.title || '',
        message: row.message || '',
        level: row.level || 'info',
        createdAt: row.created_at || null,
      }));
    } catch (err) {
      if (!isMissingSupabaseTableError(err)) {
        throw err;
      }
    }
  }

  const store = loadStore();
  return store.announcements
    .map(normalizeAnnouncementRow)
    .filter((a) => a.isActive && a.targetUserId === null)
    .sort((a, b) => new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime())
    .slice(0, 15)
    .map((a) => ({
      id: a.id,
      title: a.title || '',
      message: a.message || '',
      level: a.level || 'info',
      createdAt: a.createdAt || null,
    }));
}

export async function markAnnouncementAsRead({ announcementId, userId }) {
  if (!announcementId || typeof announcementId !== 'string' || !userId || typeof userId !== 'string') {
    const err = new Error('Thông tin xác nhận đã đọc không hợp lệ.');
    err.statusCode = 400;
    throw err;
  }

  if (isSupabaseAdminEnabled() && UUID_RE.test(announcementId) && UUID_RE.test(userId)) {
    try {
      await sbFetch('/rest/v1/announcement_reads?on_conflict=announcement_id,user_id', {
        method: 'POST',
        headers: { Prefer: 'resolution=merge-duplicates,return=minimal' },
        body: {
          announcement_id: announcementId,
          user_id: userId,
          read_at: new Date().toISOString(),
        },
      });
      return { ok: true, id: announcementId };
    } catch (err) {
      if (!isMissingSupabaseTableError(err)) {
        throw err;
      }
    }
  }

  const store = loadStore();
  const exists = store.announcementReads.some(
    (r) => r.announcementId === announcementId && r.userId === userId
  );
  if (!exists) {
    store.announcementReads.push({
      announcementId,
      userId,
      readAt: new Date().toISOString(),
    });
    saveStore(store);
  }
  return { ok: true, id: announcementId };
}

/**
 * Look up a registered user by email across Supabase Auth (when enabled) or local store.
 * Returns { id, email, fullName, status } or null if not found.
 */
export async function findUserByEmail(rawEmail) {
  const cleanEmail = String(rawEmail || '').trim().toLowerCase();
  if (!cleanEmail || !cleanEmail.includes('@')) return null;

  if (isSupabaseAdminEnabled()) {
    const users = await listAllSupabaseAuthUsers();
    const match = users.find(
      (u) => String(u?.email || '').trim().toLowerCase() === cleanEmail
    );
    if (!match) return null;
    return {
      id: match.id,
      email: match.email,
      fullName: match.user_metadata?.full_name || '',
      status: match.app_metadata?.approval_status || 'approved',
    };
  }

  const store = loadStore();
  const match = (store.users || []).find(
    (u) => String(u?.email || '').trim().toLowerCase() === cleanEmail
  );
  if (!match) return null;
  return {
    id: match.id,
    email: match.email,
    fullName: match.full_name || match.fullName || '',
    status: match.status || 'approved',
  };
}

/* --------------------- User Presence & Activity Logs --------------------- */

const ONLINE_WINDOW_MS = 45 * 1000; // 45s without heartbeat -> offline
const MAX_USER_ACTIVITY_LOGS = 25;
let lastActivityDiskSaveMs = 0;

function sanitizeActivityText(value, maxLen = 160) {
  if (typeof value !== 'string') return '';
  return value.replace(/[\u0000-\u001f\u007f]/g, '').trim().slice(0, maxLen);
}

function sanitizeActivityTrack(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const id = sanitizeActivityText(String(raw.id || ''), 80);
  const title = sanitizeActivityText(String(raw.title || ''), 180);
  if (!id && !title) return null;
  return {
    id: id || title,
    title: title || 'Không rõ tên bài hát',
    artist: sanitizeActivityText(String(raw.artist || ''), 140) || 'Không rõ nghệ sĩ',
    thumbnail: sanitizeActivityText(String(raw.thumbnail || ''), 500) || null,
  };
}

export function recordUserActivity({
  userId,
  email = '',
  fullName = '',
  action = '',
  view = '',
  isPlaying = false,
  track = null,
  roomCode = null,
  roomName = null,
  offline = false,
}) {
  const cleanId = sanitizeActivityText(String(userId || ''), 100);
  if (!cleanId) return null;

  const store = loadStore();
  if (!store.userActivity || typeof store.userActivity !== 'object') {
    store.userActivity = {};
  }

  const nowMs = Date.now();
  const nowIso = new Date(nowMs).toISOString();
  const prev = store.userActivity[cleanId] || null;
  const cleanTrack = sanitizeActivityTrack(track);
  const cleanAction = sanitizeActivityText(action, 180);
  const cleanView = sanitizeActivityText(view, 40);
  const cleanRoomCode = roomCode ? sanitizeActivityText(String(roomCode), 20) : null;
  const cleanRoomName = roomName ? sanitizeActivityText(String(roomName), 80) : null;

  const nextAction = offline
    ? cleanAction || 'Đã đăng xuất'
    : cleanAction ||
      (cleanTrack
        ? isPlaying
          ? `Đang nghe "${cleanTrack.title}"`
          : `Tạm dừng "${cleanTrack.title}"`
        : prev?.lastAction || 'Đang trực tuyến');

  const logs = Array.isArray(prev?.logs) ? [...prev.logs] : [];
  const latestLog = logs[0];
  const actionChanged =
    !latestLog ||
    latestLog.action !== nextAction ||
    (cleanTrack?.id || null) !== (latestLog.trackId || null) ||
    Boolean(offline) !== Boolean(latestLog.offline);

  if (actionChanged) {
    logs.unshift({
      action: nextAction,
      view: cleanView || prev?.view || '',
      trackId: cleanTrack?.id || null,
      trackTitle: cleanTrack?.title || null,
      trackArtist: cleanTrack?.artist || null,
      roomCode: cleanRoomCode,
      roomName: cleanRoomName,
      offline: Boolean(offline),
      at: nowIso,
    });
    if (logs.length > MAX_USER_ACTIVITY_LOGS) {
      logs.length = MAX_USER_ACTIVITY_LOGS;
    }
  }

  const record = {
    userId: cleanId,
    email: sanitizeActivityText(email, 160) || prev?.email || '',
    fullName: sanitizeActivityText(fullName, 120) || prev?.fullName || '',
    lastSeenAt: nowIso,
    explicitOffline: Boolean(offline),
    isPlaying: offline ? false : Boolean(isPlaying && cleanTrack),
    currentTrack: cleanTrack || prev?.currentTrack || null,
    view: cleanView || prev?.view || '',
    roomCode: offline ? null : cleanRoomCode,
    roomName: offline ? null : cleanRoomName,
    lastAction: nextAction,
    lastActionAt: actionChanged ? nowIso : prev?.lastActionAt || nowIso,
    logs,
  };

  store.userActivity[cleanId] = record;

  // Persist immediately on meaningful state changes, or at most every 15s for pure heartbeats
  if (actionChanged || offline || nowMs - lastActivityDiskSaveMs >= 15_000) {
    lastActivityDiskSaveMs = nowMs;
    try {
      saveStore(store);
    } catch {
      // ignore transient disk errors
    }
  }

  return record;
}

export function getUserActivityMap(nowMs = Date.now()) {
  const store = loadStore();
  const raw = store.userActivity && typeof store.userActivity === 'object' ? store.userActivity : {};
  const result = {};
  for (const [id, rec] of Object.entries(raw)) {
    if (!rec || typeof rec !== 'object') continue;
    const lastSeenMs = rec.lastSeenAt ? Date.parse(rec.lastSeenAt) : 0;
    const isOnline =
      !rec.explicitOffline && Number.isFinite(lastSeenMs) && nowMs - lastSeenMs <= ONLINE_WINDOW_MS;
    result[id] = {
      userId: id,
      isOnline,
      lastSeenAt: rec.lastSeenAt || null,
      isPlaying: isOnline ? Boolean(rec.isPlaying) : false,
      currentTrack: rec.currentTrack || null,
      view: rec.view || '',
      roomCode: isOnline ? rec.roomCode || null : null,
      roomName: isOnline ? rec.roomName || null : null,
      lastAction: rec.lastAction || null,
      lastActionAt: rec.lastActionAt || rec.lastSeenAt || null,
      logs: Array.isArray(rec.logs) ? rec.logs : [],
    };
  }
  return result;
}

export async function listUserActivityLogs() {
  const [users, activityMap] = await Promise.all([
    listAllUsersWithStats(),
    Promise.resolve(getUserActivityMap()),
  ]);

  const seenIds = new Set();
  const items = users.map((u) => {
    seenIds.add(u.id);
    const act = activityMap[u.id] || null;
    return {
      id: u.id,
      email: u.email,
      fullName: u.fullName,
      avatarUrl: u.avatarUrl,
      role: u.role,
      status: u.status,
      totalPlays: u.totalPlays || 0,
      totalHours: u.totalHours || 0,
      isOnline: Boolean(act?.isOnline),
      lastSeenAt: act?.lastSeenAt || null,
      isPlaying: Boolean(act?.isPlaying),
      currentTrack: act?.currentTrack || null,
      view: act?.view || '',
      roomCode: act?.roomCode || null,
      roomName: act?.roomName || null,
      lastAction: act?.lastAction || null,
      lastActionAt: act?.lastActionAt || null,
      logs: act?.logs || [],
    };
  });

  // Also include any active custom admin or tracked user not in listAllUsersWithStats
  const store = loadStore();
  for (const [id, act] of Object.entries(activityMap)) {
    if (seenIds.has(id)) continue;
    const rawRec = store.userActivity?.[id];
    items.push({
      id,
      email: rawRec?.email || id,
      fullName: rawRec?.fullName || (id.startsWith('admin:') ? id.slice(6) : id),
      avatarUrl: resolveUserAvatarUrl(id),
      role: id.startsWith('admin:') ? 'admin' : 'user',
      status: 'approved',
      totalPlays: 0,
      totalHours: 0,
      isOnline: Boolean(act.isOnline),
      lastSeenAt: act.lastSeenAt,
      isPlaying: Boolean(act.isPlaying),
      currentTrack: act.currentTrack,
      view: act.view,
      roomCode: act.roomCode,
      roomName: act.roomName,
      lastAction: act.lastAction,
      lastActionAt: act.lastActionAt,
      logs: act.logs,
    });
  }

  // Sort: Online first, then playing first, then most recently active
  items.sort((a, b) => {
    if (a.isOnline !== b.isOnline) return a.isOnline ? -1 : 1;
    if (a.isPlaying !== b.isPlaying) return a.isPlaying ? -1 : 1;
    const ta = a.lastSeenAt ? Date.parse(a.lastSeenAt) : 0;
    const tb = b.lastSeenAt ? Date.parse(b.lastSeenAt) : 0;
    return tb - ta;
  });

  return {
    users: items,
    onlineCount: items.filter((u) => u.isOnline).length,
    playingCount: items.filter((u) => u.isOnline && u.isPlaying).length,
    totalCount: items.length,
    serverNow: new Date().toISOString(),
  };
}

/* ------------------------ Yearly Wrap-Up Generator ----------------------- */

function formatWrapUpDuration(totalSeconds) {
  const sec = Math.max(0, Math.round(Number(totalSeconds) || 0));
  const totalMin = Math.round(sec / 60);
  if (totalMin < 60) {
    return `${Math.max(1, totalMin)} phút`;
  }
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  return mins > 0 ? `${hours} giờ ${mins} phút` : `${hours} giờ`;
}

function resolvePeakPeriodLabel(hourCounts) {
  const buckets = [
    { label: 'Buổi sáng (5h–11h)', count: 0 },
    { label: 'Buổi chiều (11h–17h)', count: 0 },
    { label: 'Buổi tối (17h–22h)', count: 0 },
    { label: 'Cú đêm (22h–5h)', count: 0 },
  ];
  for (let h = 0; h < 24; h += 1) {
    const c = hourCounts[h] || 0;
    if (h >= 5 && h < 11) buckets[0].count += c;
    else if (h >= 11 && h < 17) buckets[1].count += c;
    else if (h >= 17 && h < 22) buckets[2].count += c;
    else buckets[3].count += c;
  }
  buckets.sort((a, b) => b.count - a.count);
  return buckets[0].count > 0 ? buckets[0].label : null;
}

export function buildUserWrapUpSummary(user, historyRows, year) {
  const targetYear = year === 'all' ? 'all' : Number(year) || new Date().getFullYear();
  const userRows = [];

  for (const row of historyRows || []) {
    const uid = row.user_id || row.userId;
    if (uid !== user.id) continue;
    const playedRaw = row.played_at || row.playedAt;
    if (targetYear !== 'all' && playedRaw) {
      const d = new Date(playedRaw);
      if (!Number.isNaN(d.getTime()) && d.getFullYear() !== targetYear) continue;
    }
    userRows.push(row);
  }

  let totalSeconds = 0;
  const trackMap = new Map(); // trackId -> { id, title, artist, count }
  const artistMap = new Map(); // artist -> count
  const activeDaySet = new Set();
  const hourCounts = new Array(24).fill(0);
  const monthCounts = new Array(12).fill(0);

  for (const row of userRows) {
    const dur = Number(row.duration) || 0;
    totalSeconds += dur > 0 ? dur : 210; // fallback 3.5 min if duration missing

    const trackId = String(row.track_id || row.trackId || '').trim();
    const title = String(row.title || '').trim();
    const artist = String(row.artist || '').trim();
    const key = trackId || title;
    if (key) {
      const existing = trackMap.get(key) || {
        id: trackId || key,
        title: title || trackId,
        artist: artist || 'Không rõ nghệ sĩ',
        count: 0,
      };
      existing.count += 1;
      if (title && existing.title === existing.id) existing.title = title;
      if (artist && existing.artist === 'Không rõ nghệ sĩ') existing.artist = artist;
      trackMap.set(key, existing);
    }

    if (artist) {
      artistMap.set(artist, (artistMap.get(artist) || 0) + 1);
    }

    const playedRaw = row.played_at || row.playedAt;
    if (playedRaw) {
      const d = new Date(playedRaw);
      if (!Number.isNaN(d.getTime())) {
        activeDaySet.add(d.toISOString().slice(0, 10));
        hourCounts[d.getHours()] += 1;
        monthCounts[d.getMonth()] += 1;
      }
    }
  }

  const topTracks = Array.from(trackMap.values())
    .sort((a, b) => b.count - a.count)
    .slice(0, 5);
  const topArtists = Array.from(artistMap.entries())
    .map(([name, count]) => ({ name, count }))
    .sort((a, b) => b.count - a.count)
    .slice(0, 3);

  let peakMonth = null;
  let peakMonthPlays = 0;
  monthCounts.forEach((c, idx) => {
    if (c > peakMonthPlays) {
      peakMonthPlays = c;
      peakMonth = idx + 1;
    }
  });

  const displayName = user.fullName || user.email?.split('@')[0] || 'Bạn';
  const periodLabel = targetYear === 'all' ? 'Hành trình âm nhạc' : `Tổng kết năm ${targetYear}`;
  const title = `Musify Wrap-Up · ${periodLabel} của ${displayName}`;

  if (userRows.length === 0) {
    return {
      userId: user.id,
      fullName: displayName,
      email: user.email || '',
      totalPlays: 0,
      totalHours: 0,
      distinctSongs: 0,
      topTrack: null,
      title,
      message: [
        `Chào ${displayName},`,
        targetYear === 'all'
          ? 'Cảm ơn bạn đã đồng hành cùng Musify Music!'
          : `Một năm ${targetYear} đã khép lại — cảm ơn bạn đã đồng hành cùng Musify Music!`,
        'Hiện hệ thống chưa ghi nhận lượt nghe nào trong giai đoạn này. Hãy bật một bản nhạc yêu thích để bắt đầu hành trình mới cùng Musify nhé!',
      ].join('\n\n'),
    };
  }

  const lines = [
    `Chào ${displayName}, cùng nhìn lại ${
      targetYear === 'all' ? 'hành trình âm nhạc' : `năm ${targetYear}`
    } của bạn trên Musify Music:`,
    '',
    `• Tổng lượt phát: ${userRows.length.toLocaleString('vi-VN')} lượt (${trackMap.size.toLocaleString('vi-VN')} bài hát khác nhau)`,
    `• Tổng thời gian nghe: ${formatWrapUpDuration(totalSeconds)}`,
  ];

  if (activeDaySet.size > 0) {
    lines.push(`• Số ngày đồng hành cùng âm nhạc: ${activeDaySet.size} ngày`);
  }
  const peakPeriod = resolvePeakPeriodLabel(hourCounts);
  if (peakPeriod) {
    lines.push(`• Khung giờ nghe nhiều nhất: ${peakPeriod}`);
  }
  if (peakMonth && targetYear !== 'all') {
    lines.push(`• Tháng nghe sôi nổi nhất: Tháng ${peakMonth} (${peakMonthPlays} lượt)`);
  }

  if (topTracks.length > 0) {
    lines.push('', 'Top bài hát bạn nghe nhiều nhất:');
    topTracks.forEach((t, idx) => {
      lines.push(`${idx + 1}. ${t.title} — ${t.artist} (${t.count} lượt)`);
    });
  }

  if (topArtists.length > 0) {
    lines.push('', 'Nghệ sĩ gắn bó nhất:');
    topArtists.forEach((a, idx) => {
      lines.push(`${idx + 1}. ${a.name} (${a.count} lượt)`);
    });
  }

  lines.push('', 'Cảm ơn bạn đã nghe nhạc cùng Musify. Chúc bạn một năm mới tràn đầy giai điệu tuyệt vời!');

  return {
    userId: user.id,
    fullName: displayName,
    email: user.email || '',
    totalPlays: userRows.length,
    totalHours: totalSeconds / 3600,
    distinctSongs: trackMap.size,
    topTrack: topTracks[0] || null,
    title,
    message: lines.join('\n'),
  };
}

export async function sendYearlyWrapUp({
  year = new Date().getFullYear(),
  targetUserId = 'all',
  createdBy = 'Admin',
} = {}) {
  let rawUsers = [];
  let historyRows = [];

  if (isSupabaseAdminEnabled()) {
    const [{ users }, rows] = await Promise.all([
      listSupabaseUsersAndProfiles({ backfillMissingProfiles: false }),
      fetchSupabaseHistoryRows(),
    ]);
    rawUsers = users;
    historyRows = rows;
  } else {
    const store = loadStore();
    rawUsers = store.users.map(({ passwordHash: _ph, ...u }) => u);
    historyRows = store.history || [];
  }

  const normalizedTarget =
    targetUserId && targetUserId !== 'all' ? String(targetUserId).trim() : 'all';

  const recipients = rawUsers.filter((u) => {
    if (u.status !== 'approved') return false;
    if (normalizedTarget !== 'all') return u.id === normalizedTarget;
    return true;
  });

  if (recipients.length === 0) {
    const err = new Error('Không tìm thấy người dùng hợp lệ để gửi Wrap-Up.');
    err.statusCode = 404;
    throw err;
  }

  const results = [];
  for (const user of recipients) {
    const summary = buildUserWrapUpSummary(user, historyRows, year);
    await createAdminAnnouncement({
      title: summary.title,
      message: summary.message,
      level: 'update',
      targetUserId: user.id,
      createdBy,
    });
    results.push({
      userId: user.id,
      fullName: summary.fullName,
      email: summary.email,
      totalPlays: summary.totalPlays,
      totalHours: summary.totalHours,
      topTrack: summary.topTrack?.title || null,
    });
  }

  return {
    ok: true,
    year: year === 'all' ? 'all' : Number(year) || new Date().getFullYear(),
    sentCount: results.length,
    results,
  };
}

function computeLongestStreakDays(dayKeySet) {
  if (!dayKeySet || dayKeySet.size === 0) return 0;
  const sorted = Array.from(dayKeySet).sort();
  let best = 1;
  let current = 1;
  for (let i = 1; i < sorted.length; i += 1) {
    const prev = Date.parse(`${sorted[i - 1]}T00:00:00Z`);
    const cur = Date.parse(`${sorted[i]}T00:00:00Z`);
    if (Number.isFinite(prev) && Number.isFinite(cur) && cur - prev === 86_400_000) {
      current += 1;
      if (current > best) best = current;
    } else {
      current = 1;
    }
  }
  return best;
}

function resolveWrapUpPersona({ totalPlays, distinctSongs, distinctArtists, topTrackPlays, timeBuckets }) {
  const discoveryRatio = totalPlays > 0 ? distinctSongs / totalPlays : 0.5;
  const loyaltyRatio = totalPlays > 0 ? topTrackPlays / totalPlays : 0.1;
  const nightBucket = timeBuckets.find((b) => b.id === 'night');
  const morningBucket = timeBuckets.find((b) => b.id === 'morning');
  const eveningBucket = timeBuckets.find((b) => b.id === 'evening');

  const nightPct = nightBucket?.pct || 0;
  const morningPct = morningBucket?.pct || 0;
  const eveningPct = eveningBucket?.pct || 0;

  const loyaltyScore = Math.min(99, Math.max(18, Math.round(loyaltyRatio * 260 + 20)));
  const discoveryScore = Math.min(99, Math.max(18, Math.round(discoveryRatio * 115 + 12)));
  const vibeScore = Math.min(99, Math.max(20, Math.round(Math.max(nightPct, eveningPct, morningPct) * 1.15 + 18)));

  if (nightPct >= 34) {
    return {
      id: 'midnight-dreamer',
      name: 'Kẻ Mộng Mơ Đêm Khuya',
      subtitle: 'Giai điệu lên ngôi khi thành phố chìm vào tĩnh lặng',
      description:
        'Bạn tìm thấy sự đồng cảm sâu sắc nhất trong những bản nhạc lúc đêm muộn, khi mọi âm thanh đều trở nên trong trẻo và chạm tới cảm xúc.',
      accent: '#818cf8',
      secondary: '#f472b6',
      traits: [
        { label: 'Nhịp đêm khuya', value: Math.min(99, Math.max(45, nightPct + 32)) },
        { label: 'Độ trung thành', value: loyaltyScore },
        { label: 'Độ khám phá', value: discoveryScore },
      ],
    };
  }

  if (loyaltyRatio >= 0.14 || topTrackPlays >= 18) {
    return {
      id: 'replay-devotee',
      name: 'Tín Đồ Replay',
      subtitle: 'Khi đã chạm đúng tần số, một bài hát là cả thế giới',
      description:
        'Bạn không chạy theo số lượng mà gắn bó sâu đậm với những giai điệu thực sự khiến tim mình rung động — nghe đi nghe lại vẫn nguyên vẹn cảm xúc.',
      accent: '#fb7185',
      secondary: '#f59e0b',
      traits: [
        { label: 'Độ trung thành', value: Math.max(76, loyaltyScore) },
        { label: 'Độ khám phá', value: discoveryScore },
        { label: 'Độ cháy giai điệu', value: vibeScore },
      ],
    };
  }

  if (discoveryRatio >= 0.62 || distinctArtists >= 28) {
    return {
      id: 'sonic-explorer',
      name: 'Nhà Thám Hiểm Giai Điệu',
      subtitle: 'Luôn mở rộng chân trời với hàng loạt sắc màu âm nhạc mới',
      description:
        'Danh sách nghe của bạn là một tấm bản đồ đa sắc — từ nghệ sĩ quen thuộc đến những khám phá bất ngờ không trùng lặp.',
      accent: '#2dd4bf',
      secondary: '#38bdf8',
      traits: [
        { label: 'Độ khám phá', value: Math.max(78, discoveryScore) },
        { label: 'Đa dạng nghệ sĩ', value: Math.min(99, Math.max(55, distinctArtists * 2)) },
        { label: 'Độ trung thành', value: loyaltyScore },
      ],
    };
  }

  if (morningPct >= 34) {
    return {
      id: 'dawn-alchemist',
      name: 'Người Đánh Thức Bình Minh',
      subtitle: 'Nạp năng lượng mỗi sớm mai bằng những giai điệu tươi mới',
      description:
        'Âm nhạc là tách cà phê đầu ngày của bạn — khởi động nhịp sống rạng rỡ và giữ tinh thần hứng khởi suốt buổi sáng.',
      accent: '#f59e0b',
      secondary: '#fb923c',
      traits: [
        { label: 'Năng lượng sáng', value: Math.min(99, Math.max(58, morningPct + 34)) },
        { label: 'Độ khám phá', value: discoveryScore },
        { label: 'Độ trung thành', value: loyaltyScore },
      ],
    };
  }

  if (eveningPct >= 34) {
    return {
      id: 'twilight-curator',
      name: 'Người Giữ Nhịp Hoàng Hôn',
      subtitle: 'Thả trôi mệt mỏi sau ngày dài trong không gian âm nhạc riêng',
      description:
        'Khung giờ chiều muộn và tối là khoảng lặng vàng để bạn cân bằng lại năng lượng với những giai điệu tinh tế nhất.',
      accent: '#c084fc',
      secondary: '#fb7185',
      traits: [
        { label: 'Cảm xúc hoàng hôn', value: Math.min(99, Math.max(58, eveningPct + 32)) },
        { label: 'Độ trung thành', value: loyaltyScore },
        { label: 'Độ khám phá', value: discoveryScore },
      ],
    };
  }

  return {
    id: 'harmonic-soul',
    name: 'Tâm Hồn Đồng Điệu',
    subtitle: 'Nhịp nghe hài hòa giữa khám phá mới mẻ và những bài tủ thân quen',
    description:
      'Bạn biết cách thưởng thức âm nhạc một cách cân bằng suốt cả ngày — luôn có một giai điệu vừa vặn cho từng khoảnh khắc.',
    accent: '#38bdf8',
    secondary: '#a78bfa',
    traits: [
      { label: 'Độ cân bằng', value: 92 },
      { label: 'Độ khám phá', value: discoveryScore },
      { label: 'Độ trung thành', value: loyaltyScore },
    ],
  };
}

export function buildDetailedWrapUpReport(user, historyRows, year) {
  const targetYear = year === 'all' ? 'all' : Number(year) || new Date().getFullYear();
  const userRows = [];

  for (const row of historyRows || []) {
    const uid = row.user_id || row.userId;
    if (user?.id && uid !== user.id) continue;
    const playedRaw = row.played_at || row.playedAt;
    if (targetYear !== 'all' && playedRaw) {
      const d = new Date(playedRaw);
      if (!Number.isNaN(d.getTime()) && d.getFullYear() !== targetYear) continue;
    }
    userRows.push(row);
  }

  let totalSeconds = 0;
  const trackMap = new Map();
  const artistMap = new Map();
  const activeDayCounts = new Map();
  const hourCounts = new Array(24).fill(0);
  const monthCounts = new Array(12).fill(0);
  let firstListenMs = null;

  for (const row of userRows) {
    const dur = Number(row.duration) || 0;
    const effectiveDur = dur > 0 ? dur : 210;
    totalSeconds += effectiveDur;

    const trackId = String(row.track_id || row.trackId || '').trim();
    const title = String(row.title || '').trim();
    const artist = String(row.artist || '').trim();
    const thumbnail = String(row.thumbnail || '').trim();
    const playedRaw = row.played_at || row.playedAt;
    const playedDate = playedRaw ? new Date(playedRaw) : null;
    const playedMs = playedDate && !Number.isNaN(playedDate.getTime()) ? playedDate.getTime() : null;

    if (playedMs !== null) {
      if (firstListenMs === null || playedMs < firstListenMs) firstListenMs = playedMs;
      const dayKey = playedDate.toISOString().slice(0, 10);
      activeDayCounts.set(dayKey, (activeDayCounts.get(dayKey) || 0) + 1);
      hourCounts[playedDate.getHours()] += 1;
      monthCounts[playedDate.getMonth()] += 1;
    }

    const key = trackId || title;
    if (key) {
      const existing = trackMap.get(key) || {
        id: trackId || key,
        title: title || trackId,
        artist: artist || 'Không rõ nghệ sĩ',
        thumbnail: thumbnail || '',
        duration: dur > 0 ? dur : 210,
        count: 0,
        totalSeconds: 0,
        firstPlayedMs: playedMs,
      };
      existing.count += 1;
      existing.totalSeconds += effectiveDur;
      if (title && existing.title === existing.id) existing.title = title;
      if (artist && existing.artist === 'Không rõ nghệ sĩ') existing.artist = artist;
      if (thumbnail && !existing.thumbnail) existing.thumbnail = thumbnail;
      if (dur > 0 && !existing.duration) existing.duration = dur;
      if (playedMs !== null && (existing.firstPlayedMs === null || playedMs < existing.firstPlayedMs)) {
        existing.firstPlayedMs = playedMs;
      }
      trackMap.set(key, existing);
    }

    if (artist) {
      const existingArtist = artistMap.get(artist) || {
        name: artist,
        count: 0,
        totalSeconds: 0,
        thumbnail: thumbnail || '',
        trackCounts: new Map(),
      };
      existingArtist.count += 1;
      existingArtist.totalSeconds += effectiveDur;
      if (thumbnail && !existingArtist.thumbnail) existingArtist.thumbnail = thumbnail;
      if (title) {
        existingArtist.trackCounts.set(title, (existingArtist.trackCounts.get(title) || 0) + 1);
      }
      artistMap.set(artist, existingArtist);
    }
  }

  const totalPlays = userRows.length;
  const topTracks = Array.from(trackMap.values())
    .sort((a, b) => b.count - a.count || b.totalSeconds - a.totalSeconds)
    .slice(0, 5)
    .map((t) => ({
      id: t.id,
      title: t.title,
      artist: t.artist,
      thumbnail: t.thumbnail,
      duration: t.duration,
      count: t.count,
      totalMinutes: Math.max(1, Math.round(t.totalSeconds / 60)),
      sharePct: totalPlays > 0 ? Math.max(1, Math.round((t.count / totalPlays) * 100)) : 0,
      firstPlayedAt: t.firstPlayedMs ? new Date(t.firstPlayedMs).toISOString() : null,
    }));

  const topArtists = Array.from(artistMap.values())
    .sort((a, b) => b.count - a.count || b.totalSeconds - a.totalSeconds)
    .slice(0, 5)
    .map((a) => {
      let topTrackTitle = '';
      let topTrackCount = 0;
      for (const [tTitle, c] of a.trackCounts.entries()) {
        if (c > topTrackCount) {
          topTrackCount = c;
          topTrackTitle = tTitle;
        }
      }
      const fanPercentile =
        a.count >= 40 ? 1 : a.count >= 24 ? 2 : a.count >= 14 ? 5 : a.count >= 7 ? 10 : 15;
      return {
        name: a.name,
        count: a.count,
        totalMinutes: Math.max(1, Math.round(a.totalSeconds / 60)),
        thumbnail: a.thumbnail,
        topTrackTitle,
        sharePct: totalPlays > 0 ? Math.max(1, Math.round((a.count / totalPlays) * 100)) : 0,
        fanPercentile,
      };
    });

  let peakMonth = null;
  let peakMonthPlays = 0;
  monthCounts.forEach((c, idx) => {
    if (c > peakMonthPlays) {
      peakMonthPlays = c;
      peakMonth = idx + 1;
    }
  });

  let peakDay = null;
  let peakDayPlays = 0;
  for (const [dateKey, c] of activeDayCounts.entries()) {
    if (c > peakDayPlays) {
      peakDayPlays = c;
      peakDay = dateKey;
    }
  }

  const rawBuckets = [
    { id: 'morning', label: 'Buổi sáng', range: '5h – 11h', count: 0 },
    { id: 'afternoon', label: 'Buổi chiều', range: '11h – 17h', count: 0 },
    { id: 'evening', label: 'Buổi tối', range: '17h – 22h', count: 0 },
    { id: 'night', label: 'Đêm khuya', range: '22h – 5h', count: 0 },
  ];
  for (let h = 0; h < 24; h += 1) {
    const c = hourCounts[h] || 0;
    if (h >= 5 && h < 11) rawBuckets[0].count += c;
    else if (h >= 11 && h < 17) rawBuckets[1].count += c;
    else if (h >= 17 && h < 22) rawBuckets[2].count += c;
    else rawBuckets[3].count += c;
  }
  const bucketTotal = rawBuckets.reduce((sum, b) => sum + b.count, 0) || 1;
  const timeBuckets = rawBuckets.map((b) => ({
    ...b,
    pct: totalPlays > 0 ? Math.round((b.count / bucketTotal) * 100) : 0,
  }));
  const peakPeriod = [...timeBuckets].sort((a, b) => b.count - a.count)[0] || timeBuckets[0];

  const displayName = user?.fullName || user?.email?.split('@')[0] || 'Bạn';
  const totalMinutes = totalPlays > 0 ? Math.max(1, Math.round(totalSeconds / 60)) : 0;
  const activeDays = activeDayCounts.size;
  const longestStreakDays = computeLongestStreakDays(new Set(activeDayCounts.keys()));

  const persona = resolveWrapUpPersona({
    totalPlays,
    distinctSongs: trackMap.size,
    distinctArtists: artistMap.size,
    topTrackPlays: topTracks[0]?.count || 0,
    timeBuckets,
  });

  return {
    year: targetYear,
    periodLabel: targetYear === 'all' ? 'Toàn hành trình' : `Năm ${targetYear}`,
    isEmpty: totalPlays === 0,
    user: {
      id: user?.id || 'admin',
      fullName: displayName,
      email: user?.email || '',
      avatarUrl: user?.avatarUrl || null,
    },
    overview: {
      totalPlays,
      totalSeconds,
      totalMinutes,
      totalHours: Number((totalSeconds / 3600).toFixed(1)),
      distinctSongs: trackMap.size,
      distinctArtists: artistMap.size,
      activeDays,
      longestStreakDays,
      avgPlaysPerActiveDay: activeDays > 0 ? Number((totalPlays / activeDays).toFixed(1)) : 0,
      firstListenAt: firstListenMs ? new Date(firstListenMs).toISOString() : null,
      peakDay: peakDay ? { date: peakDay, plays: peakDayPlays } : null,
      peakMonth: peakMonth ? { month: peakMonth, plays: peakMonthPlays } : null,
    },
    topTracks,
    topArtists,
    timeBuckets,
    peakPeriod,
    hourCounts,
    monthCounts,
    persona,
  };
}

export async function getAdminWrapUpPreview({
  year = new Date().getFullYear(),
  targetUserId = 'me',
  adminIdentity = null,
} = {}) {
  let rawUsers = [];
  let historyRows = [];

  if (isSupabaseAdminEnabled()) {
    const [{ users }, rows] = await Promise.all([
      listSupabaseUsersAndProfiles({ backfillMissingProfiles: false }),
      fetchSupabaseHistoryRows(),
    ]);
    rawUsers = users;
    historyRows = rows;
  } else {
    const store = loadStore();
    rawUsers = store.users.map(({ passwordHash: _ph, ...u }) => ({
      ...u,
      avatarUrl: u.avatarUrl || resolveUserAvatarUrl(u.id),
    }));
    historyRows = store.history || [];
  }

  // Count plays per user so Admin dropdown can highlight active listeners
  const playCountByUser = new Map();
  for (const row of historyRows) {
    const uid = row.user_id || row.userId;
    if (!uid) continue;
    playCountByUser.set(uid, (playCountByUser.get(uid) || 0) + 1);
  }

  const availableUsers = rawUsers
    .filter((u) => u.status === 'approved')
    .map((u) => ({
      id: u.id,
      fullName: u.fullName || u.email?.split('@')[0] || 'User',
      email: u.email || '',
      avatarUrl: u.avatarUrl || null,
      totalPlays: playCountByUser.get(u.id) || 0,
    }))
    .sort((a, b) => b.totalPlays - a.totalPlays);

  let selectedUser = null;
  const cleanTarget = String(targetUserId || 'me').trim();
  if (cleanTarget && cleanTarget !== 'me' && cleanTarget !== 'all') {
    selectedUser = rawUsers.find((u) => u.id === cleanTarget) || null;
  }

  if (!selectedUser && adminIdentity?.id) {
    selectedUser = rawUsers.find((u) => u.id === adminIdentity.id) || null;
  }
  if (!selectedUser && adminIdentity?.email) {
    const lowerEmail = String(adminIdentity.email).toLowerCase();
    selectedUser = rawUsers.find((u) => String(u.email || '').toLowerCase() === lowerEmail) || null;
  }

  if (!selectedUser) {
    selectedUser = {
      id: adminIdentity?.id || 'admin',
      fullName: adminIdentity?.fullName || adminIdentity?.username || 'Admin',
      email: adminIdentity?.email || '',
      avatarUrl: null,
    };
  }

  const report = buildDetailedWrapUpReport(selectedUser, historyRows, year);
  return {
    ok: true,
    report,
    availableUsers,
  };
}
