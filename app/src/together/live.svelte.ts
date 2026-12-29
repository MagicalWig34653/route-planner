// Keeps the route on the map the same on every device that plans along: own changes are saved by themselves,
// newer ones from the others are merged in.
import { api, ApiError } from '../account/api';
import { session } from '../account/session.svelte';
import { removeItems } from '../offline/store';
import type { Planner } from '../planner/planner.svelte';
import type { LonLat, Plan } from '../planner/types';
import { copyOf, isBehind, isSaved, planOf, save, setShared, tie, type Full } from '../routes/kept.svelte';
import { mergePlans } from './merge';

const EVERY_MS = 2000;
export interface Other { name: string; at: LonLat | null }

/** Where the newest change of this device is, for the others to see. */
function changedAt(base: Plan | undefined, plan: Plan): LonLat | null {
  const before = new Map(base?.points.map(({ id, at }) => [id, at.join()]));
  return plan.points.findLast(({ id, at }) => before.get(id) !== at.join())?.at ?? null;
}

export class Together {
  others: Other[] = $state.raw([]);
  /** The owner ended planning together. */
  ended = $state(false);
  #planner: Planner;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #at: LonLat | null = null;
  #stopped = false;

  constructor(planner: Planner) {
    this.#planner = planner;
  }

  start() {
    this.#stopped = false;
    void this.#turn();
  }
  stop() {
    this.#stopped = true;
    clearTimeout(this.#timer);
  }

  async #turn() {
    try {
      await this.#sync();
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) {
        const id = copyOf(this.#planner.plan)?.id;
        setShared(false, this.#planner.plan);
        // What is no longer shared with this person does not stay on their device either.
        if (id) void removeItems((key) => key === `route:${id}`);
        this.others = [];
        this.ended = true;
      }
      // Anything else (no network, a change that was faster) is tried again with the next turn.
      else if (!isBehind(error) && !(error instanceof ApiError)) console.warn(error);
    }
    if (!this.#stopped) this.#timer = setTimeout(() => this.#turn(), EVERY_MS);
  }

  async #sync() {
    const planner = this.#planner, copy = planner.restored ? copyOf(planner.plan) : null;
    if (!session.me || !copy?.shared || document.visibilityState === 'hidden') {
      if (!copy?.shared) this.others = [];
      return;
    }
    this.ended = false;
    const answer = await api<{ version: number; others: Other[]; route: Full | null }>('POST', `/api/routes/${copy.id}/live`, { since: copy.version, at: this.#at });
    this.others = answer.others;
    // The map may show another route by now.
    if (copyOf(planner.plan)?.id !== copy.id) return;
    if (answer.route && answer.route.version > copyOf(planner.plan)!.version) {
      const theirs = planOf(answer.route), mine = planner.plan;
      const next = isSaved(mine) ? theirs : mergePlans($state.snapshot(copy.base ?? theirs) as Plan, mine, theirs);
      tie(theirs, { id: copy.id, version: answer.route.version, folder_id: copy.folder_id, shared: true });
      planner.receive(next, answer.route.lines);
    }
    if (!isSaved(planner.plan) && planner.finished) {
      this.#at = changedAt(copyOf(planner.plan)?.base, planner.plan) ?? this.#at;
      await save(planner);
    }
  }
}
