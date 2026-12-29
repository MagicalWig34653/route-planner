<script lang="ts">
  // One address for rides: behind a link (#secret), for its organizer (#id=5), or the ones kept on this device.
  import { allItems } from '../offline/store';
  import Note from '../ui/Note.svelte';
  import Row from '../ui/Row.svelte';
  import { location } from '../ui/views.svelte';
  import type { RideView } from './api';
  import GuestRide from './GuestRide.svelte';
  import OwnRide from './OwnRide.svelte';
  import RideLayout from './RideLayout.svelte';
  import { when } from './words';

  const secret = $derived(location.hash.slice(1));
  const own = $derived(/^id=(\d+)$/.exec(secret)?.[1]);
  const kept = async () => (await allItems()).filter(({ key }) => key.startsWith('ride:')).map(({ key, data }) => ({ token: key.slice(5), ...(data as { view: RideView }).view.ride }));
</script>

{#key secret}
  {#if own}<OwnRide id={Number(own)} />
  {:else if secret}<GuestRide token={secret} />
  {:else}
    <RideLayout title="Deine Ausfahrten">
      {#await kept() then rides}
        {#if rides.length}
          <ul>{#each rides.toSorted((a, b) => a.starts_at.localeCompare(b.starts_at)) as ride (ride.token)}<Row title={ride.name} text={when(ride.starts_at)} href="/ride#{ride.token}" />{/each}</ul>
        {:else}
          <Note icon="person" title="Noch keine Ausfahrt">Wenn du über einen Link zusagst, findest du die Ausfahrt hier wieder, auch ohne Netz.</Note>
        {/if}
      {/await}
    </RideLayout>
  {/if}
{/key}
