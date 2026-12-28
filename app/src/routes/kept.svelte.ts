// Routes kept in the account: what a list needs, and the tie between the plan on the map and its saved copy.
import { api, ApiError } from '../account/api';
import { toBase64, toBytes } from './bytes';
import type { Planner } from '../planner/planner.svelte';
import type { Bike, Line, LonLat, Original, Plan } from '../planner/types';
import { drawPicture } from './picture';

export interface Folder { id: number; name: string }
export interface Route {
  id: number; folder_id: number | null; name: string; bike: Bike; is_loop: boolean; length_m: number; climb_m: number | null;
  minutes: number | null; places: string[]; outline: LonLat[]; version: number; picture: number | null; updated_at: string;
}
export interface Shelf { routes: Route[]; folders: Folder[] }
type Lines = [string, Line][];
type SentPlan = Omit<Plan, 'original'> & { original?: Omit<Original, 'bytes'> & { bytes: string } };

export const loadShelf = () => api<Shelf>('GET', '/api/routes');

/** The saved copy a plan belongs to. */
interface Copy { id: number; version: number; folder_id: number | null; state: string; points: string[] }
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

const tie = (plan: Plan, copy: Pick<Copy, 'id' | 'version' | 'folder_id'>) => remember({ ...copy, state: stateOf(plan), points: plan.points.map(({ id }) => id) });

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
  tie(plan, { id, version, folder_id: copy ? copy.folder_id : folder! });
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

/** Gets a route for the map. The plan that is there now can be brought back with undo. */
export async function openRoute(id: number) {
  const { plan, lines, version, folder_id } = await api<{ plan: SentPlan; lines: Lines; version: number; folder_id: number | null }>('GET', `/api/routes/${id}`);
  const { original, ...rest } = plan;
  const opened: Plan = original ? { ...rest, original: { ...original, bytes: toBytes(original.bytes) } } : rest;
  tie(opened, { id, version, folder_id });
  handOver.open = { plan: opened, lines };
}
