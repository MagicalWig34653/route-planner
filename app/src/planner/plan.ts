import type { Bike, Change, Coordinate, Leg, Line, Lines, LonLat, Plan, Point, Section } from './types';

/** The way at this place is held. Release it first, then it may change. */
export class HeldLeg extends Error {
  constructor(readonly leg: number) {
    super('this leg is held');
    this.name = 'HeldLeg';
  }
}

export const newId = () => crypto.randomUUID();
export const newLeg = (kind: Leg['kind'] = 'routed'): Leg => ({ id: newId(), kind, held: false });
/** The leg that takes the place of one whose way has to change. */
const renewed = (leg: Leg): Leg => newLeg(leg.kind === 'drawn' ? 'drawn' : 'routed');

export const emptyPlan = (bike: Bike = 'road', avoidBigRoads = true): Plan => ({ name: '', bike, avoidBigRoads, points: [], legs: [], closed: false });

export const straight = (from: Coordinate, to: Coordinate): Line => ({ coordinates: [from, to], sections: [{ start: 0, surface: 'unknown', bigRoad: false, oneWay: false, steps: false }] });

export const legEnds = (plan: Pick<Plan, 'points'>, leg: number): [Point, Point] => [plan.points[leg], plan.points[(leg + 1) % plan.points.length]];

/** The legs that end or start at a point, in riding order. */
export function legsAt(plan: Plan, point: number): number[] {
  const before = point > 0 ? point - 1 : plan.closed ? plan.legs.length - 1 : -1;
  return [before, point].filter((leg) => leg >= 0 && leg < plan.legs.length);
}

function mayChange(plan: Plan, legs: number[]) {
  const held = legs.find((leg) => plan.legs[leg].held);
  if (held !== undefined) throw new HeldLeg(held);
}

export function addPoint(plan: Plan, at: LonLat, { drawn = false } = {}): Plan {
  const points = [...plan.points, { id: newId(), at }];
  if (!plan.points.length) return { ...plan, points };
  const leg = newLeg(drawn ? 'drawn' : 'routed');
  if (!plan.closed) return { ...plan, points, legs: [...plan.legs, leg] };
  const home = plan.legs.length - 1;
  mayChange(plan, [home]);
  return { ...plan, points, legs: [...plan.legs.slice(0, home), leg, renewed(plan.legs[home])] };
}

export function movePoint(plan: Plan, index: number, at: LonLat): Plan {
  const touched = legsAt(plan, index);
  mayChange(plan, touched);
  return {
    ...plan,
    points: plan.points.map((point, i) => (i === index ? { id: point.id, at } : point)),
    legs: plan.legs.map((leg, i) => (touched.includes(i) ? renewed(leg) : leg)),
  };
}

export function removePoint(plan: Plan, index: number): Plan {
  const touched = legsAt(plan, index);
  mayChange(plan, touched);
  const points = plan.points.filter((_, i) => i !== index);
  if (points.length < 2) return { ...plan, points, legs: [], closed: false };
  const legs = plan.legs.filter((_, i) => !touched.includes(i));
  if (touched.length === 2) {
    const joined = newLeg(touched.every((leg) => plan.legs[leg].kind === 'drawn') ? 'drawn' : 'routed');
    // Without the start of a loop, the joined leg becomes the way home.
    legs.splice(index === 0 ? legs.length : touched[0], 0, joined);
  }
  return { ...plan, points, legs };
}

/** A place on the line of a leg: between coordinate `after` and the next one. */
export interface Spot { after: number; at: Coordinate }

/** Puts a point on the line itself. Both halves together run exactly where the leg ran. */
export function splitLeg(plan: Plan, lines: Lines, index: number, spot: Spot): Change {
  const leg = plan.legs[index], line = lines.get(leg.id);
  if (!line) throw new Error('this leg has no line yet');
  const cut = spot.after + 1;
  const before = line.sections.filter((section) => section.start < cut);
  const current = before.at(-1);
  const halves: Line[] = [
    { coordinates: [...line.coordinates.slice(0, cut), spot.at], sections: before },
    {
      coordinates: [spot.at, ...line.coordinates.slice(cut)],
      sections: [
        ...(current ? [{ ...current, start: 0 }] : []),
        // Everything moves up by the coordinates of the first half, less the shared one.
        ...line.sections.filter((section) => section.start >= cut).map((section) => ({ ...section, start: section.start - cut + 1 })),
      ],
    },
  ];
  if (line.verbatim) {
    const written = writtenPlace(spot.at);
    halves[0].verbatim = [...line.verbatim.slice(0, cut), written];
    halves[1].verbatim = [written, ...line.verbatim.slice(cut)];
  }
  const legs = halves.map(() => ({ ...leg, id: newId() }));
  const point: Point = { id: newId(), at: [spot.at[0], spot.at[1]] };
  return {
    plan: { ...plan, points: plan.points.toSpliced(index + 1, 0, point), legs: plan.legs.toSpliced(index, 1, ...legs) },
    lines: legs.map((half, i) => [half.id, halves[i]]),
  };
}

