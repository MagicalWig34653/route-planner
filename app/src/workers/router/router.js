// Routing with on-demand road data. Loads the likely area in parallel first; whatever the
// search needs beyond that is fetched synchronously. Meant for a worker; the benchmark
// also runs it on the page, because browsers only throttle the main thread.
import init, { ranges_to_load, route } from './pkg/router_wasm.js';
import { BLOCK, copyRange, forgetOldest, missingRuns, store } from './range-cache.js';

/** Road data kept in memory, 64 MB. */
const MAX_BLOCKS = 67108864 / BLOCK;
/** Area to load before the search: an ellipse around both points. */
const REACH = { stretch: 1.4, marginKm: 2 };

const files = new Map();
const stats = { requests: 0, lateRequests: 0, bytes: 0 };
let address = (name) => `/roads/${name}.rd5`, sizes = {};

/** @param {{ address: (name: string) => string, sizes: Record<string, number> }} data where the road files are and how large */
export function configure(data) {
  ({ address, sizes } = data);
}

const file = (name) => {
  if (!files.has(name)) files.set(name, { size: sizes[name] ?? 0, blocks: new Map() });
  return files.get(name);
};
const inWorker = typeof WorkerGlobalScope !== 'undefined';
function readNow(name, range) {
  const request = new XMLHttpRequest();
  request.open('GET', address(name), false);
  // Pages may not ask for binary data synchronously, so bytes travel as text there.
  if (inWorker) request.responseType = 'arraybuffer';
  else request.overrideMimeType('text/plain; charset=x-user-defined');
  request.setRequestHeader('range', range);
  request.send();
  if (request.status !== 206) throw new Error(`road data: ${request.status}`);
  return inWorker ? new Uint8Array(request.response) : Uint8Array.from(request.responseText, (c) => c.charCodeAt(0) & 255);
}
const span = (size, [first, count]) => `bytes=${first * BLOCK}-${Math.min((first + count) * BLOCK, size) - 1}`;

globalThis.roadFileSize = (name) => file(name).size || -1;
globalThis.readRoadBytes = (name, offset, length) => {
  const { size, blocks } = file(name);
  for (const run of missingRuns([[offset, length]], blocks)) {
    const bytes = readNow(name, span(size, run));
    stats.requests++;
    stats.lateRequests++;
    stats.bytes += bytes.length;
    store(blocks, run[0], bytes);
  }
  return copyRange(blocks, offset, length);
};

/**
 * Loads the roads a route between these points will most likely need.
 * @param {ArrayLike<number>} points lon, lat, lon, lat, ...
 */
export async function prefetch(points, { stretch, marginKm } = REACH) {
  await ready;
  forgetOldest([...files.values()].map(({ blocks }) => blocks), MAX_BLOCKS);
  const perFile = new Map();
  for (const [name, offset, length] of JSON.parse(ranges_to_load(points, stretch, marginKm))) {
    if (!perFile.has(name)) perFile.set(name, []);
    perFile.get(name).push([offset, length]);
  }
  await Promise.all([...perFile].flatMap(([name, ranges]) => {
    const { size, blocks } = file(name);
    return missingRuns(ranges, blocks).map(async (run) => {
      const answer = await fetch(address(name), { headers: { range: span(size, run) } });
      if (answer.status !== 206) throw new Error(`road data: ${answer.status}`);
      const bytes = new Uint8Array(await answer.arrayBuffer());
      stats.requests++;
      stats.bytes += bytes.length;
      store(blocks, run[0], bytes);
    });
  }));
}

/** Fixed amount of plain work; shows how much a throttled browser really slows down. */
export function calibrate() {
  const started = performance.now();
  let x = 1;
  for (let i = 0; i < 5e7; i++) x = (Math.imul(x, 1664525) + 1013904223) | 0;
  return { ms: performance.now() - started, x };
}

export const ready = init();

/** @param {{ points: ArrayLike<number>, bike: string, avoidBigRoads?: boolean, reach?: { stretch: number, marginKm: number } | null }} wish */
export async function plan({ points, bike, avoidBigRoads = true, reach = REACH }) {
  await ready;
  const before = { ...stats }, started = performance.now();
  if (reach) await prefetch(points, reach);
  const early = stats.lateRequests;
  const loaded = performance.now();
  const answer = route(points, bike, avoidBigRoads);
  const done = performance.now();
  return {
    ...JSON.parse(answer), load_ms: loaded - started, route_ms: done - loaded,
    requests: stats.requests - before.requests, index_requests: early - before.lateRequests, late_requests: stats.lateRequests - early, bytes: stats.bytes - before.bytes,
  };
}
