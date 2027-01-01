// The training calendar on the service.
import { api } from '../account/api';
import type { Content, Templates, Workout } from './plan';

export const loadPlan = async (from: string, to: string) => (await api<{ workouts: Workout[] }>('GET', `/api/training?from=${from}&to=${to}`)).workouts;
export const loadTemplates = () => api<Templates>('GET', '/api/training/templates');
export const loadWorkout = (id: number) => api<Workout>('GET', `/api/training/workouts/${id}`);
export const addWorkout = (workout: Content & { day: string | null; route_id?: number }) => api<{ id: number }>('POST', '/api/training/workouts', workout);
export const changeWorkout = (id: number, change: Partial<Content> & { version?: number; day?: string; route_id?: number | null }) => api('PATCH', `/api/training/workouts/${id}`, change);
export const copyWorkout = (id: number, to: { days: string[] } | { template: true }) => api<{ ids: number[] }>('POST', `/api/training/workouts/${id}/copy`, to);
export const copyWeek = (from: string, to: string) => api<{ ids: number[] }>('POST', '/api/training/weeks/copy', { from, to });
export const deleteWorkouts = (ids: number[]) => api('DELETE', '/api/training/workouts', { ids });
