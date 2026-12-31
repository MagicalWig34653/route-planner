<script lang="ts">
  // One address for a group: itself (#id=5), one of its tours (#tour=7), or behind an invitation link (#join=…).
  import { location } from '../ui/views.svelte';
  import GroupView from './GroupView.svelte';
  import JoinLink from './JoinLink.svelte';
  import TourView from './TourView.svelte';

  const [what, value = ''] = $derived(location.hash.slice(1).split('='));
</script>

{#key location.hash}
  {#if what === 'tour'}<TourView id={Number(value)} />
  {:else if what === 'join'}<JoinLink token={value} />
  {:else}<GroupView id={Number(value)} />{/if}
{/key}
