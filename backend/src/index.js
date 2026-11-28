import 'dotenv/config';
import http from 'node:http';
import express from 'express';
import cors from 'cors';
import compression from 'compression';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { createPasswordResetRouter } from './routes/passwordReset.js';
import { createAvatarRouter } from './routes/avatar.js';
import { createAdminRouter } from './routes/admin.js';
import { createRoomsRouter, attachRoomsWebSocket } from './routes/rooms.js';
import { RoomManager } from './lib/roomManager.js';
import { getAdminDbStatus } from './lib/adminStore.js';
import { startHealthSampler, collectServerHealth } from './lib/serverHealth.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = dirname(__filename);
const FRONTEND_DIST = join(__dirname, '..', '..', 'apps', 'web', 'dist');

const PORT = Number(process.env.PORT) || 3000;
const HOST = process.env.HOST || '0.0.0.0';

// Origins allowed to call the API with credentials: local development, the
// phone app shells, and the deployed sites named in CORS_ORIGIN. Never a whole
// hosting domain: any site on it could then call with the listener's cookies.
const DEFAULT_ALLOWED_ORIGINS = ['capacitor://localhost', 'ionic://localhost'];
const configuredOrigins = (process.env.CORS_ORIGIN || '')
  .split(',')
  .map((o) => o.trim())
  .filter((o) => o && o !== '*');
const allowedOrigins = [...new Set([...configuredOrigins, ...DEFAULT_ALLOWED_ORIGINS])];

function isAllowedOrigin(origin) {
  if (!origin || origin === 'null') return true; // non-browser / same-origin / Android WebView
  if (allowedOrigins.includes(origin)) return true;
  try {
    const parsed = new URL(origin);
    if (
      (parsed.protocol === 'http:' || parsed.protocol === 'https:' || parsed.protocol === 'capacitor:' || parsed.protocol === 'ionic:') &&
      (parsed.hostname === 'localhost' || parsed.hostname === '127.0.0.1')
    ) {
      return true;
    }
  } catch {
    return false;
  }
  return false;
}

const corsOptions = {
  origin: (origin, callback) => {
    if (isAllowedOrigin(origin)) {
      return callback(null, true);
    }
    return callback(null, false);
  },
  credentials: true,
  methods: ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'OPTIONS'],
  allowedHeaders: [
    'Content-Type',
    'Authorization',
    'Accept',
    'Range',
    'X-Requested-With',
    'X-Musify-Client',
  ],
  exposedHeaders: ['Content-Length'],
  maxAge: 600,
};

const app = express();
app.disable('x-powered-by');
// Proxies in front whose X-Forwarded-For is believed: the Rust front door, plus any
// hosting proxy before it (TRUST_PROXY=2 behind one).
app.set('trust proxy', Number(process.env.TRUST_PROXY ?? 1));
// Mount CORS + preflight BEFORE rate limiting so Edge & Android APK never get CORS-blocked on OPTIONS
app.use(cors(corsOptions));
app.options('*', cors(corsOptions));
app.use(express.json({ limit: '512kb' }));

// Global HTTP security headers (compatible with Edge, Chrome, preview iframe & Android WebView)
app.use((req, res, next) => {
  res.setHeader('X-Content-Type-Options', 'nosniff');
  res.setHeader('Referrer-Policy', 'strict-origin-when-cross-origin');
  res.setHeader(
    'Permissions-Policy',
    'camera=(), microphone=(), geolocation=(), payment=()'
  );
  res.setHeader('X-Permitted-Cross-Domain-Policies', 'none');
  res.setHeader('Cross-Origin-Opener-Policy', 'same-origin-allow-popups');
  const path = req.originalUrl || req.url || '';
  if (path.startsWith('/api')) {
    res.setHeader('Cross-Origin-Resource-Policy', 'cross-origin');
  }
  if (req.secure || req.headers['x-forwarded-proto'] === 'https') {
    res.setHeader(
      'Strict-Transport-Security',
      'max-age=31536000; includeSubDomains'
    );
  }
  if (path.startsWith('/api/admin') || path.startsWith('/api/auth')) {
    res.setHeader('Cache-Control', 'no-store, private');
    res.setHeader('Pragma', 'no-cache');
  }
  next();
});

