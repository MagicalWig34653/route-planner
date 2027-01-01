// The training calendar on the service.
import { api, ApiError } from '../account/api';
import { newId } from '../planner/plan';
import type { Content, Templates, Workout } from './plan';

const unsure = (error: unknown): error is ApiError => error instanceof ApiError && (error.code === 'offline' || error.status >= 500);

/** An answer that does not arrive leaves open whether the service did it. */
async function write<Answer = { done: true }>(...request: Parameters<typeof api>): Promise<Answer> {
  try {
    return await api<Answer>(...request);
  } catch (error) {
    throw unsure(error) ? new ApiError('Keine Antwort vom Server. Vielleicht hat es trotzdem geklappt. Prüfe dein Internet und versuche es noch einmal. Doppelt wird dabei nichts.', error.code, error.status) : error;
  }
}

const open = new Map<string, string>();
/** Adds something once, also when it is asked for again because the answer got lost. mark: names the request, if the caller keeps it. */
async function add<Answer>(path: string, body: object, mark?: string) {
  const same = path + JSON.stringify(body), request = mark ?? open.get(same) ?? newId();
  try {
    const answer = await write<Answer>('POST', path, { ...body, request });
    open.delete(same);
    return answer;
  } catch (error) {
    if (unsure(error)) {
      open.set(same, request);
      // Much later the same is meant as another one.
      setTimeout(() => open.delete(same), 600_000);
    } else open.delete(same);
    throw error;
  }
}

export const loadPlan = async (from: string, to: string) => (await api<{ workouts: Workout[] }>('GET', `/api/training?from=${from}&to=${to}`)).workouts;
export const loadTemplates = () => api<Templates>('GET', '/api/training/templates');
export async function loadWorkout(id: number) {
  try {
    return await api<Workout>('GET', `/api/training/workouts/${id}`);
  } catch (error) {
    throw error instanceof ApiError && error.status === 404 ? new ApiError('Dieses Training gibt es nicht mehr. Vielleicht wurde es auf einem anderen Gerät gelöscht.', error.code, 404) : error;
  }
}
/** again: this request had added it before, as it was then. */
export const addWorkout = (workout: Content & { day: string | null; route_id?: number }, mark?: string) => add<{ id: number; again: boolean }>('/api/training/workouts', workout, mark);
export const changeWorkout = (id: number, change: Partial<Content> & { version?: number; day?: string; route_id?: number | null }) => write('PATCH', `/api/training/workouts/${id}`, change);
export const copyWorkout = (id: number, to: { days: string[] } | { template: true }) => add<{ ids: number[] }>(`/api/training/workouts/${id}/copy`, to);
export const copyWeek = (from: string, to: string) => add<{ ids: number[] }>('/api/training/weeks/copy', { from, to });
export const deleteWorkouts = (ids: number[]) => write('DELETE', '/api/training/workouts', { ids });
