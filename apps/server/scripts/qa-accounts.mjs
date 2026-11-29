// Throwaway accounts on the LOCAL server, for testing the admin area
// and anything else that needs a signed-in admin or listener in a browser.
//
//   node apps/server/scripts/qa-accounts.mjs create   QA admin + QA listener
//   node apps/server/scripts/qa-accounts.mjs plays    named plays for the listener
//   node apps/server/scripts/qa-accounts.mjs delete   every @musify.test account, QA notices
//
// The generated passwords go to musify-qa-accounts.json in the system temp
// folder (read it to sign a browser in; do not paste them anywhere). Signs in
// with the local owner account from apps/server/.env and never prints that password.
import { randomBytes } from 'node:crypto';
import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [action] = process.argv.slice(2);
const repo = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const store = join(tmpdir(), 'musify-qa-accounts.json');
const base = process.env.MUSIFY_URL ?? 'http://127.0.0.1:4000';
const env = Object.fromEntries(
  readFileSync(join(repo, 'apps', 'server', '.env'), 'utf8')
    .split(/\r?\n/)
    .filter((line) => line && !line.startsWith('#') && line.includes('='))
    .map((line) => [line.slice(0, line.indexOf('=')), line.slice(line.indexOf('=') + 1)]),
);

async function call(path, { token, method = 'GET', body } = {}) {
  const response = await fetch(base + path, {
    method,
    headers: {
      'Content-Type': 'application/json',
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = await response.json().catch(() => null);
  if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${json?.error ?? ''}`);
  return json;
}

const { token: admin } = await call('/api/admin/login', {
  method: 'POST',
  body: { username: env.ADMIN_USERNAME, password: env.ADMIN_PASSWORD },
});

const ACCOUNTS = [
  { key: 'admin', email: 'qa-admin@musify.test', fullName: 'QA Quản trị', role: 'admin' },
  { key: 'listener', email: 'qa-listener@musify.test', fullName: 'QA Người nghe', role: 'user' },
];

if (action === 'create') {
  const saved = {};
  for (const account of ACCOUNTS) {
    const password = randomBytes(12).toString('base64url');
    const { user } = await call('/api/admin/users', {
      token: admin,
      method: 'POST',
      body: { email: account.email, fullName: account.fullName, password, role: account.role },
    });
    saved[account.key] = { id: user.id, email: account.email, password };
  }
  writeFileSync(store, JSON.stringify(saved, null, 2));
  console.log('created', Object.keys(saved).join(', '));
} else if (action === 'plays') {
  const saved = JSON.parse(readFileSync(store, 'utf8'));
  const { token } = await call('/api/auth/login', {
    method: 'POST',
    body: { email: saved.listener.email, password: saved.listener.password },
  });
  const tracks = [
    { trackId: 'hGu7BVQy5G0', title: 'Đi Về Nhà', artist: 'Đen, JustaTee', duration: 205 },
    { trackId: 'Llw9Q6akRo4', title: 'Lạc Trôi', artist: 'Sơn Tùng M-TP', duration: 233 },
    { trackId: 'dQw4w9WgXcQ', title: 'Never Gonna Give You Up', artist: 'Rick Astley', duration: 213 },
  ];
  let count = 0;
  for (const [index, track] of tracks.entries()) {
    for (let i = 0; i < 4 - index; i += 1) {
      await call('/api/stats/play', {
        token,
        method: 'POST',
        body: { ...track, thumbnail: `https://i.ytimg.com/vi/${track.trackId}/hqdefault.jpg` },
      });
      count += 1;
    }
  }
  console.log('plays recorded', count);
} else if (action === 'delete') {
  const { users } = await call('/api/admin/users', { token: admin });
  for (const user of users) {
    if (user.email?.endsWith('@musify.test')) {
      await call(`/api/admin/users/${encodeURIComponent(user.id)}`, { token: admin, method: 'DELETE' });
      console.log('deleted account', user.email);
    }
  }
  const { announcements } = await call('/api/admin/announcements', { token: admin });
  for (const item of announcements) {
    if (/QA|Musify Wrap-Up/.test(item.title)) {
      await call(`/api/admin/announcements/${encodeURIComponent(item.id)}`, {
        token: admin,
        method: 'DELETE',
      });
      console.log('deleted notice', item.id);
    }
  }
  rmSync(store, { force: true });
} else {
  throw new Error('create | plays | delete');
}
