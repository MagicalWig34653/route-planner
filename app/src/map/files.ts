const BLOCK_ZOOM = 6;

/** File that holds a tile: a block of zoom 6 or one of the files for the whole area. */
export function fileOf(layer: string, z: number, x: number, y: number, blocks: ReadonlySet<string>): string | null {
  if (layer === 'ocean') return 'map/ocean.pmtiles';
  if (z < BLOCK_ZOOM) return layer === 'detail' ? 'map/overview.pmtiles' : null;
  const shift = z - BLOCK_ZOOM, block = `${x >> shift}-${y >> shift}`;
  return blocks.has(block) ? `map/${layer}-${block}.pmtiles` : null;
}
