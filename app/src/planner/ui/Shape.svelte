<script lang="ts">
  // The ways to shape a route that everybody needs, always in view: draw by hand, close the round, or start from a file.
  import type { Snippet } from 'svelte';
  import Button from '../../ui/Button.svelte';
  import type { Planner } from '../planner.svelte';

  let { planner, file, onfind }: { planner: Planner; /** opens a file, only while there is no route yet */ file: Snippet; onfind: () => void } = $props();
  const { closed, points } = $derived(planner.plan);
</script>

<div class="shape">
  {#if !points.length}<Button icon="spark" onclick={onfind}>Runde finden</Button>{/if}
  {#if points.length > 1}
    <Button role="switch" aria-checked={closed} icon={closed ? 'check' : 'loop'} onclick={() => planner.close(!closed)}>Zurück zum Start</Button>
  {:else}{@render file()}{/if}
  <Button role="switch" aria-checked={planner.drawing} aria-label="Von Hand zeichnen" icon={planner.drawing ? 'check' : 'pencil'} onclick={() => (planner.drawing = !planner.drawing)}>Zeichnen</Button>
  {#if points.length}<Button icon="spark" onclick={onfind}>Runde finden</Button>{/if}
</div>

<style>
  .shape { display: flex; flex-wrap: wrap; gap: 0.6rem; }
  .shape :global(button) { flex: 1 1 auto; padding-inline: 0.7rem; }
</style>
