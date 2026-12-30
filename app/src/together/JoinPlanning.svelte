<script lang="ts">
  // Behind the link for planning together: takes the route and puts it on the map.
  import { api, ApiError } from '../account/api';
  import { openRoute } from '../routes/kept.svelte';
  import Button from '../ui/Button.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Page from '../ui/Page.svelte';
  import { session } from '../account/session.svelte';
  import { location, navigate } from '../ui/views.svelte';

  const token = location.hash.slice(1);
  let asked = $state(false);

  async function join() {
    try {
      const { id } = await api<{ id: number }>('POST', '/api/together/join', { token });
      await openRoute(id);
      navigate('/');
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) throw new ApiError('Dieser Link gilt nicht mehr. Frag nach einem neuen.', 'not_found', 404);
      throw error;
    }
    return true;
  }
</script>

<Page title="Zusammen planen" need="account" intro={session.me === null ? 'Jemand möchte eine Route mit dir planen.' : undefined}>
  {#if asked}
    <Loaded load={join}>{#snippet children()}<p>Die Route kommt auf die Karte.</p>{/snippet}</Loaded>
  {:else}
    <p>Wer dir diesen Link geschickt hat, plant eine Route mit dir. Was du änderst, sehen die anderen, und sie sehen deinen Namen.</p>
    <Button look="main" onclick={() => (asked = true)}>Mitplanen</Button>
  {/if}
</Page>
