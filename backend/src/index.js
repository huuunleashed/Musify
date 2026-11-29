// The Express half of the Musify API: Listen Together (rooms and their
// WebSocket) until they move to the Rust server too. Everything else, accounts
// included, is answered by Rust, which sits in front of this server, forwards
// what it does not answer, and says who is calling (lib/identity.js).
import 'dotenv/config';
import http from 'node:http';
import express from 'express';
import cors from 'cors';
import compression from 'compression';

import { createRoomsRouter, attachRoomsWebSocket } from './routes/rooms.js';
import { RoomManager } from './lib/roomManager.js';

const PORT = Number(process.env.PORT) || 4001;
// Loopback only: the identity header is trusted because nothing but the Rust
// server on this machine can reach this port.
const HOST = process.env.HOST || '127.0.0.1';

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
      ['http:', 'https:', 'capacitor:', 'ionic:'].includes(parsed.protocol) &&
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
  origin: (origin, callback) => callback(null, isAllowedOrigin(origin)),
  credentials: true,
  methods: ['GET', 'POST', 'DELETE', 'OPTIONS'],
  allowedHeaders: ['Content-Type', 'Authorization', 'Accept', 'X-Requested-With'],
  maxAge: 600,
};

const app = express();
app.disable('x-powered-by');
// Proxies in front whose X-Forwarded-For is believed: the Rust front door, plus any
// hosting proxy before it (TRUST_PROXY=2 behind one).
app.set('trust proxy', Number(process.env.TRUST_PROXY ?? 1));
app.use(cors(corsOptions));
app.options('*', cors(corsOptions));
app.use(express.json({ limit: '512kb' }));

app.use((_req, res, next) => {
  res.setHeader('X-Content-Type-Options', 'nosniff');
  res.setHeader('Referrer-Policy', 'strict-origin-when-cross-origin');
  res.setHeader('Cross-Origin-Resource-Policy', 'cross-origin');
  next();
});

// Bounded general API rate limiter (excludes OPTIONS preflight & health checks)
const apiRateHits = new Map();
const API_RATE_WINDOW_MS = 60 * 1000;
const API_RATE_MAX_REQUESTS = 600;
app.use('/api', (req, res, next) => {
  if (req.method === 'OPTIONS' || req.originalUrl === '/api/health') return next();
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

// Liveness, passed through by the Rust server's own /api/health.
app.get('/api/health', (_req, res) => {
  res.json({ ok: true, status: 'healthy' });
});

// For the admin Server tab. Outside /api, so the Rust server never forwards it.
app.get('/internal/rooms/stats', (_req, res) => {
  res.json(roomManager.getStats());
});

app.use('/api', createRoomsRouter(roomManager).router);

app.use('/api', (_req, res) => {
  res.status(404).json({ error: 'API route not found' });
});

const server = http.createServer(app);
attachRoomsWebSocket(server, roomManager, { isAllowedOrigin });

server.listen(PORT, HOST, () => {
  console.log(`Musify rooms server on http://${HOST}:${PORT} (WS: /ws/rooms)`);
  console.log(`   Allowed origins: ${allowedOrigins.join(', ')}`);
});
