// The planner: current plan, undo, and the workers that find ways, heights and names.
import type { Manifest } from '../data/manifest';
import { connect, stop, type Remote } from '../workers/rpc';
import type { RouterActions } from '../workers/router.worker';
import type { SearchActions } from '../workers/search.worker';
import { terrain } from '../map/tiles';
import type { Afar } from './afar';
import { exportGpx, readGpx } from './gpx';
import { length } from './heights';
import { addPoint, closeLoop, drawLeg, emptyPlan, HeldLeg, holdLeg, legEnds, movePoint, removePoint, reverseLeg, reversePlan, setAvoidBigRoads, setBike, splitLeg, straight } from './plan';
import { bigRoads, joinRoute, minutes, nearestSpot, placeAt, surfaceShares, type Route } from './route';
import { restore, store } from './storage';
import type { Bike, Change, Leg, Line, LonLat, Plan } from './types';

/** Why a leg has no way. The words for the reader are in messages.ts. */
export type Trouble = 'offline' | 'no-way' | 'no-route' | 'too-long' | 'failed';
export type Selection =
  | { what: 'point'; id: string }
  | { what: 'leg'; id: string; /** where it was tapped */ at: LonLat }
  | { what: 'place'; name: string; at: LonLat };
export interface Exit { kind: 'start' | 'station'; name: string; metres: number; line: Line }

/** Maps can be turned past the date line, places cannot. */
const wrap = ([lon, lat]: LonLat): LonLat => (Math.abs(lon) < 180 ? [lon, lat] : [((((lon + 180) % 360) + 360) % 360) - 180, lat]);

const MAX_UNDO = 100;
/** A search for a leg nobody wants any more may finish on its own within this time. */
const PATIENCE_MS = 1500;

