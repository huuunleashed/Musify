// Side by side: playlist import and personalised recommendations, Express
// (4001) against Rust (4000). Shapes must match; content is printed to judge.
//
//   node apps/server/scripts/compare-import.mjs
//
// Express must still have the routes; once they are deleted there, this script
// has done its job and only the Rust column means anything.

const OLD = process.env.OLD_URL ?? 'http://127.0.0.1:4001';
const NEW = process.env.NEW_URL ?? 'http://127.0.0.1:4000';

const post = async (base, url) => {
  const started = Date.now();
  const response = await fetch(`${base}/api/import/resolve`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ url }),
  });
  const body = await response.json().catch(() => null);
  return { status: response.status, body, ms: Date.now() - started, rust: response.headers.get('x-musify-served-by') === 'rust' };
};

// convertUrl is always present from Rust (null for YouTube); Express sent it for Spotify only.
const keys = (value) =>
  value && typeof value === 'object'
    ? Object.keys(value).filter((key) => key !== 'convertUrl').sort().join(',')
    : typeof value;

let failures = 0;
const report = (name, same, detail) => {
  if (!same) failures += 1;
  console.log(`${same ? 'SAME' : 'DIFF'}  ${name}${detail ? `\n      ${detail}` : ''}`);
};

const LINKS = [
  'https://www.youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI',
  'https://youtu.be/dQw4w9WgXcQ',
  'https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ',
  'https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M',
  'https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT',
  'https://open.spotify.com/album/6N9PS4QXF1D0OWPk0Sxtb4',
  'https://example.com/x',
  'https://www.youtube.com/playlist?list=PLxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx',
  '',
];

for (const link of LINKS) {
  const [a, b] = await Promise.all([post(OLD, link), post(NEW, link)]);
  const shape = (r) =>
    r.body?.error !== undefined
      ? `error ${r.status}`
      : `${r.status} ${keys(r.body)} tracks:${r.body?.tracks?.length} first:${keys(r.body?.tracks?.[0])}`;
  const same = shape(a) === shape(b) || (a.status === b.status && a.body?.error !== undefined);
  report(
    `import ${link || '(empty)'}`,
    same,
    `express ${a.ms}ms: ${shape(a)} ${a.body?.name ?? a.body?.error ?? ''}\n      rust    ${b.ms}ms: ${shape(b)} ${b.body?.name ?? b.body?.error ?? ''}${b.rust ? '' : '  (NOT from Rust)'}`,
  );
  if (a.body?.tracks && b.body?.tracks) {
    const firstA = a.body.tracks[0];
    const firstB = b.body.tracks[0];
    console.log(`      first track: express ${JSON.stringify(firstA).slice(0, 160)}`);
    console.log(`                   rust    ${JSON.stringify(firstB).slice(0, 160)}`);
  }
}

const personal = async (base, params) => {
  const started = Date.now();
  const response = await fetch(`${base}/api/recommendations/personalized?${new URLSearchParams(params)}`);
  const body = await response.json().catch(() => null);
  return { status: response.status, body, ms: Date.now() - started };
};

const TASTES = [
  { seeds: 'XqLsUne19Gs,9bZkp7q19f0', artists: 'Đen|Sơn Tùng M-TP', genres: 'V-Pop', limit: '8' },
  { artists: 'Hoàng Dũng', limit: '12', shuffleSeed: '3' },
  { genres: 'K-Pop' },
  {},
];
for (const params of TASTES) {
  const [a, b] = await Promise.all([personal(OLD, params), personal(NEW, params)]);
  const shape = (r) => (r.body?.error !== undefined ? `error ${r.status}` : `${r.status} ${keys(r.body)} n=${r.body?.results?.length}`);
  report(
    `personalized ${JSON.stringify(params)}`,
    shape(a).replace(/ n=\d+/, '') === shape(b).replace(/ n=\d+/, ''),
    `express ${a.ms}ms: ${shape(a)} basis=${JSON.stringify(a.body?.basis)}\n      rust    ${b.ms}ms: ${shape(b)} basis=${JSON.stringify(b.body?.basis)}`,
  );
  const line = (r) => (r.body?.results ?? []).slice(0, 6).map((t) => `${t.title} — ${t.artist}`).join(' | ');
  if (a.body?.results) console.log(`      express: ${line(a)}`);
  if (b.body?.results) console.log(`      rust:    ${line(b)}`);
}

console.log(failures ? `\n${failures} difference(s)` : '\nno differences in shape');
process.exit(failures ? 1 : 0);
