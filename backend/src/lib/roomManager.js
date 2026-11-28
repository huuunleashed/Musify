import crypto from 'node:crypto';

export const MAX_ROOMS = 50;
export const MAX_MEMBERS_PER_ROOM = 30;
export const MAX_QUEUE_LENGTH = 500;
export const MAX_HISTORY = 50;
export const MAX_RECOMMENDATIONS = 50;
export const MAX_MESSAGES = 80;
export const MAX_CHAT_LENGTH = 300;
export const CHAT_RATE_WINDOW_MS = 10_000;
export const CHAT_RATE_MAX = 5;
export const EMPTY_ROOM_TTL_MS = 3 * 60 * 1000; // 3 phút không có người nghe -> tự xóa
export const HOST_DISCONNECT_GRACE_MS = 30 * 1000;

const CODE_CHARS = '23456789ABCDEFGHJKLMNPQRSTUVWXYZ';

function sanitizeString(value, maxLen = 120) {
  if (typeof value !== 'string') return '';
  return value.replace(/[\u0000-\u001f\u007f]/g, '').trim().slice(0, maxLen);
}

function sanitizeAvatarUrl(value) {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim().slice(0, 500);
  if (!trimmed) return null;
  if (
    trimmed.startsWith('/api/avatars/') ||
    trimmed.startsWith('https://') ||
    trimmed.startsWith('http://')
  ) {
    return trimmed;
  }
  return null;
}

export function sanitizeTrack(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const id = sanitizeString(String(raw.id || ''), 64);
  if (!id) return null;
  const title = sanitizeString(String(raw.title || 'Không rõ tên bài hát'), 180);
  const artist = sanitizeString(String(raw.artist || 'Không rõ nghệ sĩ'), 140);
  const thumbnail = sanitizeString(String(raw.thumbnail || ''), 500);
  const duration = Number.isFinite(Number(raw.duration))
    ? Math.max(0, Math.min(86400, Number(raw.duration)))
    : 0;
  return { id, title, artist, thumbnail, duration };
}

export function normalizeRoomCode(raw) {
  const cleaned = String(raw || '')
    .toUpperCase()
    .replace(/[^A-Z0-9-]/g, '')
    .trim();
  if (!cleaned) return '';
  if (cleaned.startsWith('AUR-')) return cleaned.slice(0, 10);
  if (cleaned.startsWith('AUR') && cleaned.length === 6) {
    return `AUR-${cleaned.slice(3)}`;
  }
  if (/^[A-Z0-9]{3}$/.test(cleaned)) {
    return `AUR-${cleaned}`;
  }
  return cleaned.slice(0, 10);
}

function makeId(prefix = 'id') {
  return `${prefix}_${crypto.randomBytes(6).toString('hex')}`;
}

export class RoomManager {
  constructor(options = {}) {
    this.rooms = new Map(); // code -> Room
    this.emptyTtlMs = options.emptyTtlMs ?? EMPTY_ROOM_TTL_MS;
    this.hostGraceMs = options.hostGraceMs ?? HOST_DISCONNECT_GRACE_MS;

    this._cleanupTimer = setInterval(() => {
      this.cleanupExpiredRooms();
    }, 30_000);
    if (typeof this._cleanupTimer.unref === 'function') {
      this._cleanupTimer.unref();
    }
  }

  destroy() {
    clearInterval(this._cleanupTimer);
    for (const room of this.rooms.values()) {
      if (room.hostGraceTimer) {
        clearTimeout(room.hostGraceTimer);
        room.hostGraceTimer = null;
      }
    }
    this.rooms.clear();
  }

  generateRoomCode() {
    // Prefer friendly numeric codes like AUR-839, fall back to alphanumeric
    for (let i = 0; i < 40; i++) {
      const num = crypto.randomInt(100, 1000);
      const code = `AUR-${num}`;
      if (!this.rooms.has(code)) return code;
    }
    for (let i = 0; i < 40; i++) {
      let suffix = '';
      for (let j = 0; j < 3; j++) {
        suffix += CODE_CHARS[crypto.randomInt(0, CODE_CHARS.length)];
      }
      const code = `AUR-${suffix}`;
      if (!this.rooms.has(code)) return code;
    }
    return `AUR-${crypto.randomBytes(2).toString('hex').toUpperCase()}`;
  }

