// Routes kept in the account: what a list needs, and the tie between the plan on the map and its saved copy.
import { api, ApiError } from '../account/api';
import { toBase64, toBytes } from './bytes';
import type { Planner } from '../planner/planner.svelte';
import type { Bike, Line, LonLat, Original, Plan } from '../planner/types';
import { drawPicture } from './picture';
import { keep } from '../offline/keep';
import { allItems, removeItems } from '../offline/store';

export interface Folder { id: number; name: string }
export interface Route {
  id: number; folder_id: number | null; name: string; bike: Bike; is_loop: boolean; length_m: number; climb_m: number | null;
  minutes: number | null; places: string[]; outline: LonLat[]; version: number; picture: number | null; updated_at: string;
  /** Somebody else's route one plans along with, and who plans along with an own one. */
  shared_by: string | null; shared_with: string[];
}
/** offline: only what is kept on this device. kept: numbers of the routes that open without network. */
export interface Shelf { routes: Route[]; folders: Folder[]; offline?: boolean; kept: number[] }
type Lines = [string, Line][];
type SentPlan = Omit<Plan, 'original'> & { original?: Omit<Original, 'bytes'> & { bytes: string } };
/** One route as the service hands it out. */
export type Full = Route & { plan: SentPlan; lines: Lines };

const isOffline = (error: unknown) => error instanceof ApiError && error.code === 'offline';
const PREFIX = 'route:';
const keptRoutes = async () => (await allItems()).filter(({ key }) => key.startsWith(PREFIX)).map(({ data }) => data as Full);

const coordinates = ({ plan, lines }: Full): LonLat[] => {
  const byLeg = new Map(lines);
  return plan.legs.flatMap(({ id }) => byLeg.get(id)?.coordinates.map(([lon, lat]): LonLat => [lon, lat]) ?? []);
};
/** So that it opens without network, with the map along the way. In the background: nobody waits for it. */
const keepRoute = (full: Full) => void keep(`${PREFIX}${full.id}`, full, coordinates(full));
const fetchRoute = (id: number) => api<Full>('GET', `/api/routes/${id}`);

export async function loadShelf(): Promise<Shelf> {
  let shelf: Shelf;
  try {
    shelf = await api<Shelf>('GET', '/api/routes');
  } catch (error) {
    if (!isOffline(error)) throw error;
    const routes = (await keptRoutes()).sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    // With nothing on this device there is nothing to show but that it did not work, and a way to try again.
    if (!routes.length) throw error;
    return { routes, folders: [], offline: true, kept: routes.map(({ id }) => id) };
  }
  // What is kept follows the account: gone routes are forgotten, changed ones fetched again.
  const kept = await keptRoutes(), current = new Map(shelf.routes.map((route) => [route.id, route]));
  await removeItems((key) => key.startsWith(PREFIX) && !current.has(Number(key.slice(PREFIX.length)))).catch(() => {});
  for (const { id, version } of kept) {
    if (current.has(id) && current.get(id)!.version !== version) void fetchRoute(id).then(keepRoute).catch(() => {});
  }
  shelf.kept = kept.map(({ id }) => id);
  return shelf;
}

/** The saved copy a plan belongs to. base: for a route planned together, what the service had last. */
export interface Copy { id: number; version: number; folder_id: number | null; state: string; points: string[]; shared?: boolean; base?: Plan }
const KEY = 'saved-route';

function remembered(): Copy | null {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? 'null');
  } catch {
    return null;
  }
}
const known = $state<{ copy: Copy | null }>({ copy: remembered() });
function remember(copy: Copy | null) {
  known.copy = copy;
  try {
    if (copy) localStorage.setItem(KEY, JSON.stringify(copy));
    else localStorage.removeItem(KEY);
  } catch { /* no storage: after closing the page the next save makes a new route */ }
}

const stateOf = ({ name, bike, avoidBigRoads, closed, points, legs }: Plan) => JSON.stringify([name, bike, avoidBigRoads, closed, points, legs]);
/** Points keep their number however they are moved. A plan without any of them is another route and never replaces the copy. */
export const copyOf = (plan: Plan) => (known.copy && plan.points.some(({ id }) => known.copy!.points.includes(id)) ? known.copy : null);
export const isSaved = (plan: Plan) => copyOf(plan)?.state === stateOf(plan);

