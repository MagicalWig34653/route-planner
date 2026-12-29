// Place search in the browser. What somebody types never leaves the device.
import { dataUrl, type Manifest } from '../data/manifest';
import type { LonLat } from '../planner/types';
import { distance } from '../planner/heights';
import type { Place } from '../rides/meeting';
import { loadSearchFile, search, type SearchFile } from './search.js';
import { serve } from './rpc';

export type Bounds = [west: number, south: number, east: number, north: number];
export interface Hit { name: string; near: string | null; town: string | null; kind: number; lon: number; lat: number }

const REGION_ZOOM = 8, STATION = 7;
/** Searching more than this at once means the map shows half a country; the big places are enough then. */
const MAX_REGIONS = 6;
let manifest: Manifest;
const regions = new Map<string, Promise<SearchFile>>();

/** Loads once; after a failure the next question tries again. */
function once(files: Map<string, Promise<SearchFile>>, name: string) {
  if (!files.has(name)) {
    const file = loadSearchFile(dataUrl(`search/${name}.idx.gz`, manifest.version));
    file.catch(() => files.delete(name));
    files.set(name, file);
  }
  return files.get(name)!;
}
const allPlaces = () => once(regions, 'places');

function regionsIn([west, south, east, north]: Bounds): string[] {
  const n = 2 ** REGION_ZOOM;
  const column = (lon: number) => Math.floor(((lon + 180) / 360) * n);
  const row = (lat: number) => Math.floor(((1 - Math.asinh(Math.tan((lat * Math.PI) / 180)) / Math.PI) / 2) * n);
  const names: string[] = [];
  for (let x = column(west); x <= column(east); x++) for (let y = row(north); y <= row(south); y++) names.push(`${REGION_ZOOM}-${x}-${y}`);
  return names.filter((name) => manifest.search.includes(name));
}

/** Entries of one file ordered by distance. */
function closest(file: SearchFile, [lon, lat]: LonLat, accept: (kind: number) => boolean, limit: number, weigh = (_kind: number) => 0) {
  const squeeze = Math.cos((lat * Math.PI) / 180), found: { entry: number; score: number; km: number }[] = [];
  for (let i = 0; i < file.lon.length; i++) {
    if (!accept(file.kind[i])) continue;
    const km = Math.hypot((file.lon[i] / 1e4 - lon) * squeeze, file.lat[i] / 1e4 - lat) * 111.2, score = km + weigh(file.kind[i]);
    if (found.length === limit && score >= found[limit - 1].score) continue;
    found.push({ entry: i, score, km });
    found.sort((a, b) => a.score - b.score);
    found.length = Math.min(found.length, limit);
  }
  return found.map(({ entry, km }) => ({ name: file.names[nameOf(file, entry)], lon: file.lon[entry] / 1e4, lat: file.lat[entry] / 1e4, km }));
}
function nameOf(file: SearchFile, entry: number) {
  let low = 0, high = file.names.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (file.first[middle] <= entry) low = middle;
    else high = middle - 1;
  }
  return low;
}

const actions = {
  open(data: Manifest) { manifest = data; },

  /** Hits inside the visible map first, then the rest. */
  async find(text: string, bounds: Bounds): Promise<{ here: Hit[]; elsewhere: Hit[] }> {
    const names = regionsIn(bounds), center: LonLat = [(bounds[0] + bounds[2]) / 2, (bounds[1] + bounds[3]) / 2];
    const [all, ...near] = await Promise.all([allPlaces(), ...(names.length > MAX_REGIONS ? [] : names.map((name) => once(regions, name)))]);
    const list: Hit[] = search(all, near, text, center, 60);
    const visible = ({ lon, lat }: Hit) => lon >= bounds[0] && lon <= bounds[2] && lat >= bounds[1] && lat <= bounds[3];
    return { here: list.filter(visible).slice(0, 6), elsewhere: list.filter((hit) => !visible(hit)).slice(0, 4) };
  },

  /** Name of the town, village or suburb a place lies in or next to. */
  async nameAt(at: LonLat): Promise<string | null> {
    // A big town reaches further than a hamlet, so small places must be closer to win.
    const [found] = closest(await allPlaces(), at, (kind) => kind <= 4, 1, (kind) => [0, 0.4, 1, 1.4, 1.6][kind]);
    return found && found.km < 8 ? found.name : null;
  },

  /** Towns, villages and stations beside a way: where one could meet. */
  async placesAlong(course: LonLat[]): Promise<Place[]> {
    const samples = [course[0]];
    for (const place of course) if (distance(samples.at(-1)!, place) > 200) samples.push(place);
    samples.push(course.at(-1)!);
    const names = new Set(samples.flatMap(([lon, lat]) => regionsIn([lon - 0.01, lat - 0.01, lon + 0.01, lat + 0.01])));
    const files = await Promise.all([allPlaces(), ...[...names].map((name) => once(regions, name))]);
    const found = new Map<string, Place>();
    for (const file of files) {
      for (let i = 0; i < file.lon.length; i++) {
        const kind = file.kind[i];
        if (kind > 4 && kind !== STATION) continue;
        const at: LonLat = [file.lon[i] / 1e4, file.lat[i] / 1e4];
        if (!samples.some((sample) => Math.abs(sample[1] - at[1]) < 0.006 && distance(sample, at) < 500)) continue;
        const name = file.names[nameOf(file, i)];
        found.set(`${kind === STATION}/${name}`, { name, kind: kind === STATION ? 'station' : 'town', at });
      }
    }
    return [...found.values()];
  },

  async stationsNear(at: LonLat): Promise<{ name: string; at: LonLat }[]> {
    const around: Bounds = [at[0] - 0.35, at[1] - 0.22, at[0] + 0.35, at[1] + 0.22];
    const files = await Promise.all(regionsIn(around).map((name) => once(regions, name)));
    return files.flatMap((file) => closest(file, at, (kind) => kind === STATION, 2)).sort((a, b) => a.km - b.km).slice(0, 2).map(({ name, lon, lat }) => ({ name, at: [lon, lat] }));
  },
};
export type SearchActions = typeof actions;
serve(actions);
