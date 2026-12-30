// Puts a route or a ride and the map along it onto the device.
import { PMTiles } from 'pmtiles';
import { dataUrl, loadManifest, type Manifest } from '../data/manifest';
import { fileOf } from '../map/files';
import type { LonLat } from '../planner/types';
import { corridorTiles, type Tile } from './corridor';
import { era, getItem, getTile, putItem, putTile } from './store';

const AT_ONCE = 6;
/** How often a tile is asked for: on the way, single requests fail. */
const TRIES = 3;

const fileFor = ({ layer, z, x, y }: Tile, blocks: ReadonlySet<string>) => (layer === 'terrain' ? 'terrain/terrain.pmtiles' : fileOf(layer, z, x, y, blocks));

async function fetchTiles(wanted: Tile[], manifest: Manifest) {
  const blocks = new Set(manifest.blocks), archives = new Map<string, PMTiles>(), kept: string[] = [];
  const queue = wanted.values();
  async function ask(file: string, { z, x, y }: Tile) {
    for (let left = TRIES; ; ) {
      if (!archives.has(file)) archives.set(file, new PMTiles(dataUrl(file, manifest.version)));
      const archive = archives.get(file)!;
      try {
        return await archive.getZxy(z, x, y);
      } catch (error) {
        // An archive remembers that its first request failed, so the next try needs a new one.
        if (archives.get(file) === archive) archives.delete(file);
        if (!--left) throw error;
      }
    }
  }
  await Promise.all(Array.from({ length: AT_ONCE }, async () => {
    for (const tile of queue) {
      const file = fileFor(tile, blocks);
      if (!file) continue;
      const key = `${tile.layer}/${tile.z}/${tile.x}/${tile.y}`;
      if (!(await getTile(key))) {
        const found = await ask(file, tile);
        // Where there is nothing, an empty tile says so without network too.
        if (found || tile.layer !== 'terrain') await putTile(key, found?.data ?? new ArrayBuffer(0));
      }
      kept.push(key);
    }
  }));
  return kept;
}

let queue: Promise<unknown> = Promise.resolve();

/** One after the other, so that two saves do not fetch the same map. `course` are the places of the way. */
export function keep(key: string, data: unknown, course: LonLat[]): Promise<boolean> {
  const asked = era();
  const work = queue.then(async () => {
    if (era() !== asked) return false;
    const before = await getItem(key);
    // First the thing itself: its figures are worth having even if the map does not arrive.
    await putItem({ key, data, tiles: before?.tiles ?? [] });
    const tiles = await fetchTiles(corridorTiles(course), await loadManifest());
    // Left or signed out while the map was on its way: then it stays gone.
    if (era() !== asked || !(await getItem(key))) return false;
    await putItem({ key, data, tiles });
    void navigator.storage?.persist?.();
    return true;
  }).catch((error) => {
    console.warn('not kept for later without network', error);
    return false;
  });
  queue = work;
  return work;
}
