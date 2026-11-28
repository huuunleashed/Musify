// Parity check used while porting /api/lyrics: asks the Express server and the
// Rust server the same questions and reports any difference.
//
//   node apps/server/scripts/compare-lyrics.mjs
//
// Kept as a template for the next route port (see the rust-server skill).

const legacy = process.env.MUSIFY_LEGACY_URL ?? 'http://127.0.0.1:4001';
const rust = process.env.MUSIFY_URL ?? 'http://127.0.0.1:4000';

const cases = [
  { title: 'Như Một Người Rưng', artist: 'Osad, Hà An Huy', duration: 180 },
  { title: 'Đi Về Nhà', artist: 'Đen, JustaTee', duration: 200 },
  { title: 'Nơi Này Có Anh (Official Music Video) | Sơn Tùng M-TP', artist: 'Sơn Tùng M-TP Official', duration: 261 },
  { title: 'Shape of You', artist: 'Ed Sheeran', duration: 234 },
  { title: 'Blinding Lights (Official Audio)', artist: 'The Weeknd - Topic', duration: 200 },
  { title: 'zzzzqqqq nonexistent xyz', artist: '', duration: undefined },
  { title: '', artist: 'nobody', duration: undefined },
];

const ask = async (base, { title, artist, duration }) => {
  const params = new URLSearchParams({ title, artist });
  if (duration) params.set('duration', String(duration));
  const response = await fetch(`${base}/api/lyrics?${params}`);
  return { status: response.status, body: await response.text() };
};

let differences = 0;
for (const item of cases) {
  const [a, b] = await Promise.all([ask(legacy, item), ask(rust, item)]);
  const same = a.status === b.status && a.body === b.body;
  if (!same) differences += 1;
  const summary = (r) => `${r.status} ${r.body.length}B`;
  console.log(`${same ? 'SAME' : 'DIFF'}  ${JSON.stringify(item.title).slice(0, 48).padEnd(50)} legacy ${summary(a)} | rust ${summary(b)}`);
  if (!same) {
    const parse = (r) => {
      try {
        return JSON.parse(r.body);
      } catch {
        return r.body;
      }
    };
    const [x, y] = [parse(a), parse(b)];
    for (const key of ['synced', 'plain', 'instrumental', 'error']) {
      if (JSON.stringify(x?.[key]) !== JSON.stringify(y?.[key])) {
        console.log(`      ${key}: legacy ${JSON.stringify(x?.[key])?.slice(0, 70)} | rust ${JSON.stringify(y?.[key])?.slice(0, 70)}`);
      }
    }
  }
}
console.log(differences ? `\n${differences} difference(s)` : '\nIdentical responses');
process.exit(differences ? 1 : 0);