  createRoom({
    hostUser,
    name,
    isPublic = true,
    allowGuestControl = false,
    requireApprovalForRequests = true,
    initialTrack = null,
  }) {
    this.cleanupExpiredRooms();

    // Enforce max 1 active room per user
    for (const existing of this.rooms.values()) {
      if (existing.hostUserId === hostUser.id) {
        const err = new Error(
          `Bạn đang mở phòng "${existing.name}" (${existing.code}). Mỗi người chỉ được mở tối đa 1 phòng cùng lúc.`
        );
        err.statusCode = 409;
        err.existingCode = existing.code;
        throw err;
      }
    }

    if (this.rooms.size >= MAX_ROOMS) {
      const err = new Error('Máy chủ đã đạt giới hạn 50 phòng đang hoạt động. Vui lòng thử lại sau.');
      err.statusCode = 429;
      throw err;
    }

    const hostName = sanitizeString(hostUser.name || 'Người dùng Musify', 60) || 'Người dùng Musify';
    const hostAvatarUrl = sanitizeAvatarUrl(hostUser.avatarUrl);
    const roomName =
      sanitizeString(name || '', 80) || `Phòng của ${hostName}`;

    const code = this.generateRoomCode();
    const now = Date.now();
    const cleanTrack = sanitizeTrack(initialTrack);

    const room = {
      code,
      name: roomName,
      isPublic: Boolean(isPublic),
      allowGuestControl: Boolean(allowGuestControl),
      requireApprovalForRequests: Boolean(requireApprovalForRequests),
      hostUserId: hostUser.id,
      hostName,
      hostAvatarUrl,
      createdAt: now,
      emptySince: now,
      hostGraceTimer: null,
      playback: {
        track: cleanTrack,
        isPlaying: false,
        positionSec: 0,
        updatedAt: now,
      },
      queue: [],
      history: cleanTrack
        ? [
            {
              id: makeId('hist'),
              track: cleanTrack,
              playedBy: {
                id: hostUser.id,
                name: hostName,
                avatarUrl: hostAvatarUrl,
              },
              playedAt: now,
            },
          ]
        : [],
      recommendations: [],
      members: new Map(), // userId -> { id, name, avatarUrl, joinedAt, sockets: Set<ws> }
      messages: [
        {
          id: makeId('msg'),
          type: 'system',
          user: null,
          text: `${hostName} đã tạo phòng "${roomName}".`,
          createdAt: now,
        },
      ],
      chatRate: new Map(), // userId -> number[]
    };

    this.rooms.set(code, room);
    return room;
  }

  getRoom(rawCode) {
    const code = normalizeRoomCode(rawCode);
    if (!code) return null;
    const room = this.rooms.get(code) || null;
    if (
      room &&
      room.members.size === 0 &&
      room.emptySince &&
      Date.now() - room.emptySince >= this.emptyTtlMs
    ) {
      if (room.hostGraceTimer) {
        clearTimeout(room.hostGraceTimer);
        room.hostGraceTimer = null;
      }
      this.rooms.delete(code);
      return null;
    }
    return room;
  }

  listPublicRooms() {
    this.cleanupExpiredRooms();
    const list = [];
    for (const room of this.rooms.values()) {
      if (!room.isPublic) continue;
      list.push(this.serializeRoomSummary(room));
    }
    // Sort by active listeners desc, then newest first
    list.sort((a, b) => b.memberCount - a.memberCount || b.createdAt - a.createdAt);
    return list;
  }

  getStats() {
    let totalListeners = 0;
    let publicRooms = 0;
    for (const room of this.rooms.values()) {
      totalListeners += room.members.size;
      if (room.isPublic) publicRooms += 1;
    }
    return {
      totalRooms: this.rooms.size,
      publicRooms,
      totalListeners,
    };
  }

  cleanupExpiredRooms(now = Date.now()) {
    for (const [code, room] of this.rooms.entries()) {
      if (room.members.size === 0 && room.emptySince && now - room.emptySince >= this.emptyTtlMs) {
        if (room.hostGraceTimer) {
          clearTimeout(room.hostGraceTimer);
          room.hostGraceTimer = null;
        }
        this.rooms.delete(code);
      }
    }
  }

