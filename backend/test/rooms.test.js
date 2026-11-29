import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import express from 'express';
import WebSocket from 'ws';
import { RoomManager, normalizeRoomCode } from '../src/lib/roomManager.js';
import {
  createRoomsRouter,
  attachRoomsWebSocket,
  resolveRoomUser,
} from '../src/routes/rooms.js';
import { identityHeader } from '../src/lib/identity.js';

function waitForEvent(ws, expectedEvent, timeoutMs = 3000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      ws.off('message', onMsg);
      reject(new Error(`Timed out waiting for event "${expectedEvent}"`));
    }, timeoutMs);

    function onMsg(raw) {
      const msg = JSON.parse(raw.toString('utf8'));
      if (msg.event === expectedEvent) {
        clearTimeout(timer);
        ws.off('message', onMsg);
        resolve(msg.data);
      }
    }
    ws.on('message', onMsg);
  });
}

test('normalizeRoomCode handles full, compact, and suffix forms', () => {
  assert.equal(normalizeRoomCode('aur-839'), 'AUR-839');
  assert.equal(normalizeRoomCode('AUR839'), 'AUR-839');
  assert.equal(normalizeRoomCode('839'), 'AUR-839');
  assert.equal(normalizeRoomCode('  aur-abc '), 'AUR-ABC');
});

test('resolveRoomUser trusts only the identity the Rust server attached', () => {
  const req = (header) => ({ headers: header ? { 'x-musify-user': header } : {} });
  const owner = identityHeader({ id: '0b9f7c1e-5a2d-4c3b', name: 'Chủ phòng', email: '' });
  assert.deepEqual(resolveRoomUser(req(owner), { displayName: '' }), {
    id: '0b9f7c1e-5a2d-4c3b',
    name: 'Chủ phòng',
    avatarUrl: null,
  });
  // The name a listener chose wins over the account's.
  assert.equal(resolveRoomUser(req(owner), { displayName: 'Minh' }).name, 'Minh');
  assert.equal(resolveRoomUser(req(null)), null);
  assert.equal(resolveRoomUser(req('not base64 json')), null);
  assert.equal(resolveRoomUser(req(identityHeader({ id: '../etc/passwd' }))), null);
});

test('RoomManager public vs private listing and empty room cleanup', () => {
  const manager = new RoomManager({ emptyTtlMs: 50 });
  try {
    const pub = manager.createRoom({
      hostUser: { id: 'u-host-1', name: 'An', avatarUrl: null },
      name: 'Nhạc Chill',
      isPublic: true,
    });
    manager.createRoom({
      hostUser: { id: 'u-host-2', name: 'Bình', avatarUrl: null },
      name: 'Phòng Kín',
      isPublic: false,
    });

    const listed = manager.listPublicRooms();
    assert.equal(listed.length, 1);
    assert.equal(listed[0].code, pub.code);
    assert.equal(listed[0].name, 'Nhạc Chill');

    // Same host cannot open a 2nd room while 1st room is still active
    assert.throws(
      () =>
        manager.createRoom({
          hostUser: { id: 'u-host-1', name: 'An', avatarUrl: null },
          name: 'Phòng Thứ 2',
          isPublic: true,
        }),
      (err) => err.statusCode === 409 && err.existingCode === pub.code
    );

    // Simulate expiry past emptyTtlMs
    manager.cleanupExpiredRooms(Date.now() + 100);
    assert.equal(manager.rooms.size, 0);
  } finally {
    manager.destroy();
  }
});

