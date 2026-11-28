import { Router } from 'express';
import { WebSocketServer } from 'ws';
import { verifySessionToken, verifySupabaseUserToken } from '../lib/adminStore.js';
import { RoomManager, normalizeRoomCode } from '../lib/roomManager.js';

const SAFE_ID_RE = /^[a-zA-Z0-9_.:-]{3,80}$/;

export async function resolveRoomUser(token, { displayName = '', avatarUrl = null } = {}) {
  const cleanToken = String(token || '').trim();
  if (!cleanToken) return null;

  // 1. Custom backend session token (local user or admin)
  const custom = verifySessionToken(cleanToken);
  if (custom?.sub && SAFE_ID_RE.test(String(custom.sub))) {
    const id = String(custom.sub);
    const emailPrefix =
      typeof custom.email === 'string' && custom.email.includes('@')
        ? custom.email.split('@')[0]
        : '';
    const fallbackName =
      custom.fullName || custom.username || emailPrefix || 'Người dùng Musify';
    return {
      id,
      name: String(displayName || '').trim() || fallbackName,
      avatarUrl: avatarUrl || null,
    };
  }

  // 2. Supabase access token
  const sb = await verifySupabaseUserToken(cleanToken);
  if (sb?.verified && sb.user?.id && SAFE_ID_RE.test(String(sb.user.id))) {
    const id = String(sb.user.id);
    const meta = sb.user.user_metadata || {};
    const emailPrefix =
      typeof sb.user.email === 'string' && sb.user.email.includes('@')
        ? sb.user.email.split('@')[0]
        : '';
    const fallbackName =
      meta.full_name || meta.name || meta.user_name || emailPrefix || 'Người dùng Musify';
    const fallbackAvatar = meta.avatar_url || null;
    return {
      id,
      name: String(displayName || '').trim() || fallbackName,
      avatarUrl: avatarUrl || fallbackAvatar,
    };
  }

  return null;
}

function extractBearerToken(req) {
  const header = req.headers.authorization || '';
  if (!header.startsWith('Bearer ')) return '';
  return header.slice(7).trim();
}

export function createRoomsRouter(roomManager = new RoomManager()) {
  const router = Router();

  // GET /api/rooms — list all active public rooms
  router.get('/rooms', (_req, res) => {
    res.json({
      rooms: roomManager.listPublicRooms(),
      serverNow: Date.now(),
    });
  });

  // GET /api/rooms/:code — preview a room before joining
  router.get('/rooms/:code', (req, res) => {
    const code = normalizeRoomCode(req.params.code);
    const room = roomManager.getRoom(code);
    if (!room) {
      return res.status(404).json({ error: 'Không tìm thấy phòng hoặc phòng đã đóng.' });
    }
    return res.json({
      room: roomManager.serializeRoomSummary(room),
      serverNow: Date.now(),
    });
  });

  // POST /api/rooms — create a new Listen Together room (requires auth)
  router.post('/rooms', async (req, res) => {
    const token = extractBearerToken(req);
    const user = await resolveRoomUser(token, {
      displayName: req.body?.displayName,
      avatarUrl: req.body?.avatarUrl,
    });
    if (!user) {
      return res
        .status(401)
        .json({ error: 'Vui lòng đăng nhập để tạo phòng Nghe cùng nhau.' });
    }

    try {
      const room = roomManager.createRoom({
        hostUser: user,
        name: req.body?.name,
        isPublic: req.body?.isPublic !== false,
        allowGuestControl: Boolean(req.body?.allowGuestControl),
        requireApprovalForRequests: req.body?.requireApprovalForRequests !== false,
        initialTrack: req.body?.initialTrack || null,
      });

      return res.status(201).json({
        code: room.code,
        room: roomManager.serializeRoomSummary(room),
      });
    } catch (err) {
      return res.status(err.statusCode || 400).json({
        error: err.message || 'Không thể tạo phòng lúc này.',
        ...(err.existingCode ? { existingCode: err.existingCode } : {}),
      });
    }
  });

  // DELETE /api/rooms/:code — end a room immediately (host only)
  router.delete('/rooms/:code', async (req, res) => {
    const token = extractBearerToken(req);
    const user = await resolveRoomUser(token);
    if (!user) {
      return res.status(401).json({ error: 'Vui lòng đăng nhập để kết thúc phòng.' });
    }

    const code = normalizeRoomCode(req.params.code);
    const room = roomManager.getRoom(code);
    if (!room) {
      return res.status(404).json({ error: 'Không tìm thấy phòng hoặc phòng đã đóng.' });
    }
    if (room.hostUserId !== user.id) {
      return res.status(403).json({ error: 'Chỉ chủ phòng mới có thể kết thúc phòng.' });
    }

    roomManager.closeRoom(room.code, `Chủ phòng ${user.name} đã kết thúc phòng.`);
    return res.json({ ok: true, code: room.code });
  });

  return { router, roomManager };
}

