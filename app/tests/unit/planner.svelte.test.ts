// @vitest-environment jsdom
// The planner with stand-ins for its workers: what happens when answers come late, wrong or never.
import 'fake-indexeddb/auto';
import { beforeEach, describe, expect, test, vi } from 'vitest';
import { exportGpx } from '../../src/planner/gpx';
import { addPoint, emptyPlan, straight } from '../../src/planner/plan';
import { joinRoute, surfaceShares } from '../../src/planner/route';
import type { Line, LonLat, Surface } from '../../src/planner/types';

vi.mock('../../src/map/tiles', () => ({ terrain: { profile: async () => ({ metres: 12, heights: new Float32Array([1, 2]), step: 20 }) } }));

interface Call { id: number; action: string; args: unknown[] }
/** Answers to `leg` wait here while `hold` is on. */
let hold = false, waiting: (() => void)[] = [], workers: FakeWorker[] = [];
class FakeWorker extends EventTarget {
  dead = false;
  onmessage?: (event: { data: unknown }) => void;
  onerror?: (event: { message: string }) => void;
  constructor(readonly url: URL) {
    super();
    workers.push(this);
  }
  postMessage({ id, action, args }: Call) {
    const reply = (result: unknown) => queueMicrotask(() => !this.dead && this.onmessage?.({ data: { id, result } }));
    if (action !== 'leg') return reply(action === 'stationsNear' ? [] : null);
    const [from, to] = args as [LonLat, LonLat];
    const answer = () => reply({ coordinates: [[...from, 1], [(from[0] + to[0]) / 2, (from[1] + to[1]) / 2 + 0.01, 1], [...to, 1]], sections: sections('asphalt') });
    if (hold) waiting.push(answer);
    else answer();
  }
  terminate() { this.dead = true; }
}
const sections = (surface: Surface): Line['sections'] => [{ start: 0, surface, bigRoad: false, oneWay: false, steps: false }];
vi.stubGlobal('Worker', FakeWorker);
const { Planner } = await import('../../src/planner/planner.svelte');

const settle = (ms = 20) => new Promise((resolve) => setTimeout(resolve, ms));
async function planned(...lons: number[]) {
  indexedDB.deleteDatabase('route-planner');
  const planner = new Planner({ version: '1', roads: {}, blocks: [], search: [] });
  $effect.root(() => { $effect(() => void planner.finished); }); // as the screen does
  await settle();
  for (const lon of lons) planner.add([lon, 50]);
  await settle();
  return planner;
}
const routers = () => workers.filter(({ url }) => String(url).includes('router'));
beforeEach(() => { hold = false; waiting = []; workers = []; });

describe('long legs', () => {
  const line = (from: LonLat, to: LonLat): Line => ({ coordinates: [[...from, 5], [...to, 5]], sections: sections('gravel') });
  const start = async (afar: ConstructorParameters<typeof Planner>[1]) => {
    indexedDB.deleteDatabase('route-planner');
    const planner = new Planner({ version: '1', roads: {}, blocks: [], search: [] }, afar);
    await settle();
    return planner;
  };

  test('take the way the service knows, and the own search where it knows none', async () => {
    const planner = await start(async (from, to) => (to[0] > 11 ? line(from, to) : null));
    planner.add([10, 50]);
    planner.add([12, 50]);
    planner.add([10.5, 50]);
    await settle();
    expect(planner.plan.legs.map(({ id }) => planner.lines.get(id)!.sections[0].surface)).toEqual(['gravel', 'asphalt']);
  });

  test('do not keep the next one waiting once nobody wants them', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'], shouldAdvanceTime: true });
    const planner = await start((from, to, _bike, _avoid, signal) => (to[0] > 11 ? new Promise((resolve) => signal.addEventListener('abort', () => resolve(null))) : Promise.resolve(null)));
    planner.add([10, 50]);
    planner.add([12, 50]);
    planner.undo();
    planner.add([10.5, 50]);
    await vi.advanceTimersByTimeAsync(2000);
    vi.useRealTimers();
    await settle();
    expect([...planner.lines.values()].map(({ sections }) => sections[0].surface)).toEqual(['asphalt']);
  });
});

describe('figures', () => {
  test('stay when the route gets a name', async () => {
    const planner = await planned(10, 10.1);
    expect(planner.finished).toBe(true);
    planner.rename('Sunday');
    await settle();
    expect(planner.finished).toBe(true);
  });

  test('never count a jump between two legs as the surface before it', () => {
    const plan = { points: [[10, 50], [10.1, 50.002], [10.2, 50]].map((at, i) => ({ id: String(i), at: at as LonLat })), legs: ['a', 'b'].map((id) => ({ id, kind: 'routed' as const, held: false })) };
    const first: Line = { coordinates: [[10, 50, 1], [10.1, 50, 1]], sections: sections('asphalt') };
    const second: Line = { coordinates: [[10.1, 50.002, null], [10.2, 50, null]], sections: sections('gravel') };
    const alone = surfaceShares(joinRoute({ points: plan.points.slice(0, 2), legs: plan.legs.slice(0, 1) }, new Map([['a', first]])));
    const both = surfaceShares(joinRoute(plan, new Map([['a', first], ['b', second]])));
    expect(both.asphalt).toBeCloseTo(alone.asphalt, 3);
    expect(both.unknown).toBeGreaterThan(200);
  });
});

