// The planner: current plan, undo, and the workers that find ways, heights and names.
import type { Manifest } from '../data/manifest';
import { connect, type Remote } from '../workers/rpc';
import type { RouterActions } from '../workers/router.worker';
import type { SearchActions } from '../workers/search.worker';
import { terrain } from '../map/tiles';
import { exportGpx, readGpx } from './gpx';
import { addPoint, closeLoop, drawLeg, emptyPlan, HeldLeg, holdLeg, legEnds, movePoint, removePoint, reverseLeg, reversePlan, setAvoidBigRoads, setBike, splitLeg, straight } from './plan';
import { bigRoads, joinRoute, minutes, placeAt, surfaceShares, type Route, type RouteSpot } from './route';
import { restore, store } from './storage';
import type { Bike, Change, Leg, Line, LonLat, Plan } from './types';

/** Why a leg has no way. The words for the reader are in messages.ts. */
export type Trouble = 'offline' | 'no-way' | 'no-route' | 'too-long' | 'failed';
export type Selection =
  | { what: 'point'; id: string }
  | { what: 'leg'; id: string; spot: RouteSpot }
  | { what: 'place'; name: string; at: LonLat };
export interface Exit { kind: 'start' | 'station'; name: string; metres: number; line: Line }

const MAX_UNDO = 100;
/** A search for a leg nobody wants any more may finish on its own within this time. */
const PATIENCE_MS = 1500;

function troubleFrom(message: string): Trouble {
  if (/not mapped|datafile .* not found/.test(message)) return 'no-way';
  if (/timed out/.test(message)) return 'too-long';
  if (/no track|no route/.test(message)) return 'no-route';
  if (/road data|fetch|network|load failed|I\/O/i.test(message)) return 'offline';
  return 'failed';
}

export class Planner {
  plan: Plan = $state.raw(emptyPlan());
  #past: Plan[] = $state.raw([]);
  #future: Plan[] = $state.raw([]);
  lines: ReadonlyMap<string, Line> = $state.raw(new Map());
  troubles: ReadonlyMap<string, Trouble> = $state.raw(new Map());
  selection: Selection | null = $state.raw(null);
  /** The leg that kept a change from happening. */
  blockedBy: string | null = $state(null);
  /** New points are joined by straight lines instead of ways. */
  drawing = $state(false);
  /** Climbing and heights of the last finished route, `length` metres long. */
  profile: { metres: number; heights: Float32Array; step: number; route: Route } | null = $state.raw(null);
  /** The route whose heights are known, or known to be missing. */
  settled: Route | null = $state.raw(null);
  /** Metres from the start the reader points at in the height profile. */
  marked: number | null = $state(null);
  exits: Exit[] | 'searching' | null = $state.raw(null);
  #names: ReadonlyMap<string, string> = $state.raw(new Map());
  /** Nothing may be stored or drawn before the last plan is back. */
  restored = $state(false);

  canUndo = $derived(this.#past.length > 0);
  canRedo = $derived(this.#future.length > 0);
  route = $derived(joinRoute(this.plan, this.lines));
  shares = $derived(surfaceShares(this.route));
  /** Metres that already have a way. */
  length = $derived(this.shares.asphalt + this.shares.rough + this.shares.gravel + this.shares.unknown);
  bigRoads = $derived(bigRoads(this.route));
  /** Everything on the screen belongs to the route as it is now. */
  finished = $derived(this.route.complete && this.settled === this.route);
  minutes = $derived(this.profile ? minutes(this.shares, this.profile.metres, this.plan.bike) : null);

  #routerWorker!: Worker;
  #router!: Remote<RouterActions>;
  #manifest: Manifest;
  search: Remote<SearchActions>;
  #running: { leg: string; stop: (reason: Error) => void } | null = null;
  #patience: ReturnType<typeof setTimeout> | undefined;
  #exitsFor = 0;

  constructor(manifest: Manifest) {
    this.#manifest = manifest;
    this.#startRouter();
    this.search = connect<SearchActions>(new Worker(new URL('../workers/search.worker.ts', import.meta.url), { type: 'module' }));
    void this.search.open(manifest);
    void restore().then((saved) => {
      if (saved && !this.plan.points.length) {
        this.plan = saved.plan;
        this.lines = new Map(saved.lines);
      }
      this.restored = true;
      this.#follow();
    });
  }

  #startRouter() {
    this.#routerWorker = new Worker(new URL('../workers/router.worker.ts', import.meta.url), { type: 'module' });
    this.#router = connect<RouterActions>(this.#routerWorker);
    void this.#router.open($state.snapshot(this.#manifest) as Manifest);
  }

  /** Loads the roads around a place before they are needed. */
  prefetch(points: LonLat[]) {
    this.#router.prefetch(points.flat()).catch(() => {}); // only a head start, the real request reports problems
  }

  /** Town or village at a point, once it is known. */
  nameOf = (at: LonLat) => this.#names.get(at.join());

  // ---- changes, each one step of undo ----

  #apply(make: () => Plan | Change): boolean {
    let made: Plan | Change;
    this.blockedBy = null;
    try {
      made = make();
    } catch (error) {
      if (!(error instanceof HeldLeg)) throw error;
      this.blockedBy = this.plan.legs[error.leg].id;
      return false;
    }
    const { plan, lines } = 'plan' in made ? made : { plan: made, lines: [] };
    if (plan === this.plan) return true;
    this.#past = [...this.#past, this.plan].slice(-MAX_UNDO);
    this.#future = [];
    if (lines.length) this.lines = new Map([...this.lines, ...lines]);
    this.#show(plan);
    return true;
  }

