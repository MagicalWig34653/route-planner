// Two people changed one route from the same state. What either did stays; where both did the same thing
// differently, the one who saved first wins.
import { legEnds, newLeg } from '../planner/plan';
import type { Leg, Plan, Point } from '../planner/types';

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const pick = <T>(base: T, mine: T, theirs: T): T => (same(mine, base) ? theirs : same(theirs, base) ? mine : theirs);

function mergePoints(base: Plan, mine: Plan, theirs: Plan): Point[] {
  const byId = (plan: Plan) => new Map(plan.points.map((point) => [point.id, point]));
  const before = byId(base), own = byId(mine), other = byId(theirs);
  const gone = (id: string) => before.has(id) && (!own.has(id) || !other.has(id));
  const at = (id: string) => (before.has(id) ? pick(before.get(id)!.at, own.get(id)!.at, other.get(id)!.at) : (own.get(id) ?? other.get(id))!.at);

  // The order of the old points is mine only if nobody else touched it.
  const order = (plan: Plan) => plan.points.map(({ id }) => id).filter((id) => before.has(id) && own.has(id) && other.has(id));
  const reordered = !same(order(mine), order(base)) && same(order(theirs), order(base));
  const [first, second] = reordered ? [mine, theirs] : [theirs, mine];

  const ids = first.points.map(({ id }) => id).filter((id) => !gone(id));
  // What only the other side added goes behind the point it followed there, after what was put there first.
  let previous: string | null = null;
  for (const { id } of second.points) {
    if (gone(id)) continue;
    if (!ids.includes(id) && !before.has(id)) {
      let place = previous === null ? 0 : ids.indexOf(previous) + 1;
      while (place < ids.length && !before.has(ids[place]) && !second.points.some((point) => point.id === ids[place])) place++;
      ids.splice(place, 0, id);
    }
    if (ids.includes(id)) previous = id;
  }
  // What a point was put there for goes with its place: whoever's place wins brings its stop.
  return ids.map((id) => {
    const place = at(id), stop = [theirs, mine].map((plan) => plan.points.find((point) => point.id === id)).find((point) => point && same(point.at, place))?.stop;
    return { id, at: place, ...(stop && { stop }) };
  });
}

export function mergePlans(base: Plan, mine: Plan, theirs: Plan): Plan {
  const points = mergePoints(base, mine, theirs);
  const closed = points.length > 1 && pick(base.closed, mine.closed, theirs.closed);
  const merged: Plan = {
    ...theirs,
    name: pick(base.name, mine.name, theirs.name),
    bike: pick(base.bike, mine.bike, theirs.bike),
    avoidBigRoads: pick(base.avoidBigRoads, mine.avoidBigRoads, theirs.avoidBigRoads),
    points,
    closed,
    legs: [],
  };
  /** The leg of a plan between these two points, if both still are where that leg knows them. */
  const between = (plan: Plan, from: Point, to: Point): Leg | undefined =>
    plan.legs.find((_, i) => {
      const [a, b] = legEnds(plan, i);
      return a.id === from.id && b.id === to.id && same(a.at, from.at) && same(b.at, to.at);
    });
  const settings = (plan: Plan) => plan.bike === merged.bike && plan.avoidBigRoads === merged.avoidBigRoads;
  for (let i = 0; i < points.length - (closed ? 0 : 1); i++) {
    const from = points[i], to = points[(i + 1) % points.length];
    const own = between(mine, from, to), other = between(theirs, from, to), old = between(base, from, to);
    // A line planned for another bike is only kept when it is held or drawn.
    const fits = (leg: Leg | undefined, plan: Plan) => (leg && (settings(plan) || leg.held || leg.kind !== 'routed') ? leg : undefined);
    const mineFits = fits(own, mine), theirsFits = fits(other, theirs);
    const iChanged = mineFits && !same(mineFits, old) && (!theirsFits || same(theirsFits, old));
    merged.legs.push((iChanged ? mineFits : (theirsFits ?? mineFits)) ?? newLeg());
  }
  return merged;
}