function troubleFrom(message: string): Trouble {
  if (/not mapped|datafile .* not found/.test(message)) return 'no-way';
  if (/timed out/.test(message)) return 'too-long';
  if (/no track|no route/.test(message)) return 'no-route';
  if (/road data|fetch|network|load|I\/O/i.test(message)) return 'offline';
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
  // A new name alone leaves points and legs, and with them the route and its figures, as they are.
  #points = $derived(this.plan.points);
  #legs = $derived(this.plan.legs);
  route = $derived(joinRoute({ points: this.#points, legs: this.#legs }, this.lines));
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
  #afar: Afar;
  #running: { leg: string; given: AbortController } | null = null;
  #patience: ReturnType<typeof setTimeout> | undefined;
  #exitsFor = 0;

  constructor(manifest: Manifest, afar: Afar = async () => null) {
    this.#manifest = manifest;
    this.#afar = afar;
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
      if (saved) this.#unsaved = false;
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
    this.blockedBy = null;
    this.unmark();
    const chosen = this.selection;
    if (chosen && chosen.what !== 'place' && !(chosen.what === 'point' ? plan.points : plan.legs).some(({ id }) => id === chosen.id)) this.selection = null;
    this.#follow();
  }

  undo() {
    const plan = this.#past.at(-1);
    if (!plan) return;
    this.#past = this.#past.slice(0, -1);
    this.#future = [...this.#future, this.plan];
    this.#show(this.#named(plan));
  }

  redo() {
    const plan = this.#future.at(-1);
    if (!plan) return;
    this.#future = this.#future.slice(0, -1);
    this.#past = [...this.#past, this.plan];
    this.#show(this.#named(plan));
  }

  /** Naming is no step of its own, so stepping through the same route keeps the name. */
  #named = (plan: Plan): Plan => (this.plan.name && this.plan.points.length && plan.original === this.plan.original ? { ...plan, name: this.plan.name } : plan);

  add(at: LonLat, name?: string) {
    if (name) this.#names = new Map(this.#names).set(at.join(), name);
    return this.#apply(() => addPoint(this.plan, wrap(at), { drawn: this.drawing }));
  }
  move(id: string, at: LonLat) {
    return this.#apply(() => movePoint(this.plan, this.#point(id), wrap(at)));
  }
  remove(id: string) { this.#apply(() => removePoint(this.plan, this.#point(id))); }
  /** Puts a point on the line of a leg, as close as possible to the given place. */
  insert(id: string, at: LonLat) {
    const leg = this.#leg(id);
    if (!this.#apply(() => splitLeg(this.plan, this.lines, leg, nearestSpot(this.route, at, leg)))) return;
    this.selection = { what: 'point', id: this.plan.points[leg + 1].id };
  }
  close(closed: boolean) { this.#apply(() => closeLoop(this.plan, closed)); }
  turnAround() { this.#apply(() => reversePlan(this.plan, this.lines)); }
  turnLeg(id: string) { this.#applyTo(id, () => reverseLeg(this.plan, this.lines, this.#leg(id))); }
  hold(id: string, held: boolean) { this.#applyTo(id, () => holdLeg(this.plan, this.#leg(id), held)); }
  straighten(id: string, drawn: boolean) { this.#applyTo(id, () => drawLeg(this.plan, this.#leg(id), drawn)); }
  setBike(bike: Bike) { this.#apply(() => setBike(this.plan, bike)); }
  setAvoidBigRoads(avoid: boolean) { this.#apply(() => setAvoidBigRoads(this.plan, avoid)); }
  clear() { this.#apply(() => emptyPlan(this.plan.bike, this.plan.avoidBigRoads)); }
  /** Opens a GPX file. Throws NoTrack when there is nothing to ride. */
  open(bytes: Uint8Array<ArrayBuffer>, fileName: string) {
    const { plan, lines } = readGpx(bytes, fileName);
    this.drawing = false;
    this.#apply(() => ({ plan: { ...plan, bike: this.plan.bike, avoidBigRoads: this.plan.avoidBigRoads }, lines }));
  }
  /** Puts another plan on the map, with the lines that are known. */
  load(plan: Plan, lines: [string, Line][]) {
    this.selection = null;
    this.drawing = false;
    this.#apply(() => ({ plan, lines }));
  }
  /** A newer state from somebody planning along. Undo would take back their changes too, so it starts afresh. */
  receive(plan: Plan, lines: [string, Line][]) {
    this.#past = [];
    this.#future = [];
    this.lines = new Map([...this.lines, ...lines]);
    this.#show(plan);
  }
  rename(name: string) {
    this.plan = { ...this.plan, name };
    this.#save();
  }
  export(options: { hideEnds: boolean }) { return exportGpx(this.plan, this.lines, options); }

  /** The leg may be gone by the time somebody presses the button. */
  #applyTo = (id: string, make: () => Plan | Change) => this.#leg(id) >= 0 && this.#apply(make);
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
        const { given } = (this.#running = { leg: leg.id, given: new AbortController() });
        const line = await this.#afar(from.at, to.at, bike, avoidBigRoads, given.signal);
        if (given.signal.aborted) continue;
        this.#keep(leg.id, line ?? (await this.#router.leg(from.at, to.at, bike, avoidBigRoads)));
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
      running.given.abort();
      this.#restartRouter();
    }, PATIENCE_MS);
  }

  #restartRouter() {
    stop(this.#routerWorker);
    this.#startRouter();
  }

  /** A fresh worker, because the old one may never have loaded completely. */
  tryAgain() {
    this.#restartRouter();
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

  /** While somebody moves along the profile. Ways out from the last place no longer fit; what is shown keeps its size. */
  mark(metres: number) {
    this.marked = metres;
    if (this.exits === null) return;
    this.exits = 'searching';
    this.#exitsFor++;
  }

  unmark() {
    this.marked = null;
    this.exits = null;
    this.#exitsFor++;
  }

  #searchingExits: Promise<void> | null = null;
  /** Ways out at the marked place: back to the start and to the nearest station. */
  async findExits(metres: number) {
    const ticket = ++this.#exitsFor, here = placeAt(this.route, metres), at: LonLat = [here[0], here[1]], { bike, avoidBigRoads, points } = this.plan;
    this.exits = 'searching';
    // One question at a time. While somebody moves along the profile, only the last place counts.
    await this.#searchingExits;
    const outdated = () => ticket !== this.#exitsFor;
    if (outdated()) return;
    const way = async (kind: Exit['kind'], name: string, to: LonLat): Promise<Exit | null> => {
      if (outdated()) return null;
      const line = await this.#router.leg(at, to, bike, avoidBigRoads).catch(() => null);
      return line && { kind, name, line, metres: length(line.coordinates) };
    };
    const search = async () => {
      const stations = await this.search.stationsNear(at).catch(() => []);
      const start = await way('start', '', points[0].at), found: Exit[] = [];
      for (const station of stations) {
        const exit = await way('station', station.name, station.at);
        if (exit) found.push(exit);
      }
      const [station] = found.sort((a, b) => a.metres - b.metres);
      if (!outdated()) this.exits = [start, station].filter((exit) => exit != null);
    };
    await (this.#searchingExits = search().finally(() => (this.#searchingExits = null)));
  }

  #saving: ReturnType<typeof setTimeout> | undefined;
  #unsaved = false;
  #save() {
    if (!this.restored) return;
    this.#unsaved = true;
    clearTimeout(this.#saving);
    this.#saving = setTimeout(() => this.saveNow(), 300);
  }
  saveNow() {
    clearTimeout(this.#saving);
    if (!this.#unsaved) return;
    this.#unsaved = false;
    void store({ plan: this.plan, lines: this.plan.legs.flatMap(({ id }): [string, Line][] => (this.lines.has(id) ? [[id, this.lines.get(id)!]] : [])) });
  }
}