/** "lat lon height", the height empty when unknown. */
export const writtenPlace = ([lon, lat, height]: Coordinate) => `${decimal(lat, 7)} ${decimal(lon, 7)} ${height === null ? '' : decimal(height, 1)}`;
/** Without trailing zeros and never as "5e-7", which GPX does not know. */
const decimal = (value: number, digits: number) => value.toFixed(digits).replace(/\.?0+$/, '').replace(/^-0$/, '0');

export function closeLoop(plan: Plan, closed: boolean): Plan {
  if (closed === plan.closed || plan.points.length < 2) return plan;
  if (closed) return { ...plan, closed, legs: [...plan.legs, newLeg()] };
  mayChange(plan, [plan.legs.length - 1]);
  return { ...plan, closed, legs: plan.legs.slice(0, -1) };
}

function reverseLine(line: Line): Line {
  const last = line.coordinates.length - 1;
  const sections: Section[] = line.sections
    .map((section, i) => ({ ...section, start: last - (line.sections[i + 1]?.start ?? last) }))
    .reverse();
  const back: Line = { coordinates: line.coordinates.toReversed(), sections };
  if (line.verbatim) back.verbatim = line.verbatim.toReversed();
  return back;
}

/** The same leg ridden the other way, with its line if that may be ridden back. */
function turnLeg(leg: Leg, lines: Lines): [Leg, Line | undefined] {
  const line = lines.get(leg.id);
  const oneWay = leg.kind === 'routed' && !leg.held && line?.sections.some((section) => section.oneWay);
  return [{ ...leg, id: newId() }, line && !oneWay ? reverseLine(line) : undefined];
}

export function reversePlan(plan: Plan, lines: Lines): Change {
  const turned = plan.legs.toReversed().map((leg) => turnLeg(leg, lines));
  const points = plan.closed ? [plan.points[0], ...plan.points.slice(1).reverse()] : plan.points.toReversed();
  return {
    plan: { ...plan, points, legs: turned.map(([leg]) => leg) },
    lines: turned.flatMap(([leg, line]): [string, Line][] => (line ? [[leg.id, line]] : [])),
  };
}

/** Rides one leg the other way round: its two points swap places. */
export function reverseLeg(plan: Plan, lines: Lines, index: number): Change {
  const next = (index + 1) % plan.points.length;
  const neighbours = [...legsAt(plan, index), ...legsAt(plan, next)].filter((leg) => leg !== index);
  mayChange(plan, neighbours);
  const [turned, line] = turnLeg(plan.legs[index], lines);
  const points = plan.points.with(index, plan.points[next]).with(next, plan.points[index]);
  const legs = plan.legs.map((leg, i) => (i === index ? turned : neighbours.includes(i) ? renewed(leg) : leg));
  return { plan: { ...plan, points, legs }, lines: line ? [[turned.id, line]] : [] };
}

export const holdLeg = (plan: Plan, index: number, held: boolean): Plan => ({ ...plan, legs: plan.legs.with(index, { ...plan.legs[index], held }) });

export function drawLeg(plan: Plan, index: number, drawn: boolean): Plan {
  mayChange(plan, [index]);
  return { ...plan, legs: plan.legs.with(index, newLeg(drawn ? 'drawn' : 'routed')) };
}

const planAgain = (plan: Plan): Plan => ({ ...plan, legs: plan.legs.map((leg) => (leg.kind === 'routed' && !leg.held ? renewed(leg) : leg)) });
export const setBike = (plan: Plan, bike: Bike): Plan => (bike === plan.bike ? plan : planAgain({ ...plan, bike }));
export const setAvoidBigRoads = (plan: Plan, avoidBigRoads: boolean): Plan => (avoidBigRoads === plan.avoidBigRoads ? plan : planAgain({ ...plan, avoidBigRoads }));
