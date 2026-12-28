import assert from 'node:assert/strict';
import test from 'node:test';
import { BLOCK, copyRange, missingRuns, store } from './public/range-cache.js';

test('joins neighbouring blocks and skips known ones', () => {
  const have = new Map([[2, null]]);
  assert.deepEqual(missingRuns([[0, 2 * BLOCK], [2 * BLOCK, 2 * BLOCK]], have), [[0, 2], [3, 1]]);
});

test('splits very long runs into several requests', () => {
  const most = 1048576 / BLOCK;
  assert.deepEqual(missingRuns([[0, 1048576 + 4 * BLOCK]], new Map()), [[0, most], [most, 4]]);
});

test('copies a range that crosses a block edge', () => {
  const have = new Map(), bytes = Uint8Array.from({ length: BLOCK + 10 }, (_, i) => i % 251);
  store(have, 0, bytes);
  assert.deepEqual(copyRange(have, BLOCK - 5, 12), bytes.slice(BLOCK - 5, BLOCK + 7));
});
