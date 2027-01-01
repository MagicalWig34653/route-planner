<script lang="ts">
  // Proposing one of the own routes from a meeting point on, also as a new version of an earlier proposal.
  import { onDestroy, untrack } from 'svelte';
  import { api, ApiError } from '../account/api';
  import { Task } from '../account/task.svelte';
  import { loadManifest } from '../data/manifest';
  import { distance, length } from '../planner/heights';
  import type { LonLat } from '../planner/types';
  import { length as far } from '../planner/words';
  import { nearestOnCourse, spotsAlong, type Spot } from '../rides/meeting';
  import RideMap from '../rides/RideMap.svelte';
  import { spotName } from '../rides/words';
  import { loadShelf, type Full, type Route } from '../routes/kept.svelte';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { connect, stop } from '../workers/rpc';
  import type { SearchActions } from '../workers/search.worker';
  import type { Tour, Tours } from './api';

  interface Props {
    /** Without a group, the person chooses one of theirs. */
    group?: number;
    /** A route chosen already. */
    chosenRoute?: number;
    /** The tour this is a new version of. */
    replaces?: Tour;
    open: boolean;
    done: (id: number) => Promise<void>;
  }
  let { group, chosenRoute, replaces, open = $bindable(false), done }: Props = $props();

  /** Closer than this to where the route starts or ends, the service does not take a meeting point. */
  const AWAY_M = 1300;
  const task = new Task();
  let routes = $state.raw<Route[]>();
  let route = $state<number>(), name = $state('');
  /** undefined: being looked for */
  let spots = $state.raw<Spot[]>();
  let chosen = $state('0');
  let problem = $state('');
  let groups = $state.raw<Tours['groups']>([]), target = $state('');
  let course = $state.raw<LonLat[]>([]), meeting = $state('');
  /** What a meeting point must keep away from. */
  let usable = (_: Spot) => false;

  let worker: Worker | undefined, search: ReturnType<typeof connect<SearchActions>> | undefined, ready: Promise<unknown> | undefined;
  function searching() {
    if (!search) {
      worker = new Worker(new URL('../workers/search.worker.ts', import.meta.url), { type: 'module' });
      search = connect<SearchActions>(worker);
    }
    ready ??= loadManifest().then((found) => search!.open(found)).catch((error) => { ready = undefined; throw error; });
    // Wrapped: a promise would take the stand-in for the worker for another promise.
    return ready.then(() => ({ search: search! }));
  }
  onDestroy(() => { if (worker) stop(worker); });

  $effect(() => {
    if (!open) return;
    untrack(() => {
      task.clear();
      problem = meeting = '';
      name = replaces?.name ?? '';
      route = undefined;
      spots = undefined;
      target = group === undefined ? '' : String(group);
      loadShelf().then((shelf) => {
        routes = shelf.routes.filter((r) => !r.shared_by);
        if (chosenRoute !== undefined) void pick(chosenRoute);
      }).catch((error) => (problem = error.message));
      if (group === undefined) api<Tours>('GET', '/api/tours').then((found) => (groups = found.groups)).catch((error) => (problem = error.message));
    });
  });

  /** The name of a public place goes along; a bare point has to be named by the person. */
  const named = (spot: Spot | undefined) => (spot && spot.kind !== 'point' ? spotName(spot, spot.at_m) : '');
  function choose(index: string) {
    chosen = index;
    meeting = named(spots?.[Number(index)]);
  }
  /** A tap on the map takes the point of the route next to it. */
  function tap(at: LonLat) {
    const spot = nearestOnCourse(course, at);
    if (!spots || !usable(spot)) return;
    const there = spots.findIndex((other) => Math.abs(other.at_m - spot.at_m) < 30);
    if (there < 0) spots = [...spots, spot];
    choose(String(there < 0 ? spots.length - 1 : there));
  }
  const marks = $derived(spots?.[Number(chosen)] ? [{ at: spots[Number(chosen)].at, text: 'Treffpunkt', you: true }] : []);

  async function pick(id: number) {
    route = id;
    // The name is never taken from the route: that one is made of its places and can tell the street it starts in.
    spots = undefined;
    chosen = '0';
    meeting = '';
    problem = '';
    try {
      const { plan, lines } = await api<Full>('GET', `/api/routes/${id}`);
      const byLeg = new Map(lines);
      const line = plan.legs.flatMap((leg) => byLeg.get(leg.id)?.coordinates.map(([lon, lat]): LonLat => [lon, lat]) ?? []);
      const places = await searching().then((found) => found.search.placesAlong(line)).catch(() => []);
      const total = length(line.map(([lon, lat]) => [lon, lat, null]));
      const home = line[0], end = line.at(-1)!;
      // A place near the start or end would say where somebody lives. Filtered before the meeting points are made,
      // so that points along the way stand in where no public place is left.
      const away = (at: LonLat) => distance(at, home) > AWAY_M && (distance(at, end) > AWAY_M || distance(home, end) > AWAY_M);
      const fits = (spot: Spot) => away(spot.at) && spot.at_m < total - 1000;
      let offered = spotsAlong(line, places.filter((place) => away(place.at))).filter(fits);
      if (!offered.length) offered = spotsAlong(line, []).filter(fits);
      if (route !== id) return;
      usable = fits;
      course = line;
      spots = offered;
      meeting = named(offered[0]);
    } catch (error) {
      if (route === id) {
        problem = (error as Error).message;
        spots = [];
      }
    }
  }

  async function send() {
    const spot = spots?.[Number(chosen)];
    if (!target) throw new ApiError('Wähle zuerst eine Gruppe.', 'invalid', 400, 'group');
    if (!spot) throw new ApiError('Wähle zuerst eine Route und einen Treffpunkt.', 'invalid', 400, 'at_m');
    const meeting_point = meeting.trim();
    if (!meeting_point) throw new ApiError('Gib dem Treffpunkt einen Namen, damit die anderen ihn finden.', 'invalid', 400, 'meeting_point');
    const { id } = await api<{ id: number }>('POST', `/api/groups/${target}/tours`, { route_id: route, name, meeting_point, at_m: spot.at_m, replaces: replaces?.id });
    await done(id);
    open = false;
  }
