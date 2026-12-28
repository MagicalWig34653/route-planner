// Static file server with byte ranges and an optional slow network.
import { createReadStream, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, normalize } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json' };

/**
 * mounts: { '/prefix/': '/folder/' }. latencyMs delays every answer, bitsPerSecond is
 * shared by all running answers, like one phone connection.
 */
export function startServer({ mounts, port = 0, latencyMs = 0, bitsPerSecond = 0 }) {
  let lineFreeAt = 0;
  const setNetwork = (network) => ({ latencyMs = 0, bitsPerSecond = 0 } = network);
  const throttled = async (chunk) => {
    if (!bitsPerSecond) return;
    lineFreeAt = Math.max(lineFreeAt, performance.now()) + (chunk.length * 8000) / bitsPerSecond;
    await sleep(Math.max(0, lineFreeAt - performance.now()));
  };
  const server = createServer(async (req, res) => {
    const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname));
    const prefix = Object.keys(mounts).filter((m) => path.startsWith(m)).sort((a, b) => b.length - a.length)[0];
    if (latencyMs) await sleep(latencyMs);
    try {
      const file = join(mounts[prefix], path.slice(prefix.length) || 'index.html');
      const size = statSync(file).size;
      const match = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range ?? '');
      const start = match ? Number(match[1]) : 0;
      const end = match?.[2] ? Math.min(Number(match[2]), size - 1) : size - 1;
      const headers = { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream', 'content-length': end - start + 1, 'accept-ranges': 'bytes', 'cache-control': 'no-store' };
      if (match) headers['content-range'] = `bytes ${start}-${end}/${size}`;
      res.writeHead(match ? 206 : 200, headers);
      if (req.method === 'HEAD') return res.end();
      for await (const chunk of createReadStream(file, { start, end, highWaterMark: bitsPerSecond ? 8192 : 262144 })) {
        await throttled(chunk);
        if (!res.write(chunk)) await new Promise((next) => res.once('drain', next));
      }
      res.end();
    } catch {
      res.headersSent ? res.destroy() : res.writeHead(404).end();
    }
  });
  return new Promise((ready) => server.listen(port, '127.0.0.1', () => ready({ port: server.address().port, setNetwork, close: () => server.close() })));
}
