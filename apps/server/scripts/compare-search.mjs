// Parity check for /api/search and /api/artist/*: Express (legacy) versus Rust.
//
//   node apps/server/scripts/compare-search.mjs
//
// Search ranking depends on live upstream data, so results are not expected to
// be byte-identical. This prints the shape, the top result and the first
// tracks from each server side by side, and fails only on shape differences.

const legacy = process.env.MUSIFY_LEGACY_URL ?? 'http://127.0.0.1:4001';
const rust = process.env.MUSIFY_URL ?? 'http://127.0.0.1:4000';

const get = async (base, path) => {
  const response = await fetch(base + path);
  return { status: response.status, body: await response.json().catch(() => null) };
};

const keys = (value) => (value && typeof value === 'object' ? Object.keys(value).join(',') : String(value));
const top = (body) =>
  body?.topResult ? `${body.topResult.type}:${body.topResult.artist?.name ?? body.topResult.track?.title}` : 'none';
const titles = (body, count = 5) => (body?.results ?? []).slice(0, count).map((t) => t.title);

let shapeDifferences = 0;
const shape = (label, a, b) => {
  if (a === b) return;
  shapeDifferences += 1;
  console.log(`      SHAPE ${label}: legacy [${a}] | rust [${b}]`);
};

for (const q of ['son tung', 'nơi này có anh', 'den vau', 'shape of you', 'noi nay co anh karaoke', 'zzqqxxyy1234']) {
  const path = `/api/search?q=${encodeURIComponent(q)}&limit=10`;
  const [a, b] = await Promise.all([get(legacy, path), get(rust, path)]);
  console.log(`\nsearch "${q}"  legacy ${a.status} | rust ${b.status}`);
  shape('response keys', keys(a.body), keys(b.body));
  shape('track keys', keys(a.body?.results?.[0]), keys(b.body?.results?.[0]));
  if (a.body?.artists?.[0] && b.body?.artists?.[0]) {
    // description and songCount only appear on the enriched top artist.
    const core = (artist) => Object.keys(artist).filter((k) => !['description', 'songCount'].includes(k)).join(',');
    shape('artist keys', core(a.body.artists[0]), core(b.body.artists[0]));
  }
  console.log(`      top      legacy ${top(a.body)} | rust ${top(b.body)}`);
  console.log(`      artists  legacy ${(a.body?.artists ?? []).map((x) => x.name).join(', ')}`);
  console.log(`               rust   ${(b.body?.artists ?? []).map((x) => x.name).join(', ')}`);
  const l = titles(a.body);
  const r = titles(b.body);
  for (let i = 0; i < Math.max(l.length, r.length); i += 1) {
    console.log(`      #${i + 1} ${l[i] === r[i] ? '=' : '≠'} ${(l[i] ?? '—').slice(0, 44).padEnd(46)} | ${(r[i] ?? '—').slice(0, 44)}`);
  }
  console.log(`      total ${a.body?.totalResults} / ${b.body?.totalResults}, hasMore ${a.body?.hasMore} / ${b.body?.hasMore}`);
}

{
  const paths = ['/api/search', '/api/search?q=x&limit=0', '/api/search?q=x&offset=-1', '/api/artist/!!', '/api/artist/resolve?name=a'];
  for (const path of paths) {
    const [a, b] = await Promise.all([get(legacy, path), get(rust, path)]);
    const same = a.status === b.status && JSON.stringify(a.body) === JSON.stringify(b.body);
    if (!same) shapeDifferences += 1;
    console.log(`\n${same ? 'SAME' : 'DIFF'} ${path}  legacy ${a.status} ${JSON.stringify(a.body)} | rust ${b.status} ${JSON.stringify(b.body)}`);
  }
}

{
  const id = 'UC3muIvzjhubNpJ4Pn_0kCQw';
  const [a, b] = await Promise.all([get(legacy, `/api/artist/${id}`), get(rust, `/api/artist/${id}`)]);
  console.log(`\nartist ${id}  legacy ${a.status} | rust ${b.status}`);
  shape('profile keys', keys(a.body), keys(b.body));
  shape('song keys', keys(a.body?.songs?.[0]), keys(b.body?.songs?.[0]));
  shape('related keys', keys(a.body?.relatedArtists?.[0]), keys(b.body?.relatedArtists?.[0]));
  console.log(`      name ${a.body?.name} | ${b.body?.name}; songs ${a.body?.songs?.length} | ${b.body?.songs?.length}; related ${a.body?.relatedArtists?.length} | ${b.body?.relatedArtists?.length}`);
  console.log(`      subscribers "${a.body?.subscribers}" | "${b.body?.subscribers}"`);

  const [c, d] = await Promise.all([
    get(legacy, `/api/artist/resolve?name=${encodeURIComponent('MIN, Trúc Nhân')}`),
    get(rust, `/api/artist/resolve?name=${encodeURIComponent('MIN, Trúc Nhân')}`),
  ]);
  console.log(`\nresolve "MIN, Trúc Nhân"  legacy ${c.body?.artist?.name} (${c.body?.artist?.id}) | rust ${d.body?.artist?.name} (${d.body?.artist?.id})`);
  shape('resolve keys', keys(c.body), keys(d.body));
}

console.log(shapeDifferences ? `\n${shapeDifferences} shape difference(s)` : '\nNo shape differences');
process.exit(shapeDifferences ? 1 : 0);
