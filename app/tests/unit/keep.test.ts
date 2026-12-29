// What is forgotten on signing out does not come back from a save that was still under way.
import 'fake-indexeddb/auto';
import { expect, test, vi } from 'vitest';

let answer: (() => void) | undefined;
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