describe('undo', () => {
  test('keeps the name', async () => {
    const planner = await planned(10, 10.1, 10.2);
    planner.rename('Sunday');
    planner.undo();
    expect(planner.plan.name).toBe('Sunday');
  });

  test('brings back exactly the same lines without asking the router', async () => {
    const planner = await planned(10, 10.1, 10.2, 10.3), before = planner.route.coordinates;
    planner.move(planner.plan.points[1].id, [10.1, 50.1]);
    await settle();
    hold = true;
    planner.undo();
    await settle();
    expect(planner.route.coordinates).toEqual(before);
    expect(waiting).toHaveLength(0);
  });

  test('forgets a notice about a leg that is gone', async () => {
    const planner = await planned(10, 10.1, 10.2), leg = planner.plan.legs[0].id, first = () => planner.plan.points[0].id;
    planner.hold(leg, true);
    planner.hold(leg, false);
    planner.move(first(), [10, 50.1]);
    await settle();
    planner.undo();
    planner.undo();
    planner.move(first(), [10, 50.2]);
    expect(planner.blockedBy).toBe(leg);
    planner.redo();
    planner.redo();
    expect(planner.blockedBy).toBeNull();
    const legs = planner.plan.legs;
    planner.hold(leg, false);
    expect(planner.plan.legs).toEqual(legs);
  });
});

describe('a point put on the line', () => {
  test('goes onto the chosen leg, wherever that is by now', async () => {
    const planner = await planned(10, 10.1, 10.2, 10.3);
    planner.remove(planner.plan.points[0].id);
    await settle();
    const { id } = planner.plan.legs[1];
    planner.undo();
    await settle();
    const { length } = planner.route;
    planner.insert(id, [10.22, 50.004]);
    await settle();
    expect(planner.route.length).toBeCloseTo(length, 1);
    expect(planner.plan.points).toHaveLength(5);
    expect(planner.plan.points[3].at[0]).toBeCloseTo(10.22, 2);
  });

  test('lies on the way, even when the place was chosen before the way was known', async () => {
    hold = true;
    const planner = await planned(10, 10.1), { id } = planner.plan.legs[0];
    waiting.shift()!();
    await settle();
    const { length } = planner.route;
    planner.insert(id, [10.07, 50]);
    expect(planner.route.length).toBeCloseTo(length, 1);
  });
});

describe('ways out', () => {
  test('ask one question at a time and drop the old ones', async () => {
    const planner = await planned(10, 10.1);
    hold = true;
    for (let i = 0; i < 10; i++) void planner.findExits(100 + i);
    await settle();
    expect(waiting.length).toBeLessThanOrEqual(1);
    hold = false;
    waiting.shift()?.();
    await settle();
    expect(planner.exits).toHaveLength(1);
  });

  test('never search for ever when the router had to be restarted', async () => {
    const planner = await planned(10, 10.1);
    hold = true;
    planner.add([10.2, 50]);
    await settle();
    planner.undo();
    await settle();
    void planner.findExits(100);
    await settle(1700);
    expect(routers()).toHaveLength(2);
    expect(planner.exits).not.toBe('searching');
  });
});

test('a router that never started says so and gets another chance', async () => {
  const planner = await planned(10);
  const [router] = routers();
  router.dead = true;
  router.onerror?.({ message: '' });
  planner.add([10.1, 50]);
  await settle();
  expect(planner.troubles.size).toBe(1);
  planner.tryAgain();
  await settle();
  expect(planner.route.complete).toBe(true);
});

test('only changes are stored, so an old tab does not overwrite a newer plan', async () => {
  const old = await planned(10, 10.1);
  await settle(400);
  const newer = new Planner({ version: '1', roads: {}, blocks: [], search: [] });
  await settle();
  newer.add([10.2, 50]);
  await settle(400);
  old.saveNow();
  await settle();
  const later = new Planner({ version: '1', roads: {}, blocks: [], search: [] });
  await settle();
  expect(later.plan.points).toHaveLength(3);
});

test('places near zero and across the date line stay valid GPX', async () => {
  const planner = await planned();
  planner.add([185, 51]);
  expect(planner.plan.points[0].at[0]).toBeCloseTo(-175);
  const plan = addPoint(addPoint(emptyPlan(), [0.0000005, 51]), [1, 51]);
  const gpx = new TextDecoder().decode(exportGpx(plan, new Map([[plan.legs[0].id, straight([0.0000005, 51, null], [1, 51, null])]])));
  expect(gpx).not.toMatch(/\de-/);
});
