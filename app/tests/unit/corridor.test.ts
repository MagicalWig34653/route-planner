import { describe, expect, it } from 'vitest';
import { corridorTiles } from '../../src/offline/corridor';
import type { LonLat } from '../../src/planner/types';

const tileOf = ([lon, lat]: LonLat, z: number) => {
  const n = 2 ** z;
  return `${z}/${Math.floor(((lon + 180) / 360) * n)}/${Math.floor(((1 - Math.asinh(Math.tan((lat * Math.PI) / 180)) / Math.PI) / 2) * n)}`;
};
/** 14 km from west to east with only two points: tiles between them count too. */
const course: LonLat[] = [[10.7, 51.84], [10.9, 51.84]];

describe('the map along a route, for a place without network', () => {
  const tiles = corridorTiles(course);

  it('covers every part of the way on every zoom, for every layer of the map', () => {
    const names = new Set(tiles.map(({ layer, z, x, y }) => `${layer}/${z}/${x}/${y}`));
    for (let lon = 10.7; lon <= 10.9; lon += 0.002) {
      for (let z = 3; z <= 14; z++) expect(names.has(`detail/${tileOf([lon, 51.84], z)}`)).toBe(true);
      for (let z = 3; z <= 14; z++) expect(names.has(`ocean/${tileOf([lon, 51.84], z)}`)).toBe(true);
      for (let z = 6; z <= 11; z++) expect(names.has(`cover/${tileOf([lon, 51.84], z)}`)).toBe(true);
      for (let z = 3; z <= 11; z++) expect(names.has(`terrain/${tileOf([lon, 51.84], z)}`)).toBe(true);
    }
    expect(names.size).toBe(tiles.length);
  });

  it('includes the neighbours and stays small', () => {
    const [z, x, y] = tileOf([10.7, 51.84], 14).split('/').map(Number);
    expect(tiles.some((tile) => tile.layer === 'detail' && tile.z === z && tile.x === x - 1 && tile.y === y + 1)).toBe(true);
    expect(tiles.length).toBeLessThan(600);
  });

  it('leaves out the finest zoom for very long routes', () => {
    const long = corridorTiles([[5, 51], [13, 51]]);
    expect(long.some(({ z }) => z === 14)).toBe(false);
    expect(long.length).toBeLessThan(6000);
  });
});