export function attachRoomsWebSocket(
  httpServer,
  roomManager,
  { isAllowedOrigin = () => true, resolveUser = resolveRoomUser } = {}
) {
  const wss = new WebSocketServer({
    noServer: true,
    maxPayload: 512 * 1024, // 512KB max message size (supports large album batches up to 500 tracks)
  });

  // Keepalive ping/pong to reap dead mobile/network sockets
  const heartbeatInterval = setInterval(() => {
    for (const ws of wss.clients) {
      if (ws.isAlive === false) {
        try {
          ws.terminate();
        } catch {
          // ignore
        }
        continue;
      }
      ws.isAlive = false;
      try {
        ws.ping();
      } catch {
        // ignore
      }
    }
  }, 30_000);
  if (typeof heartbeatInterval.unref === 'function') {
    heartbeatInterval.unref();
  }

  wss.on('close', () => {
    clearInterval(heartbeatInterval);
  });

  httpServer.on('upgrade', async (req, socket, head) => {
    let url;
    try {
      url = new URL(req.url || '/', `http://${req.headers.host || 'localhost'}`);
    } catch {
      socket.write('HTTP/1.1 400 Bad Request\r\n\r\n');
      socket.destroy();
      return;
    }

    if (url.pathname !== '/ws/rooms') {
      socket.write('HTTP/1.1 404 Not Found\r\n\r\n');
      socket.destroy();
      return;
    }

    const origin = req.headers.origin;
    if (origin && !isAllowedOrigin(origin)) {
      socket.write('HTTP/1.1 403 Forbidden\r\n\r\n');
      socket.destroy();
      return;
    }

    const code = normalizeRoomCode(url.searchParams.get('code') || '');
    const token = url.searchParams.get('token') || '';
    const displayName = url.searchParams.get('name') || '';
    const avatarUrl = url.searchParams.get('avatar') || null;

    if (!code) {
      socket.write('HTTP/1.1 400 Bad Request\r\n\r\n');
      socket.destroy();
      return;
    }

    const user = await resolveUser(token, { displayName, avatarUrl });
    if (!user) {
      socket.write('HTTP/1.1 401 Unauthorized\r\n\r\n');
      socket.destroy();
      return;
    }

    wss.handleUpgrade(req, socket, head, (ws) => {
      ws.isAlive = true;
      ws.on('pong', () => {
        ws.isAlive = true;
      });

      const joined = roomManager.joinRoom(code, user, ws);
      if (!joined.ok) {
        roomManager.send(ws, 'room:error', { message: joined.error, fatal: true });
        try {
          ws.close(4004, joined.error);
        } catch {
          ws.terminate();
        }
        return;
      }

      ws.on('message', (raw) => {
        const text = typeof raw === 'string' ? raw : raw.toString('utf8');
        roomManager.handleMessage(code, user.id, ws, text);
      });

      ws.on('close', () => {
        roomManager.leaveRoom(code, user.id, ws);
      });

      ws.on('error', () => {
        roomManager.leaveRoom(code, user.id, ws);
      });
    });
  });

  return wss;
}
