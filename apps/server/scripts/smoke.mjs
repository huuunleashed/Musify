// End-to-end smoke test for the Rust front door against a running stack.
//
//   node apps/server/scripts/smoke.mjs            (Rust on 4000, Express on 4001)
//   MUSIFY_URL=http://127.0.0.1:4000 node …
//
// It logs in with the local owner account from apps/server/.env, so it only
// works against a local server. Nothing is printed that could reveal the
// password. It makes a throwaway listener (@musify.test) and deletes it again.

import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..', '..');
const base = process.env.MUSIFY_URL ?? 'http://127.0.0.1:4000';
// `ws` is a dependency of the Express server; borrow it rather than add one here.
const WebSocket = createRequire(join(repo, 'backend', 'package.json'))('ws');

const env = Object.fromEntries(
  readFileSync(join(repo, 'apps', 'server', '.env'), 'utf8')
    .split(/\r?\n/)
    .filter((line) => line && !line.startsWith('#') && line.includes('='))
    .map((line) => [line.slice(0, line.indexOf('=')), line.slice(line.indexOf('=') + 1)]),
);

const results = [];
const check = (name, pass, detail = '') => {
  results.push(pass);
  console.log(`${pass ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`);
};

const json = async (path, init) => {
  const response = await fetch(base + path, init);
  return { response, body: await response.json().catch(() => null) };
};

// 1. Native route.
{
  const { response, body } = await json('/api/health');
  check('health is answered by Rust', response.ok && body?.server === 'rust', `status=${body?.status}`);
}

// 1b. Native lyrics: answered by Rust, shaped like the old server, CORS for the dev origin.
{
  const response = await fetch(
    `${base}/api/lyrics?${new URLSearchParams({ title: 'Đi Về Nhà', artist: 'Đen, JustaTee', duration: '200' })}`,
    { headers: { Origin: 'http://localhost:3100' } },
  );
  const body = await response.json().catch(() => undefined);
  check(
    'lyrics are answered by Rust',
    response.ok &&
      response.headers.get('x-musify-served-by') === 'rust' &&
      response.headers.get('access-control-allow-origin') === 'http://localhost:3100' &&
      (body === null || (typeof body === 'object' && 'synced' in body && 'instrumental' in body)),
    body === null ? 'no lyrics found upstream' : `synced=${Boolean(body?.synced)}`,
  );

  const missing = await json('/api/lyrics');
  check('lyrics without a title are rejected', missing.response.status === 400 && typeof missing.body?.error === 'string');
}

// 2. Native charts: full list, ranked, with the old field names.
{
  const response = await fetch(base + '/api/charts?region=vn&limit=5');
  const body = await response.json().catch(() => null);
  const first = body?.results?.[0];
  check(
    'charts are answered by Rust',
    response.ok &&
      response.headers.get('x-musify-served-by') === 'rust' &&
      body?.results?.length === 5 &&
      first?.rank === 1 &&
      typeof first?.durationLabel !== 'undefined' &&
      typeof body?.meta?.title === 'string' &&
      typeof body?.updatedAt === 'number',
    first ? `#1 ${first.title}` : '',
  );
}

// 3. Native validation error keeps the old status and body.
{
  const { response, body } = await json('/api/charts?region=nowhere');
  check('invalid chart region is rejected', response.status === 400 && Array.isArray(body?.supportedRegions));
}

// 3b. Native search, artist and recommendations.
{
  const found = await fetch(base + '/api/search?q=den%20vau&limit=3');
  const body = await found.json().catch(() => null);
  check(
    'search is answered by Rust',
    found.ok && found.headers.get('x-musify-served-by') === 'rust' && body?.results?.length === 3 && typeof body?.hasMore === 'boolean',
    body?.topResult ? `top ${body.topResult.type}` : 'no top result',
  );
  const bad = await json('/api/search');
  check('search without a query is rejected', bad.response.status === 400 && typeof bad.body?.error === 'string');

  const artistId = body?.artists?.[0]?.id;
  if (artistId) {
    const profile = await json(`/api/artist/${artistId}`);
    check('artist profile loads', profile.response.ok && Array.isArray(profile.body?.songs) && Array.isArray(profile.body?.relatedArtists), `${profile.body?.songs?.length} songs`);
  }

  const seed = body?.results?.[0]?.id ?? 'hGu7BVQy5G0';
  const radio = await json(`/api/recommendations?trackId=${seed}&limit=5`);
  check(
    'recommendations are answered by Rust',
    radio.response.ok && radio.response.headers.get('x-musify-served-by') === 'rust' && radio.body?.results?.length > 0 && radio.body.results.every((t) => t.id !== seed),
    `${radio.body?.results?.length} tracks`,
  );
}

