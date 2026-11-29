// Who is calling. Accounts live in the Rust server, which sits in front of
// this one: it checks the session token on each request it forwards and
// passes the account on in `x-musify-user` (base64url JSON: id, name, email),
// dropping any such header a client sent. This server listens on the loopback
// address only, so the header cannot come from anywhere else.

const HEADER = 'x-musify-user';
const SAFE_ID_RE = /^[a-zA-Z0-9_.:-]{3,80}$/;

/** The account a request was made with, or null. */
export function identityOf(req) {
  const raw = req?.headers?.[HEADER];
  if (typeof raw !== 'string' || !raw || raw.length > 2048) return null;
  try {
    const value = JSON.parse(Buffer.from(raw, 'base64url').toString('utf8'));
    if (!value || typeof value.id !== 'string' || !SAFE_ID_RE.test(value.id)) return null;
    return {
      id: value.id,
      name: typeof value.name === 'string' ? value.name : '',
      email: typeof value.email === 'string' ? value.email : '',
    };
  } catch {
    return null;
  }
}

/** What Rust sends, for tests. */
export function identityHeader({ id, name = '', email = '' }) {
  return Buffer.from(JSON.stringify({ id, name, email }), 'utf8').toString('base64url');
}
