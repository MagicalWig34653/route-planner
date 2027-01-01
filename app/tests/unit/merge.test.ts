import { describe, expect, it } from 'vitest';
import { addPoint, emptyPlan, holdLeg, movePoint, removePoint } from '../../src/planner/plan';
import { mergePlans } from '../../src/together/merge';
import type { Plan } from '../../src/planner/types';

const at = (i: number): [number, number] => [10 + i / 100, 51];
const base = [0, 1, 2].reduce((plan, i) => addPoint(plan, at(i)), emptyPlan());
const places = (plan: Plan) => plan.points.map(({ at }) => Math.round((at[0] - 10) * 100));
const sound = (plan: Plan) => {
  expect(plan.legs.length).toBe(Math.max(0, plan.points.length - (plan.closed ? 0 : 1)));
  expect(new Set(plan.legs.map(({ id }) => id)).size).toBe(plan.legs.length);
};

describe('two people change a route at the same time', () => {
  it('keeps what both added', () => {
    const mine = addPoint(base, at(3)), theirs = addPoint(base, at(4));
    const merged = mergePlans(base, mine, theirs);
    expect(places(merged).sort()).toEqual([0, 1, 2, 3, 4]);
    sound(merged);
    // What the other one planned stays exactly as it was.
    expect(merged.legs.slice(0, 3).map(({ id }) => id)).toEqual(theirs.legs.map(({ id }) => id));
  });

  it('keeps moves of different points, and theirs where both moved the same', () => {
    const mine = movePoint(movePoint(base, 0, at(20)), 1, at(21)), theirs = movePoint(movePoint(base, 2, at(22)), 1, at(23));
    const merged = mergePlans(base, mine, theirs);
    expect(places(merged)).toEqual([20, 23, 22]);
    sound(merged);
  });

  it('keeps a removal beside an addition', () => {
    const mine = removePoint(base, 0), theirs = addPoint(base, at(5));
    const merged = mergePlans(base, mine, theirs);
    expect(places(merged)).toEqual([1, 2, 5]);
    sound(merged);
  });

  it('keeps a held leg whoever held it', () => {
    const theirs = addPoint(base, at(6));
    expect(mergePlans(base, holdLeg(base, 0, true), theirs).legs[0].held).toBe(true);
    expect(mergePlans(base, theirs, holdLeg(base, 0, true)).legs[0].held).toBe(true);
  });

  it('takes the name and the bike of whoever changed them', () => {
    const merged = mergePlans(base, { ...base, name: 'Neu' }, { ...base, bike: 'gravel' });
    expect([merged.name, merged.bike]).toEqual(['Neu', 'gravel']);
  });

  it('keeps an added point between the neighbours it was put between', () => {
    const mine = { ...base, points: base.points.toSpliced(1, 0, { id: 'mid', at: at(9) }), legs: base.legs.toSpliced(0, 1, { id: 'a', kind: 'routed' as const, held: false }, { id: 'b', kind: 'routed' as const, held: false }) };
    const merged = mergePlans(base, mine, movePoint(base, 2, at(12)));
    expect(places(merged)).toEqual([0, 9, 1, 12]);
    expect(merged.legs.slice(0, 2).map(({ id }) => id)).toEqual(['a', 'b']);
    sound(merged);
  });
});

it('keeps the stop of a point, until that point is moved', () => {
  const plain = addPoint(addPoint(emptyPlan(), [10, 50]).plan, [10.1, 50]).plan;
  const stop = { name: 'Hofcafé', opening_hours: null };
  const base: Plan = { ...plain, points: plain.points.map((point, i) => (i === 1 ? { ...point, stop } : point)) };
  expect(mergePlans(base, { ...base, name: 'Mine' }, base).points[1].stop).toEqual(stop);
  expect(movePoint(base, 1, [10.2, 50]).points[1].stop).toBeUndefined();
});