// 3b. Personalised suggestions and playlist import, both native.
{
  const native = (response) => response.headers.get('x-musify-served-by') === 'rust';
  const personal = await json(
    `/api/recommendations/personalized?${new URLSearchParams({ artists: 'Đen', genres: 'V-Pop', limit: '6' })}`,
  );
  check(
    'personalised suggestions are answered by Rust',
    personal.response.ok && native(personal.response) && personal.body?.results?.length > 0 && personal.body?.basis?.artists?.[0] === 'Đen',
    `${personal.body?.results?.length} tracks`,
  );
  const empty = await json('/api/recommendations/personalized');
  check('personalised suggestions need a taste', empty.response.status === 400 && native(empty.response));

  const imported = await json('/api/import/resolve', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ url: 'https://youtu.be/dQw4w9WgXcQ' }),
  });
  check(
    'a YouTube link is imported by Rust',
    imported.response.ok && native(imported.response) && imported.body?.tracks?.[0]?.id === 'dQw4w9WgXcQ' && imported.body.tracks[0].ready === true,
    imported.body?.name ?? imported.body?.error,
  );
  const unsupported = await json('/api/import/resolve', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ url: 'https://example.com/list' }),
  });
  check('an unsupported link is refused in words', unsupported.response.status === 400 && typeof unsupported.body?.error === 'string');
}

// 3c. A route Express still owns is proxied, errors included.
{
  const room = await json('/api/rooms/ZZZZZZ');
  check('upstream errors pass through', room.response.status === 404 && typeof room.body?.error === 'string' && !room.response.headers.get('x-musify-served-by'));
}

// 4. Static app with client-side route fallback.
{
  const response = await fetch(base + '/lab/glass');
  const text = await response.text();
  check('SPA fallback serves index.html', response.ok && text.includes('<div id="root">'));
}

// 5. POST with a body, then an authenticated WebSocket through the tunnel.
{
  const login = await json('/api/admin/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ username: env.ADMIN_USERNAME, password: env.ADMIN_PASSWORD }),
  });
  const token = login.body?.token;
  check(
    'the owner signs in on Rust',
    login.response.ok &&
      typeof token === 'string' &&
      login.response.headers.get('x-musify-served-by') === 'rust' &&
      /musify_device_session=[^;]+; Path=\/api;.*HttpOnly/.test(login.response.headers.get('set-cookie') ?? ''),
  );

  const anonymous = await json('/api/admin/audio');
  check(
    'audio figures need an admin',
    anonymous.response.status === 401 && anonymous.response.headers.get('x-musify-served-by') === 'rust',
  );

  if (token) {
    const audio = await json('/api/admin/audio', { headers: { Authorization: `Bearer ${token}` } });
    check(
      'audio figures are answered by Rust for an admin',
      audio.response.ok &&
        audio.response.headers.get('x-musify-served-by') === 'rust' &&
        typeof audio.body?.cache?.tracks === 'number' &&
        typeof audio.body?.ytDlp?.found === 'boolean',
      `${audio.body?.cache?.tracks} tracks, yt-dlp ${audio.body?.ytDlp?.version ?? 'none'}`,
    );

    const created = await json('/api/rooms', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
      body: JSON.stringify({ name: 'smoke test', isPublic: false }),
    });
    const code = created.body?.code ?? created.body?.existingCode;
    check('room created', Boolean(code), `status=${created.response.status}`);

    if (code) {
      const url = `${base.replace('http', 'ws')}/ws/rooms?code=${code}&token=${encodeURIComponent(token)}`;
      const outcome = await new Promise((resolve) => {
        const socket = new WebSocket(url);
        const timer = setTimeout(() => {
          socket.terminate();
          resolve({ opened: false, messages: 0, reason: 'timeout' });
        }, 5000);
        let opened = false;
        let messages = 0;
        socket.on('open', () => {
          opened = true;
          socket.send(JSON.stringify({ type: 'ping' }));
        });
        socket.on('message', () => {
          messages += 1;
          // One frame in each direction is enough to prove the tunnel.
          clearTimeout(timer);
          socket.close();
          resolve({ opened, messages });
        });
        socket.on('error', (error) => {
          clearTimeout(timer);
          resolve({ opened, messages, reason: error.message });
        });
      });
      check(
        'WebSocket tunnel carries frames both ways',
        outcome.opened && outcome.messages > 0,
        outcome.reason ?? `messages=${outcome.messages}`,
      );

      await fetch(`${base}/api/rooms/${code}`, {
        method: 'DELETE',
        headers: { Authorization: `Bearer ${token}` },
      });
    }
  }
}