test('End-to-end WebSocket room sync, recommendations, voting, approval, chat & host transfer', async () => {
  const manager = new RoomManager({ hostGraceMs: 120 });
  const app = express();
  app.use(express.json());
  app.use('/api', createRoomsRouter(manager).router);

  const server = http.createServer(app);
  const fakeUsers = {
    'tok-host': { id: 'user_host', name: 'Minh', avatarUrl: null },
    'tok-guest': { id: 'user_guest', name: 'Lan', avatarUrl: null },
  };
  const wss = attachRoomsWebSocket(server, manager, {
    isAllowedOrigin: () => true,
    resolveUser: async (_req, url) => fakeUsers[url.searchParams.get('token')] || null,
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();

  try {
    const room = manager.createRoom({
      hostUser: fakeUsers['tok-host'],
      name: 'Đêm Nhạc Indie',
      isPublic: true,
      allowGuestControl: false,
      requireApprovalForRequests: true,
    });

    const hostWs = new WebSocket(`ws://127.0.0.1:${port}/ws/rooms?code=${room.code}&token=tok-host`);
    const hostStatePromise = waitForEvent(hostWs, 'room:state');
    await new Promise((r) => hostWs.once('open', r));
    const hostState = await hostStatePromise;
    assert.equal(hostState.code, room.code);
    assert.equal(hostState.hostUserId, 'user_host');

    const guestWs = new WebSocket(`ws://127.0.0.1:${port}/ws/rooms?code=${room.code}&token=tok-guest`);
    const guestStatePromise = waitForEvent(guestWs, 'room:state');
    await new Promise((r) => guestWs.once('open', r));
    const guestState = await guestStatePromise;
    assert.equal(guestState.members.length, 2);

    // 1. Host updates playback -> Guest receives room:sync & room:history
    const syncPromise = waitForEvent(guestWs, 'room:sync');
    const historyPromise = waitForEvent(guestWs, 'room:history');
    hostWs.send(
      JSON.stringify({
        event: 'playback:update',
        data: {
          track: {
            id: 'trk-001',
            title: 'Nơi Này Có Anh',
            artist: 'Sơn Tùng M-TP',
            thumbnail: 'https://example.com/thumb.jpg',
            duration: 260,
          },
          isPlaying: true,
          positionSec: 42.5,
        },
      })
    );
    const [syncData, historyData] = await Promise.all([syncPromise, historyPromise]);
    assert.equal(syncData.playback.track.id, 'trk-001');
    assert.equal(syncData.playback.isPlaying, true);
    assert.equal(syncData.playback.positionSec, 42.5);
    assert.equal(typeof syncData.serverNow, 'number');
    assert.equal(historyData.history.length, 1);
    assert.equal(historyData.history[0].track.id, 'trk-001');
    assert.equal(historyData.history[0].playedBy.id, 'user_host');

    // 2. Guest recommends a song -> both receive room:recommendations
    const hostRecPromise = waitForEvent(hostWs, 'room:recommendations');
    const guestRecPromise = waitForEvent(guestWs, 'room:recommendations');
    guestWs.send(
      JSON.stringify({
        event: 'recommend:add',
        data: {
          track: {
            id: 'trk-002',
            title: 'Lạc Trôi',
            artist: 'Sơn Tùng M-TP',
            thumbnail: '',
            duration: 230,
          },
          note: 'Bài này chill lắm!',
        },
      })
    );
    const [recList] = await Promise.all([hostRecPromise, guestRecPromise]);
    assert.equal(recList.recommendations.length, 1);
    const recId = recList.recommendations[0].id;
    assert.equal(recList.recommendations[0].voteCount, 1);

    // 3. Host upvotes -> voteCount becomes 2
    const votePromise = waitForEvent(guestWs, 'room:recommendations');
    hostWs.send(JSON.stringify({ event: 'recommend:vote', data: { recommendId: recId } }));
    const voted = await votePromise;
    assert.equal(voted.recommendations[0].voteCount, 2);

    // 4. Host approves -> moves to shared queue
    const queuePromise = waitForEvent(guestWs, 'room:queue');
    hostWs.send(JSON.stringify({ event: 'recommend:approve', data: { recommendId: recId } }));
    const queueData = await queuePromise;
    assert.equal(queueData.queue.length, 1);
    assert.equal(queueData.queue[0].id, 'trk-002');

    // 4b. Host batch-adds album tracks (append, deduplicating trk-002)
    const batchAppendPromise = waitForEvent(guestWs, 'room:queue');
    hostWs.send(
      JSON.stringify({
        event: 'queue:addBatch',
        data: {
          sourceName: 'Album Chill',
          replace: false,
          tracks: [
            { id: 'trk-002', title: 'Đưa Nhau Đi Trốn', artist: 'Đen', thumbnail: '', duration: 220 },
            { id: 'trk-003', title: 'Lối Nhỏ', artist: 'Đen', thumbnail: '', duration: 250 },
            { id: 'trk-004', title: 'Mười Năm', artist: 'Đen', thumbnail: '', duration: 260 },
          ],
        },
      })
    );
    const batchAppended = await batchAppendPromise;
    assert.equal(batchAppended.queue.length, 3);
    assert.deepEqual(
      batchAppended.queue.map((t) => t.id),
      ['trk-002', 'trk-003', 'trk-004']
    );

    // 4c. Host replaces queue when playing an album
    const batchReplacePromise = waitForEvent(guestWs, 'room:queue');
    hostWs.send(
      JSON.stringify({
        event: 'queue:addBatch',
        data: {
          sourceName: 'Album Mới',
          replace: true,
          tracks: [
            { id: 'trk-010', title: 'Bài A', artist: 'Ca sĩ A', thumbnail: '', duration: 200 },
          ],
        },
      })
    );
    const batchReplaced = await batchReplacePromise;
    assert.equal(batchReplaced.queue.length, 1);
    assert.equal(batchReplaced.queue[0].id, 'trk-010');

    // 5. Chat message + @mention resolution
    const chatPromise = waitForEvent(hostWs, 'chat:new');
    guestWs.send(JSON.stringify({ event: 'chat:send', data: { text: '@Minh Hello mọi người!' } }));
    const chatMsg = await chatPromise;
    assert.equal(chatMsg.type, 'user');
    assert.equal(chatMsg.text, '@Minh Hello mọi người!');
    assert.deepEqual(chatMsg.mentions, [{ id: 'user_host', name: 'Minh' }]);

    // 6. Auto host transfer when host disconnects past grace period
    const newHostPromise = new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('Timed out waiting for host transfer')), 2000);
      guestWs.on('message', (raw) => {
        const msg = JSON.parse(raw.toString('utf8'));
        if (msg.event === 'room:members' && msg.data.hostUserId === 'user_guest') {
          clearTimeout(timer);
          resolve(msg.data);
        }
      });
    });
    hostWs.close();
    const membersAfterTransfer = await newHostPromise;
    assert.equal(membersAfterTransfer.hostUserId, 'user_guest');

    guestWs.close();
  } finally {
    wss.close();
    server.close();
    manager.destroy();
  }
});

