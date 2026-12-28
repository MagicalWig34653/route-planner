import { describe, expect, test } from 'vitest';
import { addPoint, closeLoop, drawLeg, emptyPlan, HeldLeg, holdLeg, legEnds, movePoint, removePoint, reverseLeg, reversePlan, setAvoidBigRoads, setBike, splitLeg } from '../../src/planner/plan';
import type { Change, Coordinate, Line, LonLat, Plan } from '../../src/planner/types';

const START: LonLat[] = [[10, 50], [10.1, 50], [10.1, 50.1], [10, 50.1], [9.9, 50]];

/** A bent line between two points, different for every leg. */
function lineFor(from: LonLat, to: LonLat, oneWay = false): Line {
  const middle: Coordinate = [(from[0] + to[0]) / 2 + 0.01, (from[1] + to[1]) / 2, 210];
  return {
    coordinates: [[...from, 200], middle, [...to, 220]],
    sections: [{ start: 0, surface: 'asphalt', bigRoad: false, oneWay, steps: false }, { start: 1, surface: 'gravel', bigRoad: true, oneWay: false, steps: false }],
  };
}

function build(count = 5) {
  let plan = emptyPlan();
  for (const at of START.slice(0, count)) plan = addPoint(plan, at);
  const lines = new Map<string, Line>();
  route(plan, lines);
  return { plan, lines };
}

/** Stands in for the router: gives every leg without a line one. */
function route(plan: Plan, lines: Map<string, Line>) {
  plan.legs.forEach((leg, i) => {
    const [from, to] = legEnds(plan, i);
    if (!lines.has(leg.id)) lines.set(leg.id, lineFor(from.at, to.at));
  });
}
const apply = (change: Change, lines: Map<string, Line>) => (change.lines.forEach(([id, line]) => lines.set(id, line)), change.plan);
const ids = (plan: Plan) => plan.legs.map((leg) => leg.id);

describe('finished legs stay finished', () => {
  test('a new point at the end keeps every leg', () => {
    const { plan } = build();
    expect(ids(addPoint(plan, [9.8, 50])).slice(0, 4)).toEqual(ids(plan));
  });

  test('a new point in a closed loop replaces only the way home', () => {
    const plan = closeLoop(build().plan, true);
    const longer = addPoint(plan, [9.9, 49.9]);
    expect(ids(longer).slice(0, 4)).toEqual(ids(plan).slice(0, 4));
    expect(longer.legs).toHaveLength(6);
    expect(ids(plan)).not.toContain(longer.legs[4].id);
  });

  test('moving a point replaces only its two legs', () => {
    const { plan } = build();
    const moved = movePoint(plan, 2, [10.2, 50.2]);
    expect(ids(moved).map((id, i) => id === plan.legs[i].id)).toEqual([true, false, false, true]);
  });

  test('moving the start of a loop replaces the first and the last leg', () => {
    const plan = closeLoop(build().plan, true);
    const moved = movePoint(plan, 0, [10, 49.9]);
    expect(ids(moved).map((id, i) => id === plan.legs[i].id)).toEqual([false, true, true, true, false]);
  });

  test('removing a point joins its two legs and keeps the others', () => {
    const { plan } = build();
    const less = removePoint(plan, 1);
    expect(ids(less).slice(1)).toEqual(ids(plan).slice(2));
    expect(ids(removePoint(plan, 0))).toEqual(ids(plan).slice(1));
    expect(ids(removePoint(plan, 4))).toEqual(ids(plan).slice(0, 3));
  });

  test('a point put on the line does not move the line at all', () => {
    const { plan, lines } = build();
    const change = splitLeg(plan, lines, 1, { after: 1, at: [10.105, 50.075, 215] });
    const after = apply(change, lines);
    expect(ids(after).filter((id) => ids(plan).includes(id))).toEqual([plan.legs[0].id, plan.legs[2].id, plan.legs[3].id]);
    const [first, second] = [lines.get(after.legs[1].id)!, lines.get(after.legs[2].id)!];
    expect([...first.coordinates, ...second.coordinates.slice(2 - 1)]).toEqual([...lines.get(plan.legs[1].id)!.coordinates.slice(0, 2), [10.105, 50.075, 215], lines.get(plan.legs[1].id)!.coordinates[2]]);
    expect(second.sections[0]).toMatchObject({ start: 0, surface: 'gravel', bigRoad: true });
  });

  test('any series of changes leaves all other lines alone', () => {
    let seed = 42;
    const random = (n: number) => (seed = (seed * 16807) % 2147483647) % n;
    let { plan, lines } = build();
    for (let step = 0; step < 400; step++) {
      const at: LonLat = [10 + random(100) / 500, 50 + random(100) / 500], count = plan.points.length, i = random(count);
      const before = plan, legs = before.legs.length, frozen = new Map(before.legs.map((leg) => [leg.id, JSON.stringify(lines.get(leg.id))]));
      const near = (point: number) => new Set([before.legs[point]?.id, before.legs[before.closed ? (point - 1 + legs) % legs : point - 1]?.id]);
      let touched: Set<string | undefined>;
      switch (random(5)) {
        case 0: plan = addPoint(plan, at); touched = before.closed ? new Set([before.legs[legs - 1].id]) : new Set(); break;
        case 1: plan = movePoint(plan, i, at); touched = near(i); break;
        case 2: if (count < 4) continue; plan = removePoint(plan, i); touched = near(i); break;
        case 3: plan = apply(splitLeg(plan, lines, random(legs), { after: 0, at: [...at, 1] }), lines); touched = new Set(before.legs.filter((leg) => !ids(plan).includes(leg.id)).map((leg) => leg.id)); expect(touched.size).toBe(1); break;
        default: plan = closeLoop(plan, !plan.closed); touched = before.closed ? new Set([before.legs[legs - 1].id]) : new Set();
      }
      route(plan, lines);
      for (const [id, line] of frozen) {
        if (!touched.has(id)) expect(ids(plan), `step ${step}`).toContain(id);
        expect(JSON.stringify(lines.get(id))).toBe(line);
      }
      expect(plan.legs).toHaveLength(plan.points.length - (plan.closed ? 0 : 1));
    }
  });
});

