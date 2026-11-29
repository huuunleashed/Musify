import { Router } from 'express';
import { WebSocketServer } from 'ws';
import { identityOf } from '../lib/identity.js';
import { RoomManager, normalizeRoomCode } from '../lib/roomManager.js';

/**
 * The room member a request stands for: the account the Rust server vouched
 * for, under the name and picture the listener chose to show.
 */
export function resolveRoomUser(req, { displayName = '', avatarUrl = null } = {}) {
  const account = identityOf(req);
  if (!account) return null;
  const emailPrefix = account.email.includes('@') ? account.email.split('@')[0] : '';
  return {
    id: account.id,
    name:
      String(displayName || '').trim().slice(0, 80) ||
      account.name ||
      emailPrefix ||
      'Người dùng Musify',
    avatarUrl: typeof avatarUrl === 'string' && avatarUrl ? avatarUrl : null,
  };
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
    const user = resolveRoomUser(req, {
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
    const user = resolveRoomUser(req);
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
  {
    isAllowedOrigin = () => true,
    resolveUser = (req, url) =>
      resolveRoomUser(req, {
        displayName: url.searchParams.get('name') || '',
        avatarUrl: url.searchParams.get('avatar') || null,
      }),
  } = {}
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

    if (!code) {
      socket.write('HTTP/1.1 400 Bad Request\r\n\r\n');
      socket.destroy();
      return;
    }

    const user = await resolveUser(req, url);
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
