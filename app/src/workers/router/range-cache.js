// Keeps parts of large remote files in memory and joins neighbouring requests.
// ?block= lets the benchmark try other sizes
export const BLOCK = Number(new URLSearchParams(globalThis.location?.search).get('block')) || 32768;
const MAX_REQUEST_BLOCKS = 1048576 / BLOCK;

/** Runs [firstBlock, count] that are needed for the byte ranges and not in `have`. */
export function missingRuns(ranges, have) {
  const wanted = new Set();
  for (const [offset, length] of ranges)
    for (let b = Math.floor(offset / BLOCK); b * BLOCK < offset + length; b++) if (!have.has(b)) wanted.add(b);
  const runs = [];
  for (const b of [...wanted].sort((x, y) => x - y)) {
    const last = runs.at(-1);
    if (last && last[0] + last[1] === b && last[1] < MAX_REQUEST_BLOCKS) last[1]++;
    else runs.push([b, 1]);
  }
  return runs;
}

/** Copies a byte range out of cached blocks. */
export function copyRange(have, offset, length) {
  const out = new Uint8Array(length);
  for (let b = Math.floor(offset / BLOCK); b * BLOCK < offset + length; b++) {
    const from = Math.max(offset, b * BLOCK), block = have.get(b);
    out.set(block.subarray(from - b * BLOCK, Math.min(offset + length, (b + 1) * BLOCK) - b * BLOCK), from - offset);
  }
  return out;
}

export function store(have, firstBlock, bytes) {
  for (let i = 0; i * BLOCK < bytes.length; i++) have.set(firstBlock + i, bytes.subarray(i * BLOCK, (i + 1) * BLOCK));
}

/** Drops the blocks loaded first until at most `most` are left in all files together. */
export function forgetOldest(caches, most) {
  let count = caches.reduce((sum, have) => sum + have.size, 0);
  for (const have of caches)
    for (const key of have.keys()) {
      if (count <= most) return;
      have.delete(key);
      count--;
    }
}
