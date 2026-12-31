<script lang="ts">
  // Proposing one of the own routes from a meeting point on.
  import { onDestroy, untrack } from 'svelte';
  import { api, ApiError } from '../account/api';
  import { Task } from '../account/task.svelte';
  import { loadManifest } from '../data/manifest';
  import { distance, length } from '../planner/heights';
  import type { LonLat } from '../planner/types';
  import { length as far } from '../planner/words';
  import { spotsAlong, type Spot } from '../rides/meeting';
  import { spotName } from '../rides/words';
  import { loadShelf, type Full, type Route } from '../routes/kept.svelte';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { connect, stop } from '../workers/rpc';
  import type { SearchActions } from '../workers/search.worker';

  let { group, open = $bindable(false), done }: { group: number; open: boolean; done: () => Promise<void> } = $props();

  /** Closer than this to where the route starts or ends, the service does not take a meeting point. */
  const AWAY_M = 1300;
  const task = new Task();
  let routes = $state.raw<Route[]>();
  let route = $state<number>(), name = $state('');
  /** undefined: being looked for */
  let spots = $state.raw<Spot[]>();
  let chosen = $state('0');
  let problem = $state('');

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
      problem = name = '';
      route = undefined;
      spots = undefined;
      loadShelf().then((shelf) => (routes = shelf.routes.filter((r) => !r.shared_by))).catch((error) => (problem = error.message));
    });
  });

  async function pick(id: number) {
    route = id;
    // Not taken from the route: that name is made of its places and can tell the street it starts in.
    name = '';
    spots = undefined;
    chosen = '0';
    problem = '';
    try {
      const { plan, lines } = await api<Full>('GET', `/api/routes/${id}`);
      const byLeg = new Map(lines);
      const course = plan.legs.flatMap((leg) => byLeg.get(leg.id)?.coordinates.map(([lon, lat]): LonLat => [lon, lat]) ?? []);
      const places = await searching().then((found) => found.search.placesAlong(course)).catch(() => []);
      const total = length(course.map(([lon, lat]) => [lon, lat, null]));
      const home = course[0], end = course.at(-1)!;
      // A place near the start or end would say where somebody lives. Filtered before the meeting points are made,
      // so that points along the way stand in where no public place is left.
      const away = (at: LonLat) => distance(at, home) > AWAY_M && (distance(at, end) > AWAY_M || distance(home, end) > AWAY_M);
      const usable = (spot: Spot) => away(spot.at) && spot.at_m < total - 1000;
      let offered = spotsAlong(course, places.filter((place) => away(place.at))).filter(usable);
      if (!offered.length) offered = spotsAlong(course, []).filter(usable);
      if (route === id) spots = offered;
    } catch (error) {
      if (route === id) {
        problem = (error as Error).message;
        spots = [];
      }
    }
  }

  async function send() {
    const spot = spots?.[Number(chosen)];
    if (!spot) throw new ApiError('Wähle zuerst eine Route und einen Treffpunkt.', 'invalid', 400, 'at_m');
    // A bare point is shown here by its kilometre; the group would read off it how far away the start is.
    const meeting_point = spot.kind === 'point' ? 'Punkt an der Strecke' : spotName(spot, spot.at_m);
    await api('POST', `/api/groups/${group}/tours`, { route_id: route, name, meeting_point, at_m: spot.at_m });
    await done();
    open = false;
  }
</script>

<Sheet title="Tour vorschlagen" bind:open>
  {#if problem}<Note alert>{problem}</Note>{/if}
  {#if routes && !routes.length}
    <Note icon="bookmark" title="Noch keine eigene Route">Plane eine Strecke auf der Karte und tippe dort auf „Sichern“. Dann kannst du sie hier vorschlagen.</Note>
  {:else if routes}
    <Form {task} action="Vorschlagen" submit={send}>
      <div class="select">
        <label for="proposed-route">Deine Route</label>
        <select id="proposed-route" onchange={(event) => pick(Number(event.currentTarget.value))}>
          <option value="" disabled selected={route === undefined}>Wähle eine Route</option>
          {#each routes as each (each.id)}<option value={each.id}>{each.name}</option>{/each}
        </select>
      </div>
      {#if route !== undefined}
        <Field label="Name der Tour" maxlength={100} bind:value={name} hint="Sehen alle in der Gruppe. Nenne nicht, wo du startest." error={task.field('name')} />
        {#if spots === undefined}
          <p role="status" class="soft">Treffpunkte werden gesucht …</p>
        {:else if spots.length}
          <div class="spots">
            <Choice label="Treffpunkt" bind:value={chosen} options={spots.map((spot, i) => ({ value: String(i), text: spotName(spot, spot.at_m), hint: `${far(spot.at_m)} nach deinem Start` }))} />
          </div>
          <Note icon="lock">Die Gruppe sieht die Strecke erst ab dem Treffpunkt. Die Gegend um deinen Start und dein Ziel fehlt.</Note>
        {:else if !problem}
          <Note icon="warning">Diese Route ist zu kurz: Es gibt keinen Treffpunkt, der weit genug von deinem Start liegt.</Note>
        {/if}
        {#if task.field('at_m') || task.field('meeting_point')}<Note alert>{task.field('at_m') || task.field('meeting_point')}</Note>{/if}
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
  .waiting { height: 3rem; }
</style>
