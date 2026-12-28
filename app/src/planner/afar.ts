// Long legs take a phone many seconds. For people with an account the service searches them.
import { api } from '../account/api';
import { session } from '../account/session.svelte';
import { distance } from './heights';
import type { Bike, Line, LonLat } from './types';

/** Finds a leg somewhere else than in this browser; null when that is not possible. */
export type Afar = (from: LonLat, to: LonLat, bike: Bike, avoidBigRoads: boolean, signal: AbortSignal) => Promise<Line | null>;

/** Straight. About 50 km of road, from there on a phone needs more than a second or two. */
const LONG_M = 35_000;
const PATIENCE_MS = 30_000;

export const askService: Afar = async (from, to, bike, avoidBigRoads, signal) => {
  if (!session.me || distance(from, to) < LONG_M) return null;
  // Whatever goes wrong there, the browser can still do it.
  return api<Line>('POST', '/api/legs', { from, to, bike, avoidBigRoads }, AbortSignal.any([signal, AbortSignal.timeout(PATIENCE_MS)])).catch(() => null);
};