// 5b. Accounts on Rust: register, approval, sign-in, plays, sync, notices, the
// identity handed to Express rooms, and deletion.
{
  const owner = await json('/api/admin/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ username: env.ADMIN_USERNAME, password: env.ADMIN_PASSWORD }),
  });
  const admin = { Authorization: `Bearer ${owner.body?.token}`, 'Content-Type': 'application/json' };
  const email = `smoke-${Date.now()}@musify.test`;
  const password = `pw-${Math.random().toString(36).slice(2)}-${Date.now()}`;

  const registered = await json('/api/auth/register-request', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ email, fullName: 'Smoke Người nghe', password, note: 'smoke' }),
  });
  const userId = registered.body?.request?.id;
  check('a registration request is pending', registered.response.status === 201 && Boolean(userId));

  const early = await json('/api/auth/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ email, password }),
  });
  check(
    'a pending account cannot sign in yet',
    early.response.status === 403 && early.body?.code === 'PENDING_APPROVAL',
  );

  const approved = await json(`/api/admin/requests/${userId}/approve`, { method: 'POST', headers: admin });
  check('the admin approves it', approved.response.ok && approved.body?.user?.status === 'approved');

  const signedIn = await json('/api/auth/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ email, password }),
  });
  const listener = { Authorization: `Bearer ${signedIn.body?.token}`, 'Content-Type': 'application/json' };
  const cookie = (signedIn.response.headers.get('set-cookie') ?? '').split(';')[0];
  check('the listener signs in', signedIn.response.ok && signedIn.body?.user?.email === email);

  const restored = await json('/api/auth/restore', {
    method: 'POST',
    headers: { Cookie: cookie, 'X-Requested-With': 'XMLHttpRequest', Origin: 'http://localhost:3100' },
  });
  const forged = await json('/api/auth/restore', {
    method: 'POST',
    headers: { Cookie: cookie, 'X-Requested-With': 'XMLHttpRequest', Origin: 'https://evil.example' },
  });
  check(
    'the device cookie restores the session, only from a known origin',
    restored.body?.authenticated === true &&
      typeof restored.body?.token === 'string' &&
      forged.response.status === 403,
  );

  const played = await json('/api/stats/play', {
    method: 'POST',
    headers: listener,
    body: JSON.stringify({ trackId: 'hGu7BVQy5G0', duration: 205, title: 'Đi Về Nhà', artist: 'Đen, JustaTee' }),
  });
  const users = await json('/api/admin/users', { headers: admin });
  const row = users.body?.users?.find((user) => user.id === userId);
  check('a play reaches the admin figures', played.response.ok && row?.totalPlays === 1);

  const empty = { favorites: [], history: [], playlists: [] };
  const first = await json('/api/me/sync/library', {
    method: 'PUT',
    headers: listener,
    body: JSON.stringify({ baseRevision: 0, data: empty }),
  });
  const stale = await json('/api/me/sync/library', {
    method: 'PUT',
    headers: listener,
    body: JSON.stringify({ baseRevision: 0, data: empty }),
  });
  const unchanged = await json('/api/me/sync/library?since=1', { headers: listener });
  check(
    'library sync writes once per revision and reports conflicts',
    first.body?.revision === 1 &&
      stale.response.status === 409 &&
      stale.body?.revision === 1 &&
      unchanged.body?.unchanged === true,
  );

  const notice = await json('/api/admin/announcements', {
    method: 'POST',
    headers: admin,
    body: JSON.stringify({ title: 'Smoke', message: 'Chỉ cho bạn', level: 'info', targetUserId: userId }),
  });
  const noticeId = notice.body?.announcement?.id;
  const unread = await json('/api/announcements/unread', { headers: listener });
  await json(`/api/announcements/${noticeId}/read`, { method: 'POST', headers: listener });
  const after = await json('/api/announcements/unread', { headers: listener });
  check(
    'a notice for one listener arrives and is marked read',
    Boolean(noticeId) &&
      unread.body?.announcements?.some((item) => item.id === noticeId) &&
      !after.body?.announcements?.some((item) => item.id === noticeId),
  );

  const year = new Date().getFullYear();
  const preview = await json(`/api/admin/conclude/preview?year=${year}&userId=${userId}`, {
    headers: admin,
  });
  check('Conclude previews the listener', preview.body?.report?.overview?.totalPlays === 1);

  const plays = await json(`/api/me/plays?from=${Date.now() - 3_600_000}&to=${Date.now() + 1000}`, {
    headers: listener,
  });
  const anonymousPlays = await json('/api/me/plays');
  check(
    'a listener reads their own plays for Conclude, and only signed in',
    plays.body?.plays?.length === 1 &&
      Array.isArray(plays.body?.earlier?.tracks) &&
      anonymousPlays.response.status === 401,
    `plays=${plays.body?.plays?.length} anonymous=${anonymousPlays.response.status}`,
  );

  const room = await json('/api/rooms', {
    method: 'POST',
    headers: listener,
    body: JSON.stringify({ name: 'smoke identity', isPublic: false }),
  });
  const pretend = await json('/api/rooms', {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      'x-musify-user': Buffer.from(JSON.stringify({ id: 'someone-else', name: 'x' })).toString('base64url'),
    },
    body: JSON.stringify({ name: 'forged', isPublic: false }),
  });
  check(
    'Express rooms take the identity Rust vouches for, never one a client sends',
    room.response.status === 201 && pretend.response.status === 401,
    `room=${room.response.status} forged=${pretend.response.status}`,
  );
  if (room.body?.code) {
    await fetch(`${base}/api/rooms/${room.body.code}`, { method: 'DELETE', headers: listener });
  }

  const health = await json('/api/admin/server-health', { headers: admin });
  check(
    'server health comes from Rust, with rooms from Express',
    health.response.ok &&
      typeof health.body?.memory?.totalBytes === 'number' &&
      typeof health.body?.services?.rooms?.totalRooms === 'number',
  );

  const removed = await json(`/api/admin/users/${userId}`, { method: 'DELETE', headers: admin });
  const gone = await json('/api/me', { headers: listener });
  check('deleting the account ends its sessions', removed.response.ok && gone.response.status === 401);
}

