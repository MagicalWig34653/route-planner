<script lang="ts">
  // A ride as its organizer sees it: who comes, the link to hand out, and calling it off.
  import { api } from '../account/api';
  import { session } from '../account/session.svelte';
  import { Task } from '../account/task.svelte';
  import { length as far } from '../planner/words';
  import { loadManifest } from '../data/manifest';
  import type { LonLat } from '../planner/types';
  import Button from '../ui/Button.svelte';
  import CopyLink from '../ui/CopyLink.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { askToSignIn, loadSession } from '../account/session.svelte';
  import { navigate } from '../ui/views.svelte';
  import { connect, stop } from '../workers/rpc';
  import type { SearchActions } from '../workers/search.worker';
  import type { OwnRide, Person } from './api';
  import { spotsAlong, type Spot } from './meeting';
  import People from './People.svelte';
  import RideLayout from './RideLayout.svelte';
  import RideMap from './RideMap.svelte';
  import { clock, when } from './words';

  let { id }: { id: number } = $props();
  if (session.me === undefined) loadSession().catch(() => {});
  let spots = $state.raw<Spot[]>([]), title = $state('Ausfahrt');
  let shownCourse = $state.raw<{ long: LonLat[]; short?: LonLat[] }>(), shownPeople = $state.raw<Person[]>([]);
  let asking = $state(false), removing = $state.raw<Person | null>(null), renewed = $state(false);
  const task = new Task();

  const searcher = new Worker(new URL('../workers/search.worker.ts', import.meta.url), { type: 'module' });
  const search = connect<SearchActions>(searcher);
  $effect(() => () => stop(searcher));

  async function load() {
    const ride = await api<OwnRide>('GET', `/api/rides/${id}`);
    title = ride.ride.name;
    // The same map stays when only the people change.
    if (shownCourse?.long.join() !== ride.ride.long.course.join()) {
      shownCourse = { long: ride.ride.long.course, short: ride.ride.short?.course };
      void loadManifest().then((manifest) => search.open(manifest)).then(async () => (spots = spotsAlong(ride.ride.long.course, await search.placesAlong(ride.ride.long.course)))).catch(() => {});
    }
    shownPeople = ride.participants;
    return ride;
  }
  const marks = $derived(shownPeople.map((p) => ({ at: p.at, text: `${clock(p.time)} ${p.name}`, you: p.is_organizer })));
</script>

{#snippet map()}<RideMap long={shownCourse!.long} short={shownCourse!.short} {marks} />{/snippet}

<RideLayout {title} back={{ path: '/routes', text: 'Routen' }} map={shownCourse ? map : undefined}>
  {#if session.me === null}
    <p>Dafür musst du angemeldet sein.</p>
    <Button look="main" onclick={askToSignIn}>Anmelden</Button>
  {:else if session.me}
    <Loaded {load} every={() => 15_000}>
      {#snippet children(ride: OwnRide, reload)}
        <p>{when(ride.ride.starts_at)}<br /><span class="soft">{ride.ride.short ? `Lang ${far(ride.ride.long.length_m)} ab ${clock(ride.ride.long.starts_at)}, kurz ${far(ride.ride.short.length_m)} ab ${clock(ride.ride.short.starts_at)}, gemeinsam an um ${clock(ride.ride.long.arrives_at)}` : far(ride.ride.long.length_m)}</span></p>
        <People people={ride.participants} {spots} onremove={(person) => { removing = person; task.clear(); }} />
        <Note icon="lock">Du siehst nur Treffpunkte, nie die Starts der anderen.</Note>
        <CopyLink link={ride.link} hint={renewed ? 'Neu. Der alte Link gilt nicht mehr.' : 'Wer den Link hat, sieht die Strecke und kann zusagen, auch ohne Konto.'} />
        <Button disabled={task.busy} onclick={() => task.run(async () => { await api('POST', `/api/rides/${id}/link`, {}); renewed = true; await reload(); })}>Neuen Link erzeugen</Button>
        <Button look="danger" icon="trash" onclick={() => { asking = true; task.clear(); }}>Ausfahrt absagen</Button>
        {#if task.message}<Note alert>{task.message}</Note>{/if}
        <Sheet title="Ausfahrt absagen" bind:open={asking}>
          <p>Der Link gilt danach nicht mehr, und alle Zusagen verschwinden. Sag den anderen selbst Bescheid.</p>
          <Form {task} danger action="Absagen" submit={async () => { await api('DELETE', `/api/rides/${id}`); navigate('/routes'); }} />
        </Sheet>
        <Sheet title="Aus der Liste nehmen" bind:open={() => removing !== null, (open) => { if (!open) removing = null; }}>
          <p>{removing?.name} steht dann nicht mehr in der Liste.</p>
          <Form {task} danger action="Entfernen" submit={async () => { await api('DELETE', `/api/rides/${id}/participants/${removing!.id}`); removing = null; await reload(); }} />
        </Sheet>
      {/snippet}
    </Loaded>
  {/if}
</RideLayout>
