// Stand-in for the real service: hands out the built app and the map files, and keeps
// shared routes in memory. Same addresses and answers as the service in crates/server.
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { startServer } from '../../../bench/server.mjs';

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const MAX_BYTES = 5 * 1024 * 1024;

export async function startAppServer({ data = here('../data/'), dist = here('../../dist/'), ...options } = {}) {
  const shared = new Map();
  const answer = (res, status, body) => {
    res.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(body));
    return true;
  };
  const handle = async (req, res) => {
    const { pathname } = new URL(req.url, 'http://x');
    if (pathname === '/api/shared-links' && req.method === 'POST') {
      const chunks = [];
      for await (const chunk of req) chunks.push(chunk);
      const gpx = Buffer.concat(chunks);
      if (gpx.length > MAX_BYTES) return answer(res, 413, { error: 'Die Datei ist zu groß.' });
      const token = randomBytes(16).toString('base64url');
      shared.set(token, gpx);
      return answer(res, 201, { url: `http://${req.headers.host}/l/${token}.gpx`, expires_at: new Date(Date.now() + 30 * 864e5).toISOString() });
    }
    const token = /^\/l\/([\w-]+)\.gpx$/.exec(pathname)?.[1];
    if (token) {
      const gpx = shared.get(token);
      if (!gpx) return answer(res, 404, { error: 'Dieser Link ist abgelaufen.' });
      res.writeHead(200, { 'content-type': 'application/gpx+xml' }).end(gpx);
      return true;
    }
    return pathname.startsWith('/api/') && answer(res, 404, { error: 'Nicht gefunden.' });
  };
  const server = await startServer({ mounts: { '/': dist, '/data/': `${data}/` }, fallback: `${dist}/index.html`, handle, ...options });
  return { ...server, shared };
}
