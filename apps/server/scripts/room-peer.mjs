// A second member for testing Listen Together by hand.
//
//   node apps/server/scripts/room-peer.mjs          (stack running; see smoke.mjs)
//
// It registers a throwaway local account, has the local admin approve it, signs
// in, and then waits for instructions on a control port so a person (or an
// agent) can drive it while watching the web app in a browser:
//
//   curl -s localhost:4599/state                       what it has seen so far
//   curl -s -XPOST localhost:4599/create -d '{"name":"Thử"}'
//   curl -s -XPOST localhost:4599/join   -d '{"code":"AUR-123"}'
//   curl -s -XPOST localhost:4599/send   -d '{"event":"chat:send","data":{"text":"chào"}}'
//   curl -s -XPOST localhost:4599/leave
//   curl -s -XPOST localhost:4599/quit                 deletes the account and exits
//
// Local only: it uses the admin account from apps/server/.env and prints no secrets.

import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..', '..');
const base = process.env.MUSIFY_URL ?? 'http://127.0.0.1:4000';
const controlPort = Number(process.env.PEER_PORT ?? 4599);
const WebSocket = createRequire(join(repo, 'backend', 'package.json'))('ws');

const env = Object.fromEntries(
  readFileSync(join(repo, 'apps', 'server', '.env'), 'utf8')
    .split(/\r?\n/)
    .filter((line) => line && !line.startsWith('#') && line.includes('='))
    .map((line) => [line.slice(0, line.indexOf('=')), line.slice(line.indexOf('=') + 1)]),
);

const post = async (path, body, token) => {
  const response = await fetch(base + path, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
    },
    body: JSON.stringify(body ?? {}),
  });
  const json = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(`${path} → ${response.status} ${json.error ?? ''}`);
  return json;
};

// --- A throwaway account ------------------------------------------------------
const name = process.env.PEER_NAME ?? 'Khách Thử';
const email = `peer-${randomBytes(4).toString('hex')}@musify.test`;
const password = randomBytes(18).toString('base64url');

const admin = await post('/api/admin/login', {
  username: env.ADMIN_USERNAME,
  password: env.ADMIN_PASSWORD,
});
const request = await post('/api/auth/register-request', {
  email,
  fullName: name,
  password,
  note: 'room-peer.mjs',
});
const requestId = request.request?.id;
if (!requestId) throw new Error('registration did not return a request id');
await post(`/api/admin/requests/${encodeURIComponent(requestId)}/approve`, {}, admin.token);
const session = await post('/api/auth/login', { email, password });
const me = session.user;
console.log(`peer ready: ${name} (${me.id}), control on :${controlPort}`);

// --- The room connection ------------------------------------------------------
let socket = null;
let code = null;
const seen = [];
const room = { playback: null, queue: [], suggestions: [], members: [], hostUserId: null };

const note = (event, data) => {
  seen.push({ at: Date.now(), event, data });
  if (seen.length > 200) seen.shift();
};

function connect(roomCode) {
  socket?.close();
  code = roomCode;
  const url = `${base.replace('http', 'ws')}/ws/rooms?${new URLSearchParams({
    code: roomCode,
    token: session.token,
    name,
  })}`;
  const ws = new WebSocket(url);
  socket = ws;
  ws.on('open', () => note('(open)', {}));
  ws.on('close', (closeCode) => note('(close)', { code: closeCode }));
  ws.on('error', (error) => note('(error)', { message: error.message }));
  ws.on('message', (raw) => {
    const { event, data } = JSON.parse(raw.toString('utf8'));
    switch (event) {
      case 'room:state':
        Object.assign(room, {
          playback: data.playback,
          queue: data.queue,
          suggestions: data.recommendations,
          members: data.members,
          hostUserId: data.hostUserId,
        });
        note(event, { members: data.members.length, track: data.playback.track?.title ?? null });
        break;
      case 'room:sync':
        room.playback = data.playback;
        note(event, {
          track: data.playback.track?.title ?? null,
          isPlaying: data.playback.isPlaying,
          positionSec: Math.round(data.playback.positionSec * 10) / 10,
          forceSeek: data.forceSeek,
          isHeartbeat: data.isHeartbeat,
        });
        break;
      case 'room:queue':
        room.queue = data.queue;
        note(event, { titles: data.queue.map((track) => track.title) });
        break;
      case 'room:recommendations':
        room.suggestions = data.recommendations;
        note(event, {
          items: data.recommendations.map((item) => ({
            id: item.id,
            title: item.track.title,
            votes: item.voteCount,
          })),
        });
        break;
      case 'room:members':
        room.members = data.members;
        room.hostUserId = data.hostUserId;
        note(event, { hostUserId: data.hostUserId, names: data.members.map((m) => m.name) });
        break;
      case 'chat:new':
        note(event, { from: data.user?.name ?? '(system)', text: data.text });
        break;
      default:
        note(event, data);
    }
  });
}

// --- Control ------------------------------------------------------------------
const readBody = (request) =>
  new Promise((resolve) => {
    let text = '';
    request.on('data', (chunk) => (text += chunk));
    request.on('end', () => {
      try {
        resolve(text ? JSON.parse(text) : {});
      } catch {
        resolve({});
      }
    });
  });

const control = createServer(async (request, response) => {
  const reply = (status, body) => {
    response.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8' });
    response.end(JSON.stringify(body, null, 1));
  };
  const body = await readBody(request);
  try {
    switch (`${request.method} ${request.url?.split('?')[0]}`) {
      case 'GET /state': {
        const last = Number(new URL(request.url, 'http://x').searchParams.get('last') ?? 12);
        reply(200, { me: me.id, code, connected: socket?.readyState === 1, room, seen: seen.slice(-last) });
        return;
      }
      case 'POST /create': {
        const created = await post(
          '/api/rooms',
          { name: 'Phòng của peer', isPublic: true, ...body, displayName: name },
          session.token,
        );
        connect(created.code);
        reply(200, { code: created.code });
        return;
      }
      case 'POST /join':
        connect(String(body.code ?? ''));
        reply(200, { code });
        return;
      case 'POST /send':
        if (socket?.readyState !== 1) {
          reply(409, { error: 'not connected' });
          return;
        }
        socket.send(JSON.stringify({ event: body.event, data: body.data ?? {} }));
        reply(200, { sent: body.event });
        return;
      case 'POST /leave':
        socket?.close();
        socket = null;
        reply(200, { left: code });
        return;
      case 'POST /quit':
        socket?.close();
        await fetch(`${base}/api/admin/users/${encodeURIComponent(me.id)}`, {
          method: 'DELETE',
          headers: { Authorization: `Bearer ${admin.token}` },
        });
        reply(200, { deleted: me.id });
        control.close();
        process.exit(0);
        return;
      default:
        reply(404, { error: 'unknown command' });
    }
  } catch (error) {
    reply(500, { error: error.message });
  }
});
control.listen(controlPort, '127.0.0.1');
