// Terrain heights: map tiles, contour lines and heights along a route.
import contour from 'maplibre-contour';
import { PMTiles } from 'pmtiles';
import { getTile } from '../offline/store';
import { ascent, resample, STEP_M } from '../planner/heights';
import type { Coordinate } from '../planner/types';
import { serve } from './rpc';

export const TERRAIN_ZOOM = 11;
let archive: PMTiles;

let address: string;

async function tile(z: number, x: number, y: number): Promise<ArrayBuffer | null> {
  const asked = archive;
  try {
    return (await asked.getZxy(z, x, y))?.data ?? null;
  } catch (error) {
    // An archive remembers that its first request failed, so the next try needs a new one.
    if (archive === asked) archive = new PMTiles(address);
    // Without network: what was kept for a saved route.
    const kept = await getTile(`terrain/${z}/${x}/${y}`);
    if (kept) return kept;
    throw error;
  }
}

let contours: InstanceType<typeof contour.LocalDemManager>;

type Dem = Awaited<ReturnType<typeof contours.fetchAndParseTile>>;

/** Reads heights between the four closest points of the terrain grid. */
async function groundHeights(places: Coordinate[]): Promise<(number | null)[]> {
  const count = 2 ** TERRAIN_ZOOM, tiles = new Map<string, Promise<Dem | null>>();
  const tileAt = (x: number, y: number) => {
    const key = `${x}/${y}`;
    if (!tiles.has(key)) tiles.set(key, contours.fetchAndParseTile(TERRAIN_ZOOM, x, y, new AbortController()).catch(() => null));
    return tiles.get(key)!;
  };
  const SIZE = 512;
  const pixels = places.map(([lon, lat]) => [
    ((lon + 180) / 360) * count * SIZE - 0.5,
    ((1 - Math.asinh(Math.tan((lat * Math.PI) / 180)) / Math.PI) / 2) * count * SIZE - 0.5,
  ]);
  for (const [x, y] of pixels) for (const dx of [0, 1]) for (const dy of [0, 1]) void tileAt(Math.floor((Math.floor(x) + dx) / SIZE), Math.floor((Math.floor(y) + dy) / SIZE));
  const loaded = new Map(await Promise.all([...tiles].map(async ([key, tile]) => [key, await tile] as const)));
  return pixels.map(([x, y]) => {
    const left = Math.floor(x), top = Math.floor(y), fx = x - left, fy = y - top;
    let height = 0;
    for (const dx of [0, 1]) for (const dy of [0, 1]) {
      const px = left + dx, py = top + dy, tile = loaded.get(`${Math.floor(px / SIZE)}/${Math.floor(py / SIZE)}`);
      if (!tile) return null;
      height += tile.data[(py % SIZE) * SIZE + (px % SIZE)] * (dx ? fx : 1 - fx) * (dy ? fy : 1 - fy);
    }
    return height;
  });
}

const actions = {
  /** Metres of climbing and a height every 20 m, starting at the start. */
  async profile(line: Coordinate[]) {
    const samples = resample(line), found = ascent(samples, await groundHeights(samples));
    return found && { metres: found.metres, heights: Float32Array.from(found.heights), step: STEP_M };
  },
  open(url: string) {
    address = url;
    archive = new PMTiles(url);
    contours = new contour.LocalDemManager({
      demUrlPattern: '{z}/{x}/{y}',
      cacheSize: 60,
      encoding: 'terrarium',
      maxzoom: TERRAIN_ZOOM,
      timeoutMs: 20000,
      sparse: true,
      getTile: async (address) => {
        const [z, x, y] = address.split('/').map(Number);
        const data = await tile(z, x, y);
        if (!data) throw Object.assign(new Error('no terrain here'), { status: 404 });
        return { data: new Blob([data]) };
      },
    });
  },
  tile,
  async contours(z: number, x: number, y: number): Promise<ArrayBuffer | null> {
    const spacing = z >= 14 ? [10, 50] : z >= 12 ? [20, 100] : [50, 200];
    try {
      const made = await contours.fetchContourTile(z, x, y, { levels: spacing, overzoom: 1, contourLayer: 'contours', elevationKey: 'ele', levelKey: 'level' }, new AbortController());
      return made.arrayBuffer.slice(0); // the original stays in the cache
    } catch {
      return null; // outside the terrain data
    }
  },
};

export type TerrainActions = typeof actions;
serve(actions);