// Bounded general API rate limiter (excludes OPTIONS preflight & health checks)
const apiRateHits = new Map();
const API_RATE_WINDOW_MS = 60 * 1000;
const API_RATE_MAX_REQUESTS = 600;
app.use('/api', (req, res, next) => {
  if (req.method === 'OPTIONS') return next();
  const fullPath = req.originalUrl || req.url || '';
  if (fullPath === '/api/health') {
    return next();
  }
  const ip = req.ip || req.socket?.remoteAddress || 'unknown';
  const now = Date.now();
  if (apiRateHits.size > 10000) {
    for (const [k, rec] of apiRateHits.entries()) {
      if (rec.resetAt <= now) apiRateHits.delete(k);
    }
  }
  const record = apiRateHits.get(ip);
  if (!record || record.resetAt <= now) {
    apiRateHits.set(ip, { count: 1, resetAt: now + API_RATE_WINDOW_MS });
    return next();
  }
  record.count += 1;
  if (record.count > API_RATE_MAX_REQUESTS) {
    const retrySec = Math.ceil((record.resetAt - now) / 1000);
    res.setHeader('Retry-After', String(retrySec));
    return res.status(429).json({
      error: `Quá nhiều yêu cầu từ thiết bị này. Vui lòng thử lại sau ${retrySec} giây.`,
    });
  }
  return next();
});
app.use(compression());

const roomManager = new RoomManager();

// Audio (resolving, caching, streaming) lives in the Rust server; nothing
// about it can be reported from here.
function buildDiagnosticsPayload() {
  return {
    ok: true,
    adminDb: getAdminDbStatus(),
    rooms: roomManager.getStats(),
  };
}

const HEALTH_DISK_PATHS = [process.platform === 'win32' ? process.cwd() : '/'];

startHealthSampler({ diskPaths: HEALTH_DISK_PATHS });

// Public health probe exposes only minimal liveness status (no internal hosts or config).
app.get('/api/health', (_req, res) => {
  res.json({ ok: true, status: 'healthy' });
});
app.use(
  '/api',
  createAdminRouter({
    getDiagnostics: buildDiagnosticsPayload,
    getServerHealth: () =>
      collectServerHealth({
        diagnostics: buildDiagnosticsPayload(),
        diskPaths: HEALTH_DISK_PATHS,
      }),
    isAllowedOrigin,
  })
);
app.use('/api', createPasswordResetRouter());
app.use('/api', createAvatarRouter());
app.use('/api', createRoomsRouter(roomManager).router);

app.use('/api', (_req, res) => {
  res.status(404).json({ error: 'API route not found' });
});

if (existsSync(FRONTEND_DIST)) {
  const NO_CACHE_FILES = /\.(html|webmanifest)$|(^|\/)(sw|registerSW|workbox-[^/]+)\.js$/i;
  app.use(
    express.static(FRONTEND_DIST, {
      setHeaders: (res, filePath) => {
        if (NO_CACHE_FILES.test(filePath)) {
          res.setHeader('Cache-Control', 'no-cache, no-store, must-revalidate');
          res.setHeader('Pragma', 'no-cache');
          res.setHeader('Expires', '0');
        } else if (filePath.includes('/assets/') || filePath.includes('\\assets\\')) {
          res.setHeader('Cache-Control', 'public, max-age=31536000, immutable');
        }
      },
    })
  );
  app.get('*', (_req, res) => {
    res.setHeader('Cache-Control', 'no-cache, no-store, must-revalidate');
    res.setHeader('Pragma', 'no-cache');
    res.setHeader('Expires', '0');
    res.sendFile(join(FRONTEND_DIST, 'index.html'));
  });
}

const server = http.createServer(app);
attachRoomsWebSocket(server, roomManager, { isAllowedOrigin });

server.listen(PORT, HOST, () => {
  console.log(`🎧 Musify server running on http://${HOST}:${PORT} (WS: /ws/rooms)`);
  console.log(`   Allowed origins: ${allowedOrigins.join(', ')}`);
  const adminDb = getAdminDbStatus();
  console.log(
    `   Admin DB sync: mode=${adminDb.mode}${adminDb.supabaseHost ? ` (host=${adminDb.supabaseHost})` : ''}`
  );
});
