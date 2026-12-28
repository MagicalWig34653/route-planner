// The legs of a plan put together, and everything the reader wants to know about them.
import { between, distance } from './heights';
import { legEnds, type Spot } from './plan';
import type { Bike, Coordinate, Lines, LonLat, Plan, Section, Surface } from './types';

export interface RouteSection extends Section {
  /** This leg is still being planned; it is shown as a straight line. */
  pending?: boolean;
}

export interface Route {
  coordinates: Coordinate[];
  /** Metres from the start, one value per coordinate. */
  along: number[];
  length: number;
  sections: RouteSection[];
  /** First coordinate of each leg, and its last one. */
  legStarts: number[];
  legEnds: number[];
  complete: boolean;
}

const same = (a: Coordinate | undefined, b: Coordinate) => a?.[0] === b[0] && a[1] === b[1];

const UNKNOWN = { surface: 'unknown', bigRoad: false, oneWay: false, steps: false } as const;

export function joinRoute(plan: Pick<Plan, 'points' | 'legs'>, lines: Lines): Route {
  const coordinates: Coordinate[] = [], sections: RouteSection[] = [], legStarts: number[] = [], ends: number[] = [];
  let complete = true;
  plan.legs.forEach((leg, i) => {
    const [from, to] = legEnds(plan, i), line = lines.get(leg.id);
    complete &&= !!line;
    const own: Coordinate[] = line?.coordinates ?? [[...from.at, null], [...to.at, null]];
    const shared = same(coordinates.at(-1), own[0]) ? 1 : 0;
    const start = coordinates.length - shared;
    // The next leg starts beside this one: nobody knows what lies between.
    if (!shared && coordinates.length) sections.push({ start: start - 1, ...UNKNOWN });
    legStarts.push(start);
    for (let k = shared; k < own.length; k++) coordinates.push(own[k]);
    ends.push(coordinates.length - 1);
    for (const section of line?.sections ?? [{ start: 0, ...UNKNOWN, pending: true }]) sections.push({ ...section, start: section.start + start });
  });
  if (!coordinates.length) for (const { at } of plan.points) coordinates.push([...at, null]);
  const along = [0];
  for (let i = 1; i < coordinates.length; i++) along.push(along[i - 1] + distance(coordinates[i - 1], coordinates[i]));
  return { coordinates, along, length: along.at(-1)!, sections, legStarts, legEnds: ends, complete };
}

/** Every section with its first and last coordinate and its metres along the route. */
export const stretches = (route: Route) => route.sections.map((section, i) => {
  const last = route.sections[i + 1]?.start ?? route.coordinates.length - 1;
  return { ...section, last, from: route.along[section.start], to: route.along[last] };
});

export function surfaceShares(route: Route): Record<Surface, number> {
  const shares = { asphalt: 0, rough: 0, gravel: 0, unknown: 0 };
  for (const { surface, from, to, pending } of stretches(route)) if (!pending) shares[surface] += to - from;
  return shares;
}

/** Big roads as metres along the route. Only crossing one does not count, nor does a short interruption. */
export function bigRoads(route: Route): { from: number; to: number }[] {
  const found: { from: number; to: number }[] = [];
  for (const { bigRoad, from, to } of stretches(route)) {
    if (!bigRoad || to <= from) continue;
    const previous = found.at(-1);
    if (previous && from - previous.to < 100) previous.to = to;
    else found.push({ from, to });
  }
  return found.filter(({ from, to }) => to - from >= CROSSING_M);
}
const CROSSING_M = 50;

/** Index of the last coordinate at or before this many metres. */
export function indexAt(route: Route, metres: number): number {
  let low = 0, high = route.along.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (route.along[middle] <= metres) low = middle;
    else high = middle - 1;
  }
  return low;
}

export function placeAt(route: Route, metres: number): Coordinate {
  const i = indexAt(route, metres);
  if (i + 1 >= route.coordinates.length) return route.coordinates[i];
  return between(route.coordinates[i], route.coordinates[i + 1], Math.max(0, (metres - route.along[i]) / (route.along[i + 1] - route.along[i])));
}

export interface RouteSpot extends Spot { leg: number; /** metres from the start */ along: number; /** metres from the wanted place */ away: number }

/** The place on the route, or on one leg of it, closest to a place on the map. */
export function nearestSpot(route: Route, [lon, lat]: LonLat, only?: number): RouteSpot {
  const squeeze = Math.cos((lat * Math.PI) / 180);
  let best = Infinity, spot: RouteSpot | undefined;
  route.legStarts.forEach((start, leg) => {
    if (only !== undefined && leg !== only) return;
    for (let i = start; i < route.legEnds[leg]; i++) {
      const a = route.coordinates[i], b = route.coordinates[i + 1];
      const dx = (b[0] - a[0]) * squeeze, dy = b[1] - a[1], px = (lon - a[0]) * squeeze, py = lat - a[1];
      const t = Math.min(1, Math.max(0, (px * dx + py * dy) / (dx * dx + dy * dy || 1)));
      const away = Math.hypot(px - t * dx, py - t * dy);
      if (away >= best) continue;
      best = away;
      const at = between(a, b, t);
      spot = { leg, after: i - start, at, along: route.along[i] + distance(a, at), away: distance(at, [lon, lat]) };
    }
  });
  return spot!;
}

/** Everyday speeds in km/h on level ground, and climbing in metres per hour. */
const PACE: Record<Bike, Record<Surface, number> & { climb: number }> = {
  road: { asphalt: 29, rough: 20, gravel: 13, unknown: 20, climb: 1500 },
  gravel: { asphalt: 28, rough: 20, gravel: 19, unknown: 21, climb: 1500 },
};

/** Rough riding time without breaks. */
export function minutes(shares: Record<Surface, number>, climbed: number, bike: Bike): number {
  const pace = PACE[bike];
  const level = (Object.keys(shares) as Surface[]).reduce((sum, surface) => sum + shares[surface] / 1000 / pace[surface], 0);
  return (level + climbed / pace.climb) * 60;
}
