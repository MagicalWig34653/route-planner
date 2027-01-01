import { describe, expect, test } from 'vitest';
import { addDays, bars, blankStep, fromParts, monthWeeks, mondayOf, partTotals, span, timeText, toParts, type Part } from '../../src/training/plan';

const intervals: Part[] = [
  { name: 'Einfahren', seconds: 900, zone: 2 },
  { times: 3, steps: [{ name: 'Zügig', seconds: 720, zone: 4 }, { name: '', seconds: 90, zone: 1 }] },
];

describe('days', () => {
  test('a week starts on Monday, also across the year', () => {
    expect(mondayOf('2027-01-03')).toBe('2026-12-28');
    expect(mondayOf('2027-01-04')).toBe('2027-01-04');
  });
  test('adding days is not confused by the change to summer time', () => {
    expect(addDays('2027-03-27', 2)).toBe('2027-03-29');
    expect(addDays('2027-01-01', -1)).toBe('2026-12-31');
  });
  test('a month is shown in whole weeks', () => {
    const weeks = monthWeeks('2027-02-14');
    expect(weeks).toHaveLength(4);
    expect([weeks[0][0], weeks[3][6]]).toEqual(['2027-02-01', '2027-02-28']);
    expect(monthWeeks('2027-05-01')[0][0]).toBe('2027-04-26');
  });
  test('a week is named the way people say it', () => {
    expect(span('2027-01-04')).toBe('4. bis 10. Januar');
    expect(span('2027-03-29')).toBe('29. März bis 4. April');
  });
});

describe('steps', () => {
  test('times are written without zeros', () => {
    expect([30, 90, 720, 3600, 4500, 0].map(timeText)).toEqual(['30 Sek', '1 Min 30 Sek', '12 Min', '1 Std', '1 Std 15 Min', '0 Min']);
  });
  test('length and load are counted like on the server', () => {
    expect(partTotals(intervals)).toEqual({ seconds: 900 + 3 * 810, load: Math.round((900 * 2 + 3 * (720 * 4 + 90)) / 60) });
  });
  test('the picture shows every repetition', () => {
    expect(bars(intervals).map(({ zone }) => zone)).toEqual([2, 4, 1, 4, 1, 4, 1]);
  });
  test('the form gives back what it was given', () => {
    expect(toParts(fromParts(intervals))).toEqual(intervals);
    expect(toParts([{ key: 1, steps: [blankStep()] }])).toEqual([{ name: '', seconds: 600, zone: 2 }]);
  });
  test('an emptied field counts as nothing', () => {
    const [form] = fromParts([intervals[0]]);
    form.steps[0].minutes = null;
    expect(toParts([form])[0]).toMatchObject({ seconds: 0 });
  });
});