describe('held legs', () => {
  test('keep their line and their points', () => {
    const plan = holdLeg(build().plan, 1, true);
    for (const change of [() => movePoint(plan, 1, [0, 0]), () => movePoint(plan, 2, [0, 0]), () => removePoint(plan, 2)]) expect(change).toThrow(HeldLeg);
    expect(movePoint(plan, 0, [9.9, 50]).legs[1].id).toBe(plan.legs[1].id);
    expect(holdLeg(plan, 1, false).legs[1].id).toBe(plan.legs[1].id);
  });

  test('survive a change of bike and road preference, the others are planned again', () => {
    const plan = holdLeg(build().plan, 1, true);
    for (const next of [setBike(plan, 'gravel'), setAvoidBigRoads(plan, false)])
      expect(ids(next).map((id, i) => id === plan.legs[i].id)).toEqual([false, true, false, false]);
    expect(setBike(plan, plan.bike)).toBe(plan);
  });

  test('may be split, both halves stay held', () => {
    const { plan, lines } = build();
    const after = splitLeg(holdLeg(plan, 1, true), lines, 1, { after: 0, at: [10.1, 50.02, 205] }).plan;
    expect(after.legs.map((leg) => leg.held)).toEqual([false, true, true, false, false]);
  });
});

describe('turning around', () => {
  test('the whole route keeps its line, point for point', () => {
    const { plan, lines } = build();
    const back = apply(reversePlan(plan, lines), lines);
    expect(back.points.map((point) => point.at)).toEqual([...START].reverse());
    expect(lines.get(back.legs[0].id)!.coordinates).toEqual([...lines.get(plan.legs[3].id)!.coordinates].reverse());
    expect(lines.get(back.legs[0].id)!.sections.map(({ start, surface }) => [start, surface])).toEqual([[0, 'gravel'], [1, 'asphalt']]);
  });

  test('legs with one-way streets are planned again', () => {
    const { plan, lines } = build(3);
    lines.set(plan.legs[0].id, lineFor(START[0], START[1], true));
    const { plan: back, lines: known } = reversePlan(plan, lines);
    expect(known.map(([id]) => id)).toEqual([back.legs[0].id]);
  });

  test('a loop starts at the same place', () => {
    const { plan, lines } = build();
    const loop = closeLoop(plan, true);
    route(loop, lines);
    const back = reversePlan(loop, lines).plan;
    expect(back.points.map((point) => point.at)).toEqual([START[0], START[4], START[3], START[2], START[1]]);
    expect(back.legs).toHaveLength(5);
  });

  test('a single leg turns around, only its neighbours are planned again', () => {
    const { plan, lines } = build();
    const change = reverseLeg(plan, lines, 1), after = apply(change, lines);
    expect(after.points.map((point) => point.at)).toEqual([START[0], START[2], START[1], START[3], START[4]]);
    expect(lines.get(after.legs[1].id)!.coordinates).toEqual([...lines.get(plan.legs[1].id)!.coordinates].reverse());
    expect(after.legs[3].id).toBe(plan.legs[3].id);
    expect(change.lines).toHaveLength(1);
  });
});

describe('drawing by hand', () => {
  test('goes straight and stays drawn when the point moves', () => {
    const plan = addPoint(build(2).plan, [10.2, 50], { drawn: true });
    expect(plan.legs[1].kind).toBe('drawn');
    expect(plan.points[2].free).toBe(true);
    expect(movePoint(plan, 2, [10.3, 50]).legs[1].kind).toBe('drawn');
  });

  test('a leg can be switched to drawn and back', () => {
    const { plan } = build(3), drawn = drawLeg(plan, 0, true);
    expect(drawn.legs.map((leg) => leg.kind)).toEqual(['drawn', 'routed']);
    expect(drawn.legs[1].id).toBe(plan.legs[1].id);
    expect(drawLeg(drawn, 0, false).legs[0].kind).toBe('routed');
  });
});

test('a loop needs two points and opens again when only one is left', () => {
  expect(closeLoop(addPoint(emptyPlan(), START[0]), true).closed).toBe(false);
  const two = closeLoop(build(2).plan, true);
  expect(two.legs).toHaveLength(2);
  expect(removePoint(two, 0)).toMatchObject({ closed: false, legs: [] });
});
