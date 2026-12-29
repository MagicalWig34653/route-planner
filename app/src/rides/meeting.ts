// Where to join a ride. All of this runs on the device of whoever joins: where they start never leaves it.
import { between, distance } from '../planner/heights';
import type { LonLat } from '../planner/types';

/** A public place as the search files know it. */
export interface Place { name: string; kind: 'station' | 'town'; at: LonLat }
/** A place on the course to join at. A bare point has no name. */
export interface Spot { at_m: number; at: LonLat; name: string; kind: Place['kind'] | 'point' }

/** A place this far from the course still counts as on the way. */
const BESIDE_M = 300;
/** Two places closer together along the course are one meeting point. */
const APART_M = 500;
const GRID_M = 1000;

function alongOf(course: LonLat[]) {
  const along = [0];
  for (let i = 1; i < course.length; i++) along.push(along[i - 1] + distance(course[i - 1], course[i]));
  return along;
}

/** The point of the course closest to a place, and how far away that is. */
function project(course: LonLat[], along: number[], [lon, lat]: LonLat) {
  const squeeze = Math.cos((lat * Math.PI) / 180);
  let best = { away: Infinity, at_m: 0, at: course[0] };
  let nearest = Infinity;
  for (let i = 0; i + 1 < course.length; i++) {
    const a = course[i], b = course[i + 1];
    const dx = (b[0] - a[0]) * squeeze, dy = b[1] - a[1], px = (lon - a[0]) * squeeze, py = lat - a[1];
    const t = Math.min(1, Math.max(0, (px * dx + py * dy) / (dx * dx + dy * dy || 1)));
    const flat = Math.hypot(px - t * dx, py - t * dy);
    if (flat >= nearest) continue;
    nearest = flat;
    const [x, y] = between([...a, null], [...b, null], t), at: LonLat = [x, y];
    best = { away: distance(at, [lon, lat]), at_m: along[i] + distance(a, at), at };
  }
  return best;
}

/** Rounded down, so it is never beyond the end. */
const spot = (at_m: number, at: LonLat, name: string, kind: Spot['kind']): Spot => ({ at_m: Math.floor(at_m), at, name, kind });

/**
 * The meeting points a course offers: public places beside it, so that a point says nothing about where anybody lives.
 * Only where there is none, points a kilometre apart.
 */
export function spotsAlong(course: LonLat[], places: Place[]): Spot[] {
  const along = alongOf(course), found: Spot[] = [];
  const beside = places.map((place) => ({ place, ...project(course, along, place.at) })).filter(({ away }) => away <= BESIDE_M);
  // Stations first, so that they win where two places are next to each other.
  beside.sort((a, b) => Number(b.place.kind === 'station') - Number(a.place.kind === 'station') || a.away - b.away);
  for (const { place, at_m, at } of beside) {
    if (found.every((other) => Math.abs(other.at_m - at_m) >= APART_M)) found.push(spot(at_m, at, place.name, place.kind));
  }
  if (found.length) return found.sort((a, b) => a.at_m - b.at_m);
  let i = 0;
  for (let at_m = 0; at_m <= along.at(-1)!; at_m += GRID_M) {
    while (i + 2 < course.length && along[i + 1] < at_m) i++;
    const [x, y] = between([...course[i], null], [...course[i + 1], null], (at_m - along[i]) / (along[i + 1] - along[i] || 1));
    found.push(spot(at_m, [x, y], '', 'point'));
  }
  return found;
}

/** The ones worth asking the router about: nearest in a straight line. */
export const shortlist = (spots: Spot[], start: LonLat, count = 4) => spots.toSorted((a, b) => distance(a.at, start) - distance(b.at, start)).slice(0, count);

/** How coarse the nearest point is: the exact one would often be the door of whoever asks. */
const COARSE_M = 500;

/** The shortest way there of all. It may show roughly where somebody lives, so it is only ever an extra choice. */
export function nearestOnCourse(course: LonLat[], start: LonLat): Spot {
  const along = alongOf(course), exact = project(course, along, start).at_m;
  const at_m = Math.min(Math.round(exact / COARSE_M) * COARSE_M, Math.floor(along.at(-1)!));
  let i = 0;
  while (i + 2 < course.length && along[i + 1] < at_m) i++;
  const [x, y] = between([...course[i], null], [...course[i + 1], null], (at_m - along[i]) / (along[i + 1] - along[i] || 1));
  return spot(at_m, [x, y], '', 'point');
}
