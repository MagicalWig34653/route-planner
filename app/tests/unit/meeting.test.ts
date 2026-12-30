import { describe, expect, it } from 'vitest';
import { nearestOnCourse, shortlist, spotsAlong, type Place } from '../../src/rides/meeting';
import { distance } from '../../src/planner/heights';
import type { LonLat } from '../../src/planner/types';

/** East from Wernigerode, about 6.9 km, a point every 100 m or so. */
const course: LonLat[] = Array.from({ length: 70 }, (_, i): LonLat => [10.7 + i * 0.00145, 51.84]);
const station: Place = { name: 'Minsleben', kind: 'station', at: [10.73, 51.8405] };
const village: Place = { name: 'Silstedt', kind: 'town', at: [10.77, 51.842] };
const far: Place = { name: 'Weit weg', kind: 'town', at: [10.75, 51.9] };

describe('places to meet', () => {
  it('are public places beside the course, at their distance along it', () => {
    const spots = spotsAlong(course, [village, far, station]);
    expect(spots.map(({ name }) => name)).toEqual(['Minsleben', 'Silstedt']);
    expect(spots[0].at_m).toBeGreaterThan(1900);
    expect(spots[0].at_m).toBeLessThan(2200);
    // The meeting point lies on the course, not at the place itself.
    expect(spots[0].at[1]).toBeCloseTo(51.84, 5);
    expect(distance(spots[0].at, station.at)).toBeLessThan(300);
  });

  it('keep one of two places that are next to each other, the station', () => {
    const spots = spotsAlong(course, [{ name: 'Dorf', kind: 'town', at: [10.7302, 51.84] }, station]);
    expect(spots.map(({ name }) => name)).toEqual(['Minsleben']);
  });

  it('fall back to points a kilometre apart where there is no place at all', () => {
    const spots = spotsAlong(course, [far]);
    expect(spots.length).toBeGreaterThanOrEqual(6);
    expect(spots.every(({ kind, at_m }) => kind === 'point' && at_m % 1000 === 0)).toBe(true);
  });

  it('are tried from the nearest one on', () => {
    const spots = spotsAlong(course, [village, station]);
    expect(shortlist(spots, [10.775, 51.85]).map(({ name }) => name)).toEqual(['Silstedt', 'Minsleben']);
    expect(shortlist(spots, [10.7, 51.85], 1).map(({ name }) => name)).toEqual(['Minsleben']);
  });

  it('can also be a point of the course near the start, but never exactly the one in front of the door', () => {
    const spot = nearestOnCourse(course, [10.75, 51.85]);
    expect(spot.at_m).toBe(3500);
    expect(spot.at[1]).toBeCloseTo(51.84, 5);
    expect(distance(course[0], spot.at)).toBeCloseTo(3500, -1);
  });
});
