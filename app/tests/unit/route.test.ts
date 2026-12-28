import { readFileSync } from 'node:fs';
import { describe, expect, test } from 'vitest';
import { ascent, climb, combine, distance, resample, smooth, terrariumHeight } from '../../src/planner/heights';
import { bigRoads, joinRoute, minutes, nearestSpot, placeAt, surfaceShares } from '../../src/planner/route';
import type { Coordinate, Line, Plan } from '../../src/planner/types';

describe('climbing', () => {
  test('ignores ups and downs below the threshold', () => {
    expect(climb([100, 150, 220], 5)).toBe(120);
    expect(climb([100, 102, 100, 103, 100], 5)).toBe(0);
    expect(climb([100, 150, 120, 200, 100], 5)).toBe(130);
    expect(climb([100, 90, 130], 5)).toBe(40);
    expect(climb([], 5)).toBe(0);
  });

  test('a tunnel does not count the mountain above it', () => {
    expect(combine([100, 290, 120], [102, 110, null], 20)).toEqual([100, 110, 120]);
  });

  test('averages less at the ends', () => {
    expect(smooth([5, 5, 5, 5], 2)).toEqual([5, 5, 5, 5]);
    expect(smooth([0, 3, 6], 1)).toEqual([1.5, 3, 4.5]);
  });

  test('reads terrain pictures', () => expect(terrariumHeight(129, 44, 128)).toBe(300.5));

  const known = JSON.parse(readFileSync(new URL('fixtures/known-climbs.json', import.meta.url), 'utf8')) as { name: string; published: number; ascent: number; coordinates: Coordinate[]; ground: number[] }[];
  test.each(known)('$name: published $published m', ({ published, ascent: reference, coordinates, ground }) => {
    const samples = resample(coordinates);
    expect(samples).toHaveLength(ground.length);
    const metres = ascent(samples, ground)!.metres;
    expect(Math.abs(metres - reference)).toBeLessThan(1);
    expect(Math.abs(metres / published - 1)).toBeLessThan(0.11);
  });
});

const line = (coordinates: Coordinate[], ...sections: [number, Line['sections'][0]['surface'], boolean?][]): Line =>
  ({ coordinates, sections: sections.map(([start, surface, bigRoad = false]) => ({ start, surface, bigRoad, oneWay: false, steps: false })) });
const plan: Plan = { name: '', bike: 'road', avoidBigRoads: true, closed: false,
  points: [{ id: 'a', at: [10, 50] }, { id: 'b', at: [10.02, 50] }, { id: 'c', at: [10.04, 50] }],
  legs: [{ id: 'ab', kind: 'routed', held: false }, { id: 'bc', kind: 'routed', held: false }] };
const lines = new Map([
  ['ab', line([[10, 50, 1], [10.01, 50, 2], [10.02, 50, 3]], [0, 'asphalt'], [1, 'gravel', true])],
  ['bc', line([[10.02, 50, 3], [10.03, 50, 4], [10.04, 50, 5]], [0, 'gravel', true], [1, 'unknown'])],
]);
const STEP = distance([10, 50], [10.01, 50]);

describe('the whole route', () => {
  const route = joinRoute(plan, lines);

  test('joins the legs without doubled places', () => {
    expect(route.coordinates.map(([lon]) => lon)).toEqual([10, 10.01, 10.02, 10.03, 10.04]);
    expect(route.length).toBeCloseTo(4 * STEP, 3);
    expect(route.legStarts).toEqual([0, 2]);
    expect(route.complete).toBe(true);
  });

  test('sums up the surfaces, never guessing', () => {
    const shares = surfaceShares(route);
    expect(shares.asphalt).toBeCloseTo(STEP, 3);
    expect(shares.gravel).toBeCloseTo(2 * STEP, 3);
    expect(shares.unknown).toBeCloseTo(STEP, 3);
    expect(shares.rough).toBe(0);
  });

  test('lists a big road once, even across a point', () => {
    const [road, ...more] = bigRoads(route);
    expect(more).toEqual([]);
    expect(road.from).toBeCloseTo(STEP, 3);
    expect(road.to).toBeCloseTo(3 * STEP, 3);
  });

  test('a leg still being planned leaves a gap', () => {
    const waiting = joinRoute(plan, new Map([['ab', lines.get('ab')!]]));
    expect(waiting.complete).toBe(false);
    expect(waiting.coordinates.at(-1)).toEqual([10.04, 50, null]);
  });

  test('finds places by distance and distances by place', () => {
    expect(placeAt(route, 1.5 * STEP)[0]).toBeCloseTo(10.015, 6);
    const spot = nearestSpot(route, [10.031, 50.001]);
    expect(spot).toMatchObject({ leg: 1, after: 1 });
    expect(spot.at[0]).toBeCloseTo(10.031, 5);
    expect(spot.along).toBeCloseTo(3.1 * STEP, 0);
  });
});

test('riding time follows surface, climbing and bike', () => {
  const shares = { asphalt: 42_500, rough: 4_100, gravel: 9_100, unknown: 6_600 };
  const gravel = minutes(shares, 325, 'gravel');
  expect(gravel).toBeGreaterThan(155);
  expect(gravel).toBeLessThan(172);
  expect(minutes(shares, 325, 'road')).not.toBe(gravel);
  expect(minutes(shares, 1325, 'gravel')).toBeGreaterThan(gravel + 30);
});
