// Map tiles straight from the data files: the browser reads the few bytes it needs.
import { addProtocol, setWorkerUrl } from 'maplibre-gl';
import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url';
import { PMTiles } from 'pmtiles';
import { dataUrl, type Manifest } from '../data/manifest';
import { fileOf } from './files';
import { getTile } from '../offline/store';
import { connect } from '../workers/rpc';
import type { TerrainActions } from '../workers/terrain.worker';

setWorkerUrl(workerUrl);

/** An empty vector tile. MapLibre takes the buffer away, so every answer needs its own. */
const nothing = () => new ArrayBuffer(0);

export const terrain = connect<TerrainActions>(new Worker(new URL('../workers/terrain.worker.ts', import.meta.url), { type: 'module' }));

/** Makes `bike://<detail|cover|ocean|terrain|contours>/{z}/{x}/{y}` available to the map. */
export function registerTiles(manifest: Manifest) {
  const blocks = new Set(manifest.blocks), archives = new Map<string, PMTiles>();
  void terrain.open(dataUrl('terrain/terrain.pmtiles', manifest.version));
  addProtocol('bike', async ({ url }, abort) => {
    const [layer, ...zxy] = url.slice('bike://'.length).split('/');
    const [z, x, y] = zxy.map(Number);
    if (layer === 'contours') return { data: (await terrain.contours(z, x, y)) ?? nothing() };
    if (layer === 'terrain') return { data: (await terrain.tile(z, x, y)) ?? (await flatTile()) };
    const file = fileOf(layer, z, x, y, blocks);
    if (!file) return { data: nothing() };
    if (!archives.has(file)) archives.set(file, new PMTiles(dataUrl(file, manifest.version)));
    const archive = archives.get(file)!;
    try {
      return { data: (await archive.getZxy(z, x, y, abort.signal))?.data ?? nothing() };
    } catch (error) {
      // An archive remembers that its first request failed, so the next try needs a new one.
      if (!abort.signal.aborted && archives.get(file) === archive) archives.delete(file);
      // Without network: what was kept for a saved route.
      const kept = await getTile(`${layer}/${z}/${x}/${y}`);
      if (kept) return { data: kept };
      throw error;
    }
  });
}

let flat: Promise<ArrayBuffer> | undefined;
/** Sea level everywhere, for places without terrain data. */
async function flatTile() {
  flat ??= (async () => {
    const canvas = new OffscreenCanvas(512, 512), context = canvas.getContext('2d')!;
    context.fillStyle = 'rgb(128,0,0)';
    context.fillRect(0, 0, 512, 512);
    return (await canvas.convertToBlob({ type: 'image/png' })).arrayBuffer();
  })();
  return (await flat).slice(0);
}