// 6. Audio, served by Rust: only for a session (by default), then the start, a
// seek far past it, and the edges of Range.
{
  const id = 'hGu7BVQy5G0';
  const native = (response) => response.headers.get('x-musify-served-by') === 'rust';
  const owner = await json('/api/admin/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ username: env.ADMIN_USERNAME, password: env.ADMIN_PASSWORD }),
  });
  const token = owner.body?.token ?? '';
  const options = await json('/api/auth/options');
  const anonymous = await json(`/api/stream/${id}`);
  check(
    'audio needs a session while the server asks for one',
    options.body?.listenRequiresAccount === false ||
      (anonymous.response.status === 401 && anonymous.body?.code === 'SIGN_IN_TO_LISTEN'),
    `listenRequiresAccount=${options.body?.listenRequiresAccount} status=${anonymous.response.status}`,
  );
  // The element cannot send headers, so the token rides in the query.
  const url = `${base}/api/stream/${id}?t=${encodeURIComponent(token)}`;

  const started = Date.now();
  const first = await fetch(url, { headers: { Range: 'bytes=0-65535' } });
  const firstBytes = first.ok ? (await first.arrayBuffer()).byteLength : 0;
  if (first.status === 503) {
    const reason = (await first.json().catch(() => null))?.error ?? 'no reason given';
    console.log(`SKIP  audio stream (YouTube is not answering this server: ${reason})`);
  } else {
    const total = Number(first.headers.get('content-range')?.split('/')[1]);
    check(
      'audio starts as partial content, uncompressed, from Rust',
      first.status === 206 &&
        native(first) &&
        firstBytes === 65536 &&
        total > firstBytes &&
        first.headers.get('accept-ranges') === 'bytes' &&
        !first.headers.get('content-encoding'),
      `bytes=${firstBytes} of ${total} type=${first.headers.get('content-type')} cache=${first.headers.get('x-musify-cache')} in ${Date.now() - started} ms`,
    );

    // Three quarters in: on a track not yet on disk this is past what the quick
    // address serves, so it only arrives if the two sources were joined.
    const from = Math.floor(total * 0.75);
    const seek = await fetch(url, { headers: { Range: `bytes=${from}-${from + 999}` } });
    const seekBytes = seek.ok ? (await seek.arrayBuffer()).byteLength : 0;
    check(
      'a seek far into the track is answered',
      seek.status === 206 && seekBytes === 1000 && seek.headers.get('content-range') === `bytes ${from}-${from + 999}/${total}`,
      `status=${seek.status} range=${seek.headers.get('content-range')}`,
    );

    const beyond = await fetch(url, { headers: { Range: `bytes=${total + 10}-` } });
    check(
      'a range past the end is refused with the size',
      beyond.status === 416 && beyond.headers.get('content-range') === `bytes */${total}`,
      `status=${beyond.status}`,
    );

    const ready = await json(`/api/resolve/${id}`, { headers: { Authorization: `Bearer ${token}` } });
    check(
      'resolve reports the track as ready',
      ready.response.ok && native(ready.response) && ready.body?.ok === true && ['disk', 'progressive'].includes(ready.body?.cached),
      `cached=${ready.body?.cached}`,
    );
  }

  const invalid = await json('/api/stream/not-an-id');
  check(
    'an invalid video id is a 400 from Rust',
    invalid.response.status === 400 && native(invalid.response) && typeof invalid.body?.error === 'string',
  );
  await fetch(`${base}/api/auth/logout`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}`, 'X-Requested-With': 'XMLHttpRequest' },
  });
}

const failed = results.filter((pass) => !pass).length;
console.log(`\n${results.length - failed}/${results.length} passed`);
process.exit(failed ? 1 : 0);
