// Static file server with byte ranges and an optional slow network.
import { createReadStream, existsSync, openSync, readSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, normalize } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm',
  '.json': 'application/json', '.webmanifest': 'application/manifest+json', '.svg': 'image/svg+xml', '.png': 'image/png',
};

/**
 * Test data keeps only some byte ranges of a large file, as `<file>.part`:
 * uint32 header length, JSON { size, ranges: [[offset, length], ...] }, then the ranges.
 */
function openPart(path) {
  const file = openSync(path), length = Buffer.alloc(4);
  readSync(file, length, 0, 4, 0);
  const header = Buffer.alloc(length.readUInt32LE());
  readSync(file, header, 0, header.length, 4);
  const { size, ranges } = JSON.parse(header);
  const read = (start, end) => {
    const out = Buffer.alloc(end - start + 1);
    let at = 4 + header.length;
    for (const [offset, count] of ranges) {
      const from = Math.max(start, offset), to = Math.min(end + 1, offset + count);
      if (from < to) readSync(file, out, from - start, to - from, at + from - offset);
      at += count;
    }
    return out;
  };
  return { size, read };
}

/**
 * mounts: { '/prefix/': '/folder/' }. latencyMs delays every answer, bitsPerSecond is
 * shared by all running answers, like one phone connection. fallback is the page for
 * addresses without a file extension, handle(req, res) may answer a request itself.
 */
export function startServer({ mounts, port = 0, host = '127.0.0.1', latencyMs = 0, bitsPerSecond = 0, fallback, handle }) {
  let lineFreeAt = 0;
  const parts = new Map();
  const setNetwork = (network) => ({ latencyMs = 0, bitsPerSecond = 0 } = network);
  const throttled = async (chunk) => {
    if (!bitsPerSecond) return;
    lineFreeAt = Math.max(lineFreeAt, performance.now()) + (chunk.length * 8000) / bitsPerSecond;
    await sleep(Math.max(0, lineFreeAt - performance.now()));
  };
  const server = createServer(async (req, res) => {
    if (latencyMs) await sleep(latencyMs);
    try {
      if (handle && (await handle(req, res))) return;
      const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname));
      const prefix = Object.keys(mounts).filter((m) => path.startsWith(m)).sort((a, b) => b.length - a.length)[0];
      let file = join(mounts[prefix], path.slice(prefix.length) || 'index.html');
      if (fallback && prefix === '/' && !extname(file)) file = fallback;
      if (!existsSync(file) && existsSync(`${file}.part`) && !parts.has(file)) parts.set(file, openPart(`${file}.part`));
      const part = parts.get(file);
      const size = part ? part.size : statSync(file).size;
      const match = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range ?? '');
      const start = match ? Number(match[1]) : 0;
      const end = match?.[2] ? Math.min(Number(match[2]), size - 1) : size - 1;
      const headers = { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream', 'content-length': end - start + 1, 'accept-ranges': 'bytes', 'cache-control': 'no-store' };
      if (match) headers['content-range'] = `bytes ${start}-${end}/${size}`;
      res.writeHead(match ? 206 : 200, headers);
      if (req.method === 'HEAD') return res.end();
      const chunks = part ? [part.read(start, end)] : createReadStream(file, { start, end, highWaterMark: bitsPerSecond ? 8192 : 262144 });
      for await (const chunk of chunks) {
        await throttled(chunk);
        if (!res.write(chunk)) await new Promise((next) => res.once('drain', next));
      }
      res.end();
    } catch {
      res.headersSent ? res.destroy() : res.writeHead(404).end();
    }
  });
  return new Promise((ready) => server.listen(port, host, () => ready({ port: server.address().port, setNetwork, close: () => server.close() })));
}
