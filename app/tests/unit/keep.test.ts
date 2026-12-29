// What is forgotten on signing out does not come back from a save that was still under way.
import 'fake-indexeddb/auto';
import { expect, test, vi } from 'vitest';

let answer: (() => void) | undefined;
let failing = 0;
vi.mock('pmtiles', () => ({
  PMTiles: class {
    async getZxy() {
      if (failing-- > 0) throw new TypeError('Failed to fetch');
      return { data: new ArrayBuffer(1) };
    }
  },
}));
vi.mock('../../src/data/manifest', () => ({
  dataUrl: () => '',
  loadManifest: () => new Promise((resolve) => { answer = () => resolve({ version: '1', blocks: [] }); }),
}));
const { keep } = await import('../../src/offline/keep');
const { allItems, forgetPersonal } = await import('../../src/offline/store');

test('signing out while the map is still on its way leaves nothing behind', async () => {
  const work = keep('route:1', {}, []);
  await vi.waitFor(() => expect(answer).toBeDefined());
  await forgetPersonal();
  answer!();
  expect(await work).toBe(false);
  expect(await allItems()).toEqual([]);
});

test('one request that fails on the way does not cost the whole map', async () => {
  failing = 1;
  answer = undefined;
  const work = keep('route:2', {}, [[10.8, 51.8], [10.81, 51.81]]);
  await vi.waitFor(() => expect(answer).toBeDefined());
  answer!();
  expect(await work).toBe(true);
  expect((await allItems())[0].tiles.length).toBeGreaterThan(0);
});
