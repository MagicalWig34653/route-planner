// @vitest-environment jsdom
import { afterEach, expect, test, vi } from 'vitest';
import { session } from '../../src/account/session.svelte';
import { askService } from '../../src/planner/afar';
import type { LonLat } from '../../src/planner/types';

const HARZ: LonLat = [10.79, 51.84], NEAR: LonLat = [10.9, 51.84], FAR: LonLat = [11.4, 51.84];
const ask = (to: LonLat) => askService(HARZ, to, 'road', true, new AbortController().signal);
const line = { coordinates: [], sections: [] };
afterEach(() => { session.me = null; vi.unstubAllGlobals(); });

test('only long legs of people with an account go to the service', async () => {
  const fetched = vi.fn(async (_path: string, _options: RequestInit) => new Response(JSON.stringify(line)));
  vi.stubGlobal('fetch', fetched);
  expect(await ask(FAR)).toBeNull();
  session.me = { user: { name: 'Mara', email: '', is_admin: false }, recovery_codes_left: 0, moved_to: null };
  expect(await ask(NEAR)).toBeNull();
  expect(fetched).not.toHaveBeenCalled();
  expect(await ask(FAR)).toEqual(line);
  expect(JSON.parse(fetched.mock.calls[0][1].body as string)).toEqual({ from: HARZ, to: FAR, bike: 'road', avoidBigRoads: true });
});

test('without the service the browser searches itself', async () => {
  session.me = { user: { name: 'Mara', email: '', is_admin: false }, recovery_codes_left: 0, moved_to: null };
  vi.stubGlobal('fetch', async () => { throw new TypeError('offline'); });
  expect(await ask(FAR)).toBeNull();
  vi.stubGlobal('fetch', async () => new Response(JSON.stringify({ error: 'Zu weit.' }), { status: 400 }));
  expect(await ask(FAR)).toBeNull();
});
