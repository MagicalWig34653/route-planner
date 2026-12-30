// The map tiles along a route, for opening it where there is no network.
import { distance } from '../planner/heights';
import type { LonLat } from '../planner/types';

export interface Tile { layer: 'detail' | 'cover' | 'ocean' | 'terrain'; z: number; x: number; y: number }

/** The zooms the style asks each layer for. Contour lines are made from the terrain. */
const LAYERS = [['detail', 3, 14], ['ocean', 3, 14], ['cover', 6, 11], ['terrain', 3, 11]] as const;
/** Above this the finest zoom would be too much to keep. */
const LONG_M = 250_000;

const column = (lon: number, n: number) => ((lon + 180) / 360) * n;
const row = (lat: number, n: number) => ((1 - Math.asinh(Math.tan((lat * Math.PI) / 180)) / Math.PI) / 2) * n;

/** The tiles the way runs through at a zoom, and those beside them. */
function around(course: LonLat[], z: number): [number, number][] {
  const n = 2 ** z, found = new Map<string, [number, number]>();
  const add = (x: number, y: number) => {
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      const a = Math.floor(x) + dx, b = Math.floor(y) + dy;
      if (a >= 0 && a < n && b >= 0 && b < n) found.set(`${a}/${b}`, [a, b]);
    }
  };
  for (let i = 0; i < course.length; i++) {
    const x = column(course[i][0], n), y = row(course[i][1], n);
    add(x, y);
    if (i + 1 === course.length) break;
    const nx = column(course[i + 1][0], n), ny = row(course[i + 1][1], n);
    const steps = Math.ceil(Math.max(Math.abs(nx - x), Math.abs(ny - y)) * 2);
    for (let k = 1; k < steps; k++) add(x + ((nx - x) * k) / steps, y + ((ny - y) * k) / steps);
  }
  return [...found.values()];
}

export function corridorTiles(course: LonLat[]): Tile[] {
  let length = 0;
  for (let i = 1; i < course.length; i++) length += distance(course[i - 1], course[i]);
  const finest = length > LONG_M ? 13 : 14;
  const zooms = new Map<number, [number, number][]>();
  return LAYERS.flatMap(([layer, from, to]) =>
    Array.from({ length: Math.min(to, finest) - from + 1 }, (_, i) => from + i).flatMap((z) => {
      if (!zooms.has(z)) zooms.set(z, around(course, z));
      return zooms.get(z)!.map(([x, y]): Tile => ({ layer, z, x, y }));
    }),
  );
}