export const tie = (plan: Plan, { id, version, folder_id, shared }: Pick<Copy, 'id' | 'version' | 'folder_id' | 'shared'>) => {
  const { original: _, ...base } = plan;
  remember({ id, version, folder_id, shared, state: stateOf(plan), points: plan.points.map(({ id }) => id), ...(shared && { base }) });
};
/** The route on the map is now planned together, or not any more. */
export function setShared(shared: boolean, plan: Plan) {
  const copy = known.copy;
  if (!copy) return;
  const { original: _, ...base } = plan;
  remember({ ...copy, shared, base: shared ? base : undefined });
}

/** Saves the plan as it is now: into its copy, or as a new route in a folder. */
export async function save(planner: Planner, folder?: number | null) {
  const { plan, lines, profile, route } = planner, copy = folder === undefined ? copyOf(plan) : null;
  const { original, ...rest } = plan;
  const sent: SentPlan = original ? { ...rest, original: { ...original, bytes: toBase64(original.bytes) } } : rest;
  const body = {
    plan: sent, lines: plan.legs.map(({ id }): [string, Line] => [id, lines.get(id)!]),
    climb_m: profile?.route === route ? Math.round(profile.metres) : null,
    places: [...new Set(plan.points.map(({ at }) => planner.nameOf(at)?.slice(0, 60)).filter((name) => name !== undefined))].slice(0, 30),
  };
  const { id, version } = copy
    ? await api<{ id: number; version: number }>('PUT', `/api/routes/${copy.id}`, { ...body, version: copy.version })
    : await api<{ id: number; version: number }>('POST', '/api/routes', { ...body, folder_id: folder });
  tie(plan, { id, version, folder_id: copy ? copy.folder_id : folder!, shared: copy?.shared });
  void fetchRoute(id).then(keepRoute).catch(() => {});
  // The picture is a nicety: without it lists show the bare line.
  void drawPicture(route.coordinates).then((picture) => picture && fetch(`/api/routes/${id}/picture`, { method: 'PUT', headers: { 'content-type': 'image/jpeg' }, body: picture })).catch(() => {});
}

/** Whether saving failed because another device was faster, or because the copy is gone. */
export const isBehind = (error: unknown) => error instanceof ApiError && error.code === 'changed_elsewhere';
export const isGone = (error: unknown) => error instanceof ApiError && error.status === 404;
export const forgetCopy = () => remember(null);

/** Another name for a route, also for the one on the map. */
export async function renameRoute(id: number, name: string) {
  const { version } = await api<{ version: number }>('PATCH', `/api/routes/${id}`, { name });
  if (known.copy?.id === id) handOver.renamed = { version, name };
}
/** Called with the plan on the map after its copy got another name. */
export function followName(planner: Planner, { version, name }: { version: number; name: string }) {
  const copy = known.copy, wasSaved = isSaved(planner.plan);
  if (!copy || !copyOf(planner.plan)) return;
  if (planner.plan.name !== name) planner.rename(name);
  remember({ ...copy, version, state: wasSaved ? stateOf(planner.plan) : copy.state });
}

/** What pages leave for the planner, which may still be loading. */
class HandOver {
  // Raw: plans go to workers and into the browser's storage, which take plain objects only.
  open: { plan: Plan; lines: Lines } | 'nothing' | null = $state.raw(null);
  renamed: { version: number; name: string } | null = $state.raw(null);
}
export const handOver = new HandOver();

/** The plan of a route as the app works with it. */
export function planOf({ plan }: Pick<Full, 'plan'>): Plan {
  const { original, ...rest } = plan;
  return original ? { ...rest, original: { ...original, bytes: toBytes(original.bytes) } } : rest;
}

/** Gets a route for the map. The plan that is there now can be brought back with undo. */
export async function openRoute(id: number) {
  let full: Full;
  try {
    full = await fetchRoute(id);
    keepRoute(full);
  } catch (error) {
    const kept = isOffline(error) && (await keptRoutes()).find((route) => route.id === id);
    if (!kept) throw error;
    full = kept;
  }
  const opened = planOf(full);
  tie(opened, { id, version: full.version, folder_id: full.folder_id, shared: !!full.shared_by || full.shared_with.length > 0 });
  handOver.open = { plan: opened, lines: full.lines };
}
