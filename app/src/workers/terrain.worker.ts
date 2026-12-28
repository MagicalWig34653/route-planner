// Terrain heights: map tiles, contour lines and heights along a route.
import contour from 'maplibre-contour';
import { PMTiles } from 'pmtiles';
import { serve } from './rpc';

export const TERRAIN_ZOOM = 11;
let archive: PMTiles;

async function tile(z: number, x: number, y: number): Promise<ArrayBuffer | null> {
  return (await archive.getZxy(z, x, y))?.data ?? null;
}

let contours: InstanceType<typeof contour.LocalDemManager>;

const actions = {
  open(url: string) {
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