</script>

<Sheet title={!replaces ? 'Tour vorschlagen' : replaces.state === 'approved' ? 'Neue Fassung vorschlagen' : 'Neu vorschlagen'} bind:open>
  {#if problem}<Note alert>{problem}</Note>{/if}
  {#if replaces?.state === 'approved'}<Note icon="lock">Die Gruppe sieht die alte Fassung, bis jemand Verantwortliches die neue freigibt.</Note>{/if}
  {#if routes && !routes.length}
    <Note icon="bookmark" title="Noch keine eigene Route">Plane eine Strecke auf der Karte und tippe dort auf „Sichern“. Dann kannst du sie hier vorschlagen.</Note>
  {:else if routes}
    <Form {task} action="Vorschlagen" submit={send}>
      {#if group === undefined}
        <Choice label="Für welche Gruppe?" bind:value={target} options={groups.map((g) => ({ value: String(g.id), text: g.name }))} />
      {/if}
      <div class="select">
        <label for="proposed-route">Deine Route</label>
        <select id="proposed-route" onchange={(event) => pick(Number(event.currentTarget.value))}>
          <option value="" disabled selected={route === undefined}>Wähle eine Route</option>
          {#each routes as each (each.id)}<option value={each.id} selected={route === each.id}>{each.name}</option>{/each}
        </select>
      </div>
      <Field label="Name der Tour" maxlength={100} bind:value={name} hint="Sehen alle in der Gruppe. Nenne nicht, wo du startest." error={task.field('name')} />
      {#if route !== undefined}
        {#if spots === undefined}
          <div role="status"><span class="visually-hidden">Treffpunkte werden gesucht …</span><i class="waiting map"></i><i class="waiting"></i></div>
        {:else if spots.length}
          <div class="map"><RideMap long={course} {marks} onpick={tap} /></div>
          <div class="spots">
            <Choice label="Wo trefft ihr euch?" bind:value={() => chosen, choose} options={spots.map((spot, i) => ({ value: String(i), text: spot.kind === 'point' ? 'Punkt an der Strecke' : spotName(spot, spot.at_m), hint: `${far(spot.at_m)} nach deinem Start` }))} />
          </div>
          <p class="soft">Du kannst auch auf die Strecke in der Karte tippen.</p>
          <Field label="Name des Treffpunkts" maxlength={100} bind:value={meeting} hint="Zum Beispiel „Parkplatz am Waldrand“. Liest die ganze Gruppe." error={task.field('meeting_point')} />
          <Note icon="lock">Die Gruppe sieht die Strecke erst ab dem Treffpunkt. Die Gegend um deinen Start und dein Ziel fehlt.</Note>
        {:else if !problem}
          <Note icon="warning">Diese Route ist zu kurz: Es gibt keinen Treffpunkt, der weit genug von deinem Start liegt.</Note>
        {/if}
        {#if task.field('at_m')}<Note alert>{task.field('at_m')}</Note>{/if}
      {/if}
    </Form>
  {:else if !problem}
    <div role="status"><span class="visually-hidden">Wird geladen …</span><i class="waiting"></i></div>
  {/if}
</Sheet>

<style>
  .select { display: grid; gap: 0.35rem; }
  label { font-weight: 700; font-size: 0.92rem; }
  select { min-height: 3rem; width: 100%; padding: 0.5rem 0.9rem; border: 0; border-radius: 0.9rem; background: var(--fill); }
  .spots { max-height: 15rem; overflow: auto; }
  .map { position: relative; height: 14rem; border-radius: 0.9rem; overflow: hidden; }
  .waiting { height: 3rem; margin-bottom: 0.6rem; }
  .waiting.map { height: 14rem; }
</style>