  /* --------------------------- Serialization --------------------------- */

  serializeMembers(room) {
    const members = Array.from(room.members.values()).map((m) => ({
      id: m.id,
      name: m.name,
      avatarUrl: m.avatarUrl,
      joinedAt: m.joinedAt,
      isHost: m.id === room.hostUserId,
    }));
    members.sort((a, b) => {
      if (a.isHost !== b.isHost) return a.isHost ? -1 : 1;
      return a.joinedAt - b.joinedAt;
    });
    return members;
  }

  serializeRecommendations(room) {
    return room.recommendations
      .map((r) => ({
        id: r.id,
        track: r.track,
        note: r.note,
        by: r.by,
        votes: Array.from(r.votes),
        voteCount: r.votes.size,
        createdAt: r.createdAt,
      }))
      .sort((a, b) => b.voteCount - a.voteCount || a.createdAt - b.createdAt);
  }

  serializeRoomSummary(room) {
    const members = this.serializeMembers(room);
    const hostMember = room.members.get(room.hostUserId);
    return {
      code: room.code,
      name: room.name,
      isPublic: room.isPublic,
      allowGuestControl: room.allowGuestControl,
      requireApprovalForRequests: room.requireApprovalForRequests,
      hostUserId: room.hostUserId,
      hostName: hostMember?.name || room.hostName,
      hostAvatarUrl: hostMember?.avatarUrl ?? room.hostAvatarUrl,
      memberCount: room.members.size,
      membersPreview: members.slice(0, 4).map((m) => ({
        id: m.id,
        name: m.name,
        avatarUrl: m.avatarUrl,
      })),
      track: room.playback.track,
      isPlaying: room.playback.isPlaying,
      createdAt: room.createdAt,
    };
  }

  serializeRoomState(room) {
    const hostMember = room.members.get(room.hostUserId);
    return {
      code: room.code,
      name: room.name,
      isPublic: room.isPublic,
      allowGuestControl: room.allowGuestControl,
      requireApprovalForRequests: room.requireApprovalForRequests,
      hostUserId: room.hostUserId,
      hostName: hostMember?.name || room.hostName,
      hostAvatarUrl: hostMember?.avatarUrl ?? room.hostAvatarUrl,
      createdAt: room.createdAt,
      playback: { ...room.playback },
      queue: room.queue,
      history: room.history,
      recommendations: this.serializeRecommendations(room),
      members: this.serializeMembers(room),
      messages: room.messages,
      serverNow: Date.now(),
    };
  }

  /* --------------------------- Messaging Helpers --------------------------- */

  send(ws, event, payload) {
    if (!ws || ws.readyState !== 1) return;
    try {
      ws.send(JSON.stringify({ event, data: payload }));
    } catch {
      // ignore closed socket
    }
  }

  broadcast(room, event, payload, { excludeWs = null } = {}) {
    const raw = JSON.stringify({ event, data: payload });
    for (const member of room.members.values()) {
      for (const sock of member.sockets) {
        if (excludeWs && sock === excludeWs) continue;
        if (sock.readyState === 1) {
          try {
            sock.send(raw);
          } catch {
            // ignore
          }
        }
      }
    }
  }

  pushSystemMessage(room, text) {
    const msg = {
      id: makeId('sys'),
      type: 'system',
      user: null,
      text: sanitizeString(text, 240),
      createdAt: Date.now(),
    };
    room.messages.push(msg);
    if (room.messages.length > MAX_MESSAGES) {
      room.messages = room.messages.slice(-MAX_MESSAGES);
    }
    this.broadcast(room, 'chat:new', msg);
    return msg;
  }

  /* --------------------------- Membership Lifecycle --------------------------- */

