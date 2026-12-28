// Heights along a route. Same method as tools/elevation/ascent.py, which was checked
// against laser scans and published climbs.
import type { Coordinate } from './types';

const EARTH_M = 6371008.8, RAD = Math.PI / 180;
export const STEP_M = 20;
/** Ups and downs below this are noise. */
const THRESHOLD_M = 5;
/** A road this far above or below the ground is a bridge or a tunnel. */
const JUMP_M = 20;

/** Metres between two places. */
export function distance(a: ArrayLike<number | null>, b: ArrayLike<number | null>): number {
  const [lon1, lat1, lon2, lat2] = [a[0]! * RAD, a[1]! * RAD, b[0]! * RAD, b[1]! * RAD];
  return 2 * EARTH_M * Math.asin(Math.sqrt(Math.sin((lat2 - lat1) / 2) ** 2 + Math.cos(lat1) * Math.cos(lat2) * Math.sin((lon2 - lon1) / 2) ** 2));
}

/** The place at fraction t between two places. */
export const between = (a: Coordinate, b: Coordinate, t: number): Coordinate =>
  [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), a[2] === null || b[2] === null ? null : a[2] + t * (b[2] - a[2])];

/** Places every 20 m along the line. */
export function resample(line: Coordinate[], step = STEP_M): Coordinate[] {
  if (!line.length) return [];
  const samples = [line[0]];
  let carry = 0;
  for (let i = 1; i < line.length; i++) {
    const length = distance(line[i - 1], line[i]);
    let at = step - carry;
    for (; at <= length; at += step) samples.push(between(line[i - 1], line[i], at / length));
    carry = length - (at - step);
  }
  return samples;
}

/** Terrain height, except where the road is far above or below it. */
export const combine = (ground: (number | null)[], network: (number | null)[], jump: number) =>
  ground.map((height, i) => (height === null || (network[i] !== null && Math.abs(height - network[i]) > jump) ? network[i] : height));

/** Running mean over 2 * half + 1 values, fewer at the ends. */
export function smooth(values: number[], half: number): number[] {
  const total = [0];
  for (const value of values) total.push(total.at(-1)! + value);
  return values.map((_, i) => {
    const from = Math.max(0, i - half), to = Math.min(values.length, i + half + 1);
    return (total[to] - total[from]) / (to - from);
  });
}

/** Sum of all climbs, ignoring ups and downs smaller than the threshold. */
export function climb(heights: number[], threshold: number): number {
  let total = 0, low = heights[0], high = low, climbing = false;
  for (const height of heights) {
    if (climbing) {
      if (height > high) high = height;
      else if (high - height >= threshold) {
        total += high - low;
        low = height;
        climbing = false;
      }
    } else if (height < low) low = height;
    else if (height - low >= threshold) {
      high = height;
      climbing = true;
    }
  }
  return climbing ? total + high - low : total;
}

/** Puts a straight line through places nobody knows the height of, and a level one at the ends. */
function fillGaps(heights: (number | null)[]): number[] | null {
  const first = heights.findIndex((height) => height !== null);
  if (first < 0) return null;
  const filled = [...heights] as number[];
  filled.fill(filled[first], 0, first);
  let last = first;
  for (let i = first + 1; i < heights.length; i++) {
    if (heights[i] === null) continue;
    for (let k = last + 1; k < i; k++) filled[k] = filled[last] + ((k - last) / (i - last)) * (filled[i] - filled[last]);
    last = i;
  }
  return filled.fill(filled[last], last + 1);
}

/** Metres of climbing and the smoothed height at every sample; null when no height is known at all. */
export function ascent(samples: Coordinate[], ground: (number | null)[]): { metres: number; heights: number[] } | null {
  const filled = fillGaps(combine(ground, samples.map((sample) => sample[2]), JUMP_M));
  if (!filled) return null;
  const heights = smooth(filled, 2);
  return { metres: climb(heights, THRESHOLD_M), heights };
}

/** Height stored in the colours of a terrain picture. */
export const terrariumHeight = (red: number, green: number, blue: number) => red * 256 + green + blue / 256 - 32768;
