<script lang="ts">
  // The address names the workout; another one is a page of its own.
  import { location } from '../ui/views.svelte';
  import WorkoutView from './WorkoutView.svelte';

  const id = $derived(Number(new URLSearchParams(location.hash.slice(1)).get('id')));
</script>

{#key id}<WorkoutView {id} />{/key}