  joinRoom(rawCode, user, ws) {
    const room = this.getRoom(rawCode);
    if (!room) {
      return { ok: false, error: 'Phòng không tồn tại hoặc đã đóng.' };
    }

    const existing = room.members.get(user.id);
    if (!existing && room.members.size >= MAX_MEMBERS_PER_ROOM) {
      return { ok: false, error: `Phòng đã đầy (tối đa ${MAX_MEMBERS_PER_ROOM} thành viên).` };
    }

    const cleanName = sanitizeString(user.name || 'Người dùng Musify', 60) || 'Người dùng Musify';
    const cleanAvatar = sanitizeAvatarUrl(user.avatarUrl);

    let isNewMember = false;
    if (existing) {
      existing.name = cleanName;
      if (cleanAvatar !== null) existing.avatarUrl = cleanAvatar;
      existing.sockets.add(ws);
    } else {
      isNewMember = true;
      room.members.set(user.id, {
        id: user.id,
        name: cleanName,
        avatarUrl: cleanAvatar,
        joinedAt: Date.now(),
        sockets: new Set([ws]),
      });
    }

    room.emptySince = null;

    // If the host reconnected during grace period, cancel transfer
    if (user.id === room.hostUserId) {
      room.hostName = cleanName;
      if (cleanAvatar !== null) room.hostAvatarUrl = cleanAvatar;
      if (room.hostGraceTimer) {
        clearTimeout(room.hostGraceTimer);
        room.hostGraceTimer = null;
      }
    } else if (!room.members.has(room.hostUserId) && room.members.size === 1) {
      // Room was empty and someone new entered: promote them to Host immediately
      room.hostUserId = user.id;
      room.hostName = cleanName;
      room.hostAvatarUrl = cleanAvatar;
    }

    // Send full state snapshot to joining socket
    this.send(ws, 'room:state', this.serializeRoomState(room));

    if (isNewMember) {
      this.broadcast(room, 'room:members', {
        hostUserId: room.hostUserId,
        members: this.serializeMembers(room),
      });
      if (user.id !== room.hostUserId || room.members.size > 1) {
        this.pushSystemMessage(room, `${cleanName} đã tham gia phòng.`);
      }
    }

    return { ok: true, room };
  }

  leaveRoom(rawCode, userId, ws) {
    const room = this.getRoom(rawCode);
    if (!room) return;
    const member = room.members.get(userId);
    if (!member) return;

    member.sockets.delete(ws);
    if (member.sockets.size > 0) {
      // User still has another open tab/connection
      return;
    }

    const leftName = member.name;
    room.members.delete(userId);

    if (room.members.size === 0) {
      room.emptySince = Date.now();
      if (room.hostGraceTimer) {
        clearTimeout(room.hostGraceTimer);
        room.hostGraceTimer = null;
      }
      return;
    }

    this.broadcast(room, 'room:members', {
      hostUserId: room.hostUserId,
      members: this.serializeMembers(room),
    });
    this.pushSystemMessage(room, `${leftName} đã rời phòng.`);

    // Auto-transfer host if host disconnected for > 30s
    if (userId === room.hostUserId && !room.hostGraceTimer) {
      room.hostGraceTimer = setTimeout(() => {
        room.hostGraceTimer = null;
        if (!this.rooms.has(room.code)) return;
        if (room.members.has(room.hostUserId)) return; // reconnected
        if (room.members.size === 0) return;

        // Pick earliest-joined online member
        let nextHost = null;
        for (const m of room.members.values()) {
          if (!nextHost || m.joinedAt < nextHost.joinedAt) {
            nextHost = m;
          }
        }
        if (nextHost) {
          room.hostUserId = nextHost.id;
          room.hostName = nextHost.name;
          room.hostAvatarUrl = nextHost.avatarUrl;
          this.broadcast(room, 'room:members', {
            hostUserId: room.hostUserId,
            members: this.serializeMembers(room),
          });
          this.pushSystemMessage(
            room,
            `Chủ phòng đã mất kết nối — ${nextHost.name} trở thành chủ phòng mới.`
          );
        }
      }, this.hostGraceMs);
      if (typeof room.hostGraceTimer.unref === 'function') {
        room.hostGraceTimer.unref();
      }
    }
  }