test('Host can end room via room:close and non-host is rejected', async () => {
  const manager = new RoomManager();
  const app = express();
  app.use(express.json());
  app.use('/api', createRoomsRouter(manager).router);

  const server = http.createServer(app);
  const fakeUsers = {
    'tok-host': { id: 'user_host', name: 'Minh', avatarUrl: null },
    'tok-guest': { id: 'user_guest', name: 'Lan', avatarUrl: null },
  };
  const wss = attachRoomsWebSocket(server, manager, {
    isAllowedOrigin: () => true,
    resolveUser: async (_req, url) => fakeUsers[url.searchParams.get('token')] || null,
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();

  try {
    const room = manager.createRoom({
      hostUser: fakeUsers['tok-host'],
      name: 'Phòng Sắp Đóng',
      isPublic: true,
    });

    const hostWs = new WebSocket(`ws://127.0.0.1:${port}/ws/rooms?code=${room.code}&token=tok-host`);
    const hostStateP = waitForEvent(hostWs, 'room:state');
    await new Promise((r) => hostWs.once('open', r));
    await hostStateP;

    const guestWs = new WebSocket(`ws://127.0.0.1:${port}/ws/rooms?code=${room.code}&token=tok-guest`);
    const guestStateP = waitForEvent(guestWs, 'room:state');
    await new Promise((r) => guestWs.once('open', r));
    await guestStateP;

    // Guest attempting room:close should get room:error and room stays open
    const guestErrP = waitForEvent(guestWs, 'room:error');
    guestWs.send(JSON.stringify({ event: 'room:close', data: {} }));
    const errData = await guestErrP;
    assert.match(errData.message, /chủ phòng/i);
    assert.ok(manager.getRoom(room.code));

    // Host ending room broadcasts room:closed to all members and removes room
    const hostClosedP = waitForEvent(hostWs, 'room:closed');
    const guestClosedP = waitForEvent(guestWs, 'room:closed');
    hostWs.send(JSON.stringify({ event: 'room:close', data: {} }));
    const [hostClosed, guestClosed] = await Promise.all([hostClosedP, guestClosedP]);

    assert.equal(hostClosed.code, room.code);
    assert.equal(guestClosed.code, room.code);
    assert.equal(manager.getRoom(room.code), null);
    assert.equal(manager.listPublicRooms().length, 0);
  } finally {
    wss.close();
    server.close();
    manager.destroy();
  }
});
