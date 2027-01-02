// "Runde finden": asks the service for rounds and holds what it proposed until one is taken or all are dropped.
import { api, ApiError } from '../account/api';
import type { Planner } from './planner.svelte';
import type { Bike, Line, LonLat, Plan } from './types';

export type StopKind = 'cafe' | 'ice' | 'water';
export const STOPS: { value: StopKind; text: string }[] = [{ value: 'cafe', text: 'Café' }, { value: 'ice', text: 'Eis' }, { value: 'water', text: 'Wasser' }];

export interface Round {
  distance_m: number;
  climb_m: number | null;
  steepest_percent: number | null;
  minutes: number;
  surfaces: { asphalt: number; rough: number; gravel: number; unknown: number };
  big_road_m: number;
  bearing: number;
  stop: { kind: StopKind; name: string | null; lon: number; lat: number; opening_hours: string | null; at_m: number; closed_now: boolean } | null;
  passes: string[];
  plan: Plan;
  lines: [string, Line][];
}

export interface Question {
  start: LonLat;
  bike: Bike;
  avoid_big_roads: boolean;
  minutes?: number | null;
  km?: number | null;
  stop?: StopKind | null;
  via?: string[];
  bearing?: number;
  /** The start is only the middle of the map: the round may begin in the village next to it. */
  loose_start?: boolean;
}

export interface Usage { used: number; limit: number; is_standin: boolean }

export class Rounds {
  /** The sheet with the question. */
  asking = $state(false);
  found: Round[] = $state.raw([]);
  index = $state(0);
  /** What the rounds shown were found for. */
  question: Question | null = $state.raw(null);
  busy = $state(false);
  problem: string | null = $state(null);
  usage: Usage | null = $state.raw(null);
  shown: Round | null = $derived(this.found[this.index] ?? null);
  /** What "Mehr Kilometer" asks for: a quarter longer. */
  longerKm = $derived(this.shown ? Math.min(200, Math.round(this.shown.distance_m * 1.25 / 100) / 10) : 0);
  #search: AbortController | null = null;

  open() {
    this.problem = null;
    this.asking = true;
    this.#count();
  }

  async #run(search: (signal: AbortSignal) => Promise<{ question: Question; rounds: Round[] }>) {
    if (this.busy) return;
    this.busy = true;
    this.problem = null;
    const { signal } = (this.#search = new AbortController());
    try {
      const { question, rounds } = await search(signal);
      if (signal.aborted) return;
      // Variants keep the start the rounds really have, also one that was still to be found.
      this.question = { ...question, start: rounds[0].plan.points[0].at, loose_start: false };
      this.found = rounds;
      this.index = 0;
      this.asking = false;
    } catch (error) {
      if (signal.aborted) return;
      if (!(error instanceof ApiError)) throw error;
      this.problem = error.message;
    } finally {
      // A newer search may be running already.
      if (this.#search?.signal === signal) this.busy = false;
    }
  }

  /** Gives up waiting. A wish the AI has read still counts, so the count is asked again. */
  cancel() {
    if (!this.busy) return;
    this.#search?.abort();
    this.busy = false;
    this.#count();
  }

  #count() {
    api<Usage>('GET', '/api/wishes').then((usage) => (this.usage = usage), () => (this.usage = null));
  }

  find(question: Question) {
    return this.#run(async (signal) => ({ question, ...(await api<{ rounds: Round[] }>('POST', '/api/rounds', question, signal)) }));
  }

  wish(text: string, start: LonLat, bike: Bike, avoidBigRoads: boolean, loose: boolean) {
    return this.#run(async (signal) => {
      const answer = await api<{ question: Question; rounds: Round[]; usage: Usage }>('POST', '/api/wishes', { text, start, bike, avoid_big_roads: avoidBigRoads, loose_start: loose }, signal);
      this.usage = answer.usage;
      return answer;
    });
  }

  /** A quarter longer, going out the same way. */
  longer() {
    const { question, shown } = this;
    if (!question || !shown) return;
    return this.find({ ...question, minutes: null, km: this.longerKm, bearing: shown.bearing });
  }

  /** The same size, going out the same way, past a stop. */
  withStop(stop: StopKind) {
    const { question, shown } = this;
    if (!question || !shown) return;
    return this.find({ ...question, stop, bearing: shown.bearing });
  }

  take(planner: Planner) {
    const round = this.shown;
    if (!round) return;
    planner.load(round.plan, round.lines);
    this.drop();
  }

  drop() {
    this.cancel();
    this.found = [];
    this.question = null;
    this.problem = null;
  }
}