  closeRoom(rawCode, reason = 'Chủ phòng đã kết thúc phòng.') {
    const code = normalizeRoomCode(rawCode);
    if (!code) return false;
    const room = this.rooms.get(code);
    if (!room) return false;

    if (room.hostGraceTimer) {
      clearTimeout(room.hostGraceTimer);
      room.hostGraceTimer = null;
    }

    // Delete from map first so socket close handlers do not trigger leave/transfer broadcasts
    this.rooms.delete(code);

    const cleanReason = sanitizeString(reason || 'Chủ phòng đã kết thúc phòng.', 180)
      || 'Chủ phòng đã kết thúc phòng.';
    const payload = JSON.stringify({
      event: 'room:closed',
      data: { code, reason: cleanReason },
    });

    for (const member of room.members.values()) {
      for (const sock of member.sockets) {
        if (sock.readyState === 1) {
          try {
            sock.send(payload);
          } catch {
            // ignore
          }
        }
        try {
          sock.close(4004, 'Room closed');
        } catch {
          try {
            sock.terminate();
          } catch {
            // ignore
          }
        }
      }
    }

    room.members.clear();
    return true;
  }

  /* --------------------------- Event Handlers --------------------------- */

  handleMessage(rawCode, userId, ws, rawPayload) {
    const room = this.getRoom(rawCode);
    if (!room) {
      this.send(ws, 'room:error', { message: 'Phòng không tồn tại hoặc đã đóng.' });
      return;
    }
    const member = room.members.get(userId);
    if (!member) {
      this.send(ws, 'room:error', { message: 'Bạn chưa tham gia phòng này.' });
      return;
    }

    let parsed;
    try {
      parsed = typeof rawPayload === 'string' ? JSON.parse(rawPayload) : rawPayload;
    } catch {
      this.send(ws, 'room:error', { message: 'Gói tin không hợp lệ.' });
      return;
    }

    const event = String(parsed?.event || '');
    const data = parsed?.data && typeof parsed.data === 'object' ? parsed.data : {};
    const isHost = userId === room.hostUserId;
    const canControl = isHost || room.allowGuestControl;

    switch (event) {
      case 'ping': {
        this.send(ws, 'pong', { serverNow: Date.now() });
        return;
      }

      case 'playback:update':
      case 'playback:heartbeat': {
        if (event === 'playback:heartbeat' && !isHost) return;
        if (!canControl) {
          this.send(ws, 'room:error', {
            message: 'Chỉ chủ phòng mới có quyền điều khiển phát nhạc.',
          });
          return;
        }
        const track = data.track === null ? null : sanitizeTrack(data.track);
        const isPlaying = Boolean(data.isPlaying);
        const positionSec = Number.isFinite(Number(data.positionSec))
          ? Math.max(0, Number(data.positionSec))
          : 0;
        const now = Date.now();

        const prevTrackId = room.playback.track?.id || null;
        const nextTrackId = track?.id || null;

        // If the newly played track is at the head of room.queue, pop it automatically
        if (nextTrackId && nextTrackId !== prevTrackId && room.queue.length > 0) {
          const idx = room.queue.findIndex((t) => t.id === nextTrackId);
          if (idx === 0) {
            room.queue = room.queue.slice(1);
            this.broadcast(room, 'room:queue', { queue: room.queue });
          }
        }

        // Record newly played track into room history (avoid duplicate consecutive entries)
        if (nextTrackId && nextTrackId !== prevTrackId && room.history[0]?.track?.id !== nextTrackId) {
          room.history.unshift({
            id: makeId('hist'),
            track,
            playedBy: {
              id: member.id,
              name: member.name,
              avatarUrl: member.avatarUrl,
            },
            playedAt: now,
          });
          if (room.history.length > MAX_HISTORY) {
            room.history = room.history.slice(0, MAX_HISTORY);
          }
          this.broadcast(room, 'room:history', { history: room.history });
        }

        room.playback = {
          track,
          isPlaying,
          positionSec,
          updatedAt: now,
        };

        this.broadcast(
          room,
          'room:sync',
          {
            playback: { ...room.playback },
            serverNow: now,
            senderId: userId,
            forceSeek: Boolean(data.forceSeek),
            isHeartbeat: event === 'playback:heartbeat',
          },
          { excludeWs: ws }
        );
        return;
      }

      case 'queue:add': {
        if (!isHost && room.requireApprovalForRequests && !room.allowGuestControl) {
          this.send(ws, 'room:error', {
            message: 'Phòng đang bật chế độ duyệt đề xuất. Hãy dùng nút Đề xuất bài hát.',
          });
          return;
        }
        const track = sanitizeTrack(data.track);
        if (!track) {
          this.send(ws, 'room:error', { message: 'Thông tin bài hát không hợp lệ.' });
          return;
        }
        if (room.queue.length >= MAX_QUEUE_LENGTH) {
          this.send(ws, 'room:error', {
            message: `Hàng đợi chung đã đạt tối đa ${MAX_QUEUE_LENGTH} bài.`,
          });
          return;
        }
        if (room.queue.some((t) => t.id === track.id)) {
          this.send(ws, 'room:error', { message: 'Bài hát này đã có trong hàng đợi.' });
          return;
        }
        room.queue.push({
          ...track,
          addedBy: {
            id: member.id,
            name: member.name,
            avatarUrl: member.avatarUrl,
          },
          addedAt: Date.now(),
        });
        this.broadcast(room, 'room:queue', { queue: room.queue });
        this.pushSystemMessage(room, `${member.name} đã thêm "${track.title}" vào hàng đợi.`);
        return;
      }

      case 'queue:addBatch': {
        const replace = Boolean(data.replace);
        if (replace && !canControl) {
          this.send(ws, 'room:error', {
            message: 'Chỉ chủ phòng mới có quyền phát album mới cho cả phòng.',
          });
          return;
        }
        if (!isHost && room.requireApprovalForRequests && !room.allowGuestControl) {
          this.send(ws, 'room:error', {
            message: 'Phòng đang bật chế độ duyệt đề xuất. Hãy dùng nút Đề xuất bài hát.',
          });
          return;
        }
        const rawTracks = Array.isArray(data.tracks) ? data.tracks : [];
        const sourceName = sanitizeString(String(data.sourceName || 'Album'), 80) || 'Album';

        if (replace) {
          room.queue = [];
        }

        const existingIds = new Set(room.queue.map((t) => t.id));
        const now = Date.now();
        let addedCount = 0;

        for (const raw of rawTracks) {
          if (room.queue.length >= MAX_QUEUE_LENGTH) break;
          const track = sanitizeTrack(raw);
          if (!track || existingIds.has(track.id)) continue;
          existingIds.add(track.id);
          room.queue.push({
            ...track,
            addedBy: {
              id: member.id,
              name: member.name,
              avatarUrl: member.avatarUrl,
            },
            addedAt: now,
          });
          addedCount += 1;
        }

        if (!replace && addedCount === 0) {
          this.send(ws, 'room:error', {
            message:
              room.queue.length >= MAX_QUEUE_LENGTH
                ? `Hàng đợi chung đã đạt tối đa ${MAX_QUEUE_LENGTH} bài.`
                : 'Tất cả bài hát trong album đã có trong hàng đợi.',
          });
          return;
        }

        this.broadcast(room, 'room:queue', { queue: room.queue });
        if (replace) {
          this.pushSystemMessage(
            room,
            addedCount > 0
              ? `${member.name} đã phát album "${sourceName}" (+${addedCount} bài vào hàng đợi).`
              : `${member.name} đã phát album "${sourceName}".`
          );
        } else {
          this.pushSystemMessage(
            room,
            `${member.name} đã thêm ${addedCount} bài từ album "${sourceName}" vào hàng đợi.`
          );
        }
        return;
      }

      case 'queue:remove': {
        const trackId = sanitizeString(String(data.trackId || ''), 64);
        const idx = room.queue.findIndex((t) => t.id === trackId);
        if (idx === -1) return;
        const item = room.queue[idx];
        if (!isHost && item.addedBy?.id !== userId) {
          this.send(ws, 'room:error', {
            message: 'Bạn chỉ có thể xóa bài hát do mình thêm.',
          });
          return;
        }
        room.queue.splice(idx, 1);
        this.broadcast(room, 'room:queue', { queue: room.queue });
        return;
      }

      case 'recommend:add': {
        const track = sanitizeTrack(data.track);
        if (!track) {
          this.send(ws, 'room:error', { message: 'Thông tin bài hát đề xuất không hợp lệ.' });
          return;
        }
        const note = sanitizeString(data.note || '', 120);

        // Auto-approve mode: push directly into shared queue
        if (!room.requireApprovalForRequests) {
          if (room.queue.length >= MAX_QUEUE_LENGTH) {
            this.send(ws, 'room:error', {
              message: `Hàng đợi chung đã đạt tối đa ${MAX_QUEUE_LENGTH} bài.`,
            });
            return;
          }
          if (room.queue.some((t) => t.id === track.id)) {
            this.send(ws, 'room:error', { message: 'Bài hát này đã có trong hàng đợi.' });
            return;
          }
          room.queue.push({
            ...track,
            addedBy: {
              id: member.id,
              name: member.name,
              avatarUrl: member.avatarUrl,
            },
            note,
            addedAt: Date.now(),
          });
          this.broadcast(room, 'room:queue', { queue: room.queue });
          this.pushSystemMessage(
            room,
            `${member.name} đã thêm "${track.title}" vào hàng đợi${note ? ` ("${note}")` : ''}.`
          );
          return;
        }

        // Approval mode: add to recommendations list with voting
        const existingRec = room.recommendations.find((r) => r.track.id === track.id);
        if (existingRec) {
          existingRec.votes.add(userId);
          this.broadcast(room, 'room:recommendations', {
            recommendations: this.serializeRecommendations(room),
          });
          return;
        }
        if (room.recommendations.length >= MAX_RECOMMENDATIONS) {
          this.send(ws, 'room:error', {
            message: 'Danh sách đề xuất đang đầy, vui lòng chờ chủ phòng duyệt bớt.',
          });
          return;
        }

        room.recommendations.push({
          id: makeId('rec'),
          track,
          note,
          by: {
            id: member.id,
            name: member.name,
            avatarUrl: member.avatarUrl,
          },
          votes: new Set([userId]),
          createdAt: Date.now(),
        });

        this.broadcast(room, 'room:recommendations', {
          recommendations: this.serializeRecommendations(room),
        });
        this.pushSystemMessage(
          room,
          `${member.name} vừa đề xuất bài "${track.title}"${note ? ` — "${note}"` : ''}.`
        );
        return;
      }

      case 'recommend:vote': {
        const recommendId = sanitizeString(String(data.recommendId || ''), 64);
        const rec = room.recommendations.find((r) => r.id === recommendId);
        if (!rec) return;
        if (rec.votes.has(userId)) {
          rec.votes.delete(userId);
        } else {
          rec.votes.add(userId);
        }
        this.broadcast(room, 'room:recommendations', {
          recommendations: this.serializeRecommendations(room),
        });
        return;
      }

      case 'recommend:approve': {
        if (!isHost) {
          this.send(ws, 'room:error', { message: 'Chỉ chủ phòng mới có thể duyệt đề xuất.' });
          return;
        }
        const recommendId = sanitizeString(String(data.recommendId || ''), 64);
        const idx = room.recommendations.findIndex((r) => r.id === recommendId);
        if (idx === -1) return;
        if (room.queue.length >= MAX_QUEUE_LENGTH) {
          this.send(ws, 'room:error', {
            message: `Hàng đợi chung đã đạt tối đa ${MAX_QUEUE_LENGTH} bài.`,
          });
          return;
        }
        const [rec] = room.recommendations.splice(idx, 1);
        if (!room.queue.some((t) => t.id === rec.track.id)) {
          room.queue.push({
            ...rec.track,
            addedBy: rec.by,
            note: rec.note,
            addedAt: Date.now(),
          });
        }
        this.broadcast(room, 'room:recommendations', {
          recommendations: this.serializeRecommendations(room),
        });
        this.broadcast(room, 'room:queue', { queue: room.queue });
        this.pushSystemMessage(
          room,
          `${member.name} đã duyệt "${rec.track.title}" (đề xuất bởi ${rec.by.name}).`
        );
        return;
      }

      case 'recommend:reject': {
        const recommendId = sanitizeString(String(data.recommendId || ''), 64);
        const idx = room.recommendations.findIndex((r) => r.id === recommendId);
        if (idx === -1) return;
        const rec = room.recommendations[idx];
        if (!isHost && rec.by.id !== userId) {
          this.send(ws, 'room:error', {
            message: 'Bạn không có quyền gỡ đề xuất này.',
          });
          return;
        }
        room.recommendations.splice(idx, 1);
        this.broadcast(room, 'room:recommendations', {
          recommendations: this.serializeRecommendations(room),
        });
        return;
      }

      case 'chat:send': {
        const text = sanitizeString(data.text || '', MAX_CHAT_LENGTH);
        if (!text) return;

        const now = Date.now();
        const recent = (room.chatRate.get(userId) || []).filter(
          (ts) => now - ts < CHAT_RATE_WINDOW_MS
        );
        if (recent.length >= CHAT_RATE_MAX) {
          this.send(ws, 'room:error', {
            message: 'Bạn gửi tin nhắn quá nhanh. Vui lòng chờ vài giây.',
          });
          return;
        }
        recent.push(now);
        room.chatRate.set(userId, recent);

        // Resolve @mentions from explicit member IDs and/or @MemberName in text
        const mentionedMap = new Map();
        const rawMentions = Array.isArray(data.mentions) ? data.mentions : [];
        for (const rawId of rawMentions) {
          const targetMember = room.members.get(String(rawId || ''));
          if (targetMember) {
            mentionedMap.set(targetMember.id, {
              id: targetMember.id,
              name: targetMember.name,
            });
          }
        }
        const lowerText = text.toLowerCase();
        const membersByNameLen = Array.from(room.members.values()).sort(
          (a, b) => b.name.length - a.name.length
        );
        for (const m of membersByNameLen) {
          if (!m.name || mentionedMap.has(m.id)) continue;
          if (lowerText.includes(`@${m.name.toLowerCase()}`)) {
            mentionedMap.set(m.id, { id: m.id, name: m.name });
          }
        }
        const mentions = Array.from(mentionedMap.values());

        const msg = {
          id: makeId('msg'),
          type: 'user',
          user: {
            id: member.id,
            name: member.name,
            avatarUrl: member.avatarUrl,
            isHost,
          },
          text,
          mentions,
          createdAt: now,
        };
        room.messages.push(msg);
        if (room.messages.length > MAX_MESSAGES) {
          room.messages = room.messages.slice(-MAX_MESSAGES);
        }
        this.broadcast(room, 'chat:new', msg);
        return;
      }

      case 'room:settings': {
        if (!isHost) {
          this.send(ws, 'room:error', {
            message: 'Chỉ chủ phòng mới có thể thay đổi cài đặt phòng.',
          });
          return;
        }
        if (typeof data.isPublic === 'boolean') {
          room.isPublic = data.isPublic;
        }
        if (typeof data.allowGuestControl === 'boolean') {
          room.allowGuestControl = data.allowGuestControl;
        }
        if (typeof data.requireApprovalForRequests === 'boolean') {
          room.requireApprovalForRequests = data.requireApprovalForRequests;
        }
        if (typeof data.name === 'string') {
          const clean = sanitizeString(data.name, 80);
          if (clean) room.name = clean;
        }
        this.broadcast(room, 'room:settings', {
          name: room.name,
          isPublic: room.isPublic,
          allowGuestControl: room.allowGuestControl,
          requireApprovalForRequests: room.requireApprovalForRequests,
        });
        return;
      }

      case 'host:transfer': {
        if (!isHost) {
          this.send(ws, 'room:error', {
            message: 'Chỉ chủ phòng mới có thể chuyển quyền chủ phòng.',
          });
          return;
        }
        const targetUserId = sanitizeString(String(data.targetUserId || ''), 80);
        const target = room.members.get(targetUserId);
        if (!target || targetUserId === userId) {
          this.send(ws, 'room:error', { message: 'Thành viên được chọn không hợp lệ.' });
          return;
        }
        room.hostUserId = target.id;
        room.hostName = target.name;
        room.hostAvatarUrl = target.avatarUrl;
        this.broadcast(room, 'room:members', {
          hostUserId: room.hostUserId,
          members: this.serializeMembers(room),
        });
        this.pushSystemMessage(
          room,
          `${member.name} đã chuyển quyền chủ phòng cho ${target.name}.`
        );
        return;
      }

      case 'room:close': {
        if (!isHost) {
          this.send(ws, 'room:error', {
            message: 'Chỉ chủ phòng mới có thể kết thúc phòng.',
          });
          return;
        }
        this.closeRoom(room.code, `Chủ phòng ${member.name} đã kết thúc phòng.`);
        return;
      }

      default:
        break;
    }
  }
}
