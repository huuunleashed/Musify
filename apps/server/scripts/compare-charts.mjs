// Parity check for /api/charts: Express (legacy) versus Rust, same questions.
//
//   node apps/server/scripts/compare-charts.mjs
//
// `updatedAt` and `cached` legitimately differ, so they are left out. Everything
// else is compared field by field and the first differences are printed.

const legacy = process.env.MUSIFY_LEGACY_URL ?? 'http://127.0.0.1:4001';
const rust = process.env.MUSIFY_URL ?? 'http://127.0.0.1:4000';

const cases = ['region=vn&limit=100', 'region=global&limit=30', 'region=kr&limit=10', 'region=jp', 'region=nowhere', 'limit=3'];

const ask = async (base, query) => {
  const response = await fetch(`${base}/api/charts?${query}&refresh=1`);
  const body = await response.json().catch(() => null);
  return { status: response.status, body };
};

const strip = (body) => {
  if (!body || typeof body !== 'object') return body;
  const { updatedAt: _u, cached: _c, ...rest } = body;
  return rest;
};

let differences = 0;
for (const query of cases) {
  const [a, b] = await Promise.all([ask(legacy, query), ask(rust, query)]);
  const left = strip(a.body);
  const right = strip(b.body);
  const same = a.status === b.status && JSON.stringify(left) === JSON.stringify(right);
  console.log(
    `${same ? 'SAME' : 'DIFF'}  ${query.padEnd(24)} legacy ${a.status} (${left?.results?.length ?? '-'} tracks) | rust ${b.status} (${right?.results?.length ?? '-'} tracks)`,
  );
  if (same) continue;
  differences += 1;

  for (const key of ['region', 'meta', 'source', 'error', 'supportedRegions']) {
    if (JSON.stringify(left?.[key]) !== JSON.stringify(right?.[key])) {
      console.log(`      ${key}: legacy ${JSON.stringify(left?.[key])} | rust ${JSON.stringify(right?.[key])}`);
    }
  }
  const keyOrder = (value) => (value && typeof value === 'object' ? Object.keys(value).join(',') : '');
  if (keyOrder(a.body) !== keyOrder(b.body)) {
    console.log(`      key order: legacy [${keyOrder(a.body)}] | rust [${keyOrder(b.body)}]`);
  }
  const l = left?.results ?? [];
  const r = right?.results ?? [];
  let shown = 0;
  for (let i = 0; i < Math.max(l.length, r.length) && shown < 5; i += 1) {
    if (JSON.stringify(l[i]) !== JSON.stringify(r[i])) {
      shown += 1;
      console.log(`      #${i + 1}: legacy ${JSON.stringify(l[i])}`);
      console.log(`      ${' '.repeat(String(i + 1).length + 2)}rust   ${JSON.stringify(r[i])}`);
    }
  }
}
console.log(differences ? `\n${differences} case(s) differ` : '\nSame responses (ignoring updatedAt and cached)');
process.exit(differences ? 1 : 0);