  #show(plan: Plan) {
    this.plan = plan;
    this.marked = null;
    this.exits = null;
    this.#exitsFor++;
    const chosen = this.selection;
    if (chosen && chosen.what !== 'place' && !(chosen.what === 'point' ? plan.points : plan.legs).some(({ id }) => id === chosen.id)) this.selection = null;
    this.#follow();
  }

  undo() {
    const plan = this.#past.at(-1);
    if (!plan) return;
    this.#past = this.#past.slice(0, -1);
    this.#future = [...this.#future, this.plan];
    this.blockedBy = null;
    this.#show(plan);
  }

  redo() {
    const plan = this.#future.at(-1);
    if (!plan) return;
    this.#future = this.#future.slice(0, -1);
    this.#past = [...this.#past, this.plan];
    this.#show(plan);
  }

  add(at: LonLat, name?: string) {
    if (name) this.#names = new Map(this.#names).set(at.join(), name);
    return this.#apply(() => addPoint(this.plan, at, { drawn: this.drawing }));
  }
  move(id: string, at: LonLat) {
    return this.#apply(() => movePoint(this.plan, this.#point(id), at));
  }
  remove(id: string) { this.#apply(() => removePoint(this.plan, this.#point(id))); }
  insert({ leg, after, at }: RouteSpot) {
    this.#apply(() => splitLeg(this.plan, this.lines, leg, { after, at }));
    this.selection = { what: 'point', id: this.plan.points[leg + 1].id };
  }
  close(closed: boolean) { this.#apply(() => closeLoop(this.plan, closed)); }
  turnAround() { this.#apply(() => reversePlan(this.plan, this.lines)); }
  turnLeg(id: string) { this.#apply(() => reverseLeg(this.plan, this.lines, this.#leg(id))); }
  hold(id: string, held: boolean) { this.#apply(() => holdLeg(this.plan, this.#leg(id), held)); }
  straighten(id: string, drawn: boolean) { this.#apply(() => drawLeg(this.plan, this.#leg(id), drawn)); }
  setBike(bike: Bike) { this.#apply(() => setBike(this.plan, bike)); }
  setAvoidBigRoads(avoid: boolean) { this.#apply(() => setAvoidBigRoads(this.plan, avoid)); }
  clear() { this.#apply(() => emptyPlan(this.plan.bike, this.plan.avoidBigRoads)); }
  /** Opens a GPX file. Throws NoTrack when there is nothing to ride. */
  open(bytes: Uint8Array<ArrayBuffer>, fileName: string) {
    const { plan, lines } = readGpx(bytes, fileName);
    this.#apply(() => ({ plan: { ...plan, bike: this.plan.bike, avoidBigRoads: this.plan.avoidBigRoads }, lines }));
  }
  rename(name: string) {
    this.plan = { ...this.plan, name };
    this.#save();
  }
  export(options: { hideEnds: boolean }) { return exportGpx(this.plan, this.lines, options); }

  #point = (id: string) => this.plan.points.findIndex((point) => point.id === id);
  #leg = (id: string) => this.plan.legs.findIndex((leg) => leg.id === id);

  // ---- what follows from a change ----

  #follow() {
    this.#save();
    this.#measured = null;
    this.troubles = new Map([...this.troubles].filter(([id]) => this.plan.legs.some((leg) => leg.id === id)));
    this.#dropStaleSearch();
    void this.#findWays();
    void this.#namePoints();
    void this.#measure();
  }

  #missing = (): Leg | undefined => this.plan.legs.find((leg) => !this.lines.has(leg.id) && !this.troubles.has(leg.id));

  async #findWays() {
    if (this.#running) return;
    for (let leg = this.#missing(); leg; leg = this.#missing()) {
      const [from, to] = legEnds(this.plan, this.plan.legs.indexOf(leg)), { bike, avoidBigRoads } = this.plan;
      if (leg.kind === 'drawn') {
        this.#keep(leg.id, straight([...from.at, null], [...to.at, null]));
        continue;
      }
      try {
        const stopped = new Promise<never>((_, reject) => (this.#running = { leg: leg.id, stop: reject }));
        this.#keep(leg.id, await Promise.race([this.#router.leg(from.at, to.at, bike, avoidBigRoads), stopped]));
      } catch (error) {
        if (this.#leg(leg.id) >= 0) this.troubles = new Map(this.troubles).set(leg.id, troubleFrom((error as Error).message));
      } finally {
        this.#running = null;
        clearTimeout(this.#patience);
        this.#patience = undefined;
      }
    }
    void this.#measure();
  }

  #keep(id: string, line: Line) {
    const alive = new Set([this.plan, ...this.#past, ...this.#future].flatMap((plan) => plan.legs.map((leg) => leg.id)));
    this.lines = new Map([...this.lines, [id, line] as const].filter(([leg]) => alive.has(leg)));
    this.#save();
  }

  /** The search itself cannot be interrupted, so a long one that nobody needs is ended with its worker. */
  #dropStaleSearch() {
    const running = this.#running;
    if (!running || this.#leg(running.leg) >= 0 || this.#patience) return;
    this.#patience = setTimeout(() => {
      this.#patience = undefined;
      if (this.#running !== running || this.#leg(running.leg) >= 0) return;
      this.#routerWorker.terminate();
      this.#startRouter();
      running.stop(new Error('nobody needs this any more'));
    }, PATIENCE_MS);
  }

  tryAgain() {
    this.troubles = new Map();
    void this.#findWays();
  }

  #measured: unknown = null;
  /** Heights belong to the finished route; the old ones stay visible until the new ones are there. */
  async #measure() {
    const { route } = this;
    if (!this.plan.legs.length) this.profile = null;
    if (!this.plan.legs.length || !route.complete || this.#measured === route) return;
    this.#measured = route;
    const profile = await terrain.profile(route.coordinates).catch(() => null);
    if (this.route === route) {
      this.profile = profile && { ...profile, route };
      this.settled = route;
    }
  }

  async #namePoints() {
    for (const { at } of this.plan.points) {
      const name = this.#names.has(at.join()) ? null : await this.search.nameAt(at).catch(() => null);
      if (name) this.#names = new Map(this.#names).set(at.join(), name);
    }
  }

  /** Ways out at the marked place: back to the start and to the nearest station. */
  async findExits(metres: number) {
    const ticket = ++this.#exitsFor, here = placeAt(this.route, metres), at: LonLat = [here[0], here[1]], { bike, avoidBigRoads } = this.plan;
    this.exits = 'searching';
    const way = async (kind: Exit['kind'], name: string, to: LonLat): Promise<Exit | null> => {
      try {
        const line = await this.#router.leg(at, to, bike, avoidBigRoads);
        return { kind, name, line, metres: joinRoute({ ...this.plan, closed: false, points: [{ id: 'a', at }, { id: 'b', at: to }], legs: [{ id: 'way', kind: 'routed', held: false }] }, new Map([['way', line]])).length };
      } catch {
        return null;
      }
    };
    const stations = await this.search.stationsNear(at).catch(() => []);
    const found = await Promise.all([way('start', '', this.plan.points[0].at), ...stations.map((station) => way('station', station.name, station.at))]);
    if (ticket !== this.#exitsFor) return;
    const [start, ...others] = found, station = others.filter((exit) => exit !== null).sort((a, b) => a.metres - b.metres)[0];
    this.exits = [start, station].filter((exit) => exit != null);
  }

  #saving: ReturnType<typeof setTimeout> | undefined;
  #save() {
    if (!this.restored) return;
    clearTimeout(this.#saving);
    this.#saving = setTimeout(() => this.saveNow(), 300);
  }
  saveNow() {
    clearTimeout(this.#saving);
    if (this.restored) void store({ plan: this.plan, lines: this.plan.legs.flatMap(({ id }): [string, Line][] => (this.lines.has(id) ? [[id, this.lines.get(id)!]] : [])) });
  }
}
