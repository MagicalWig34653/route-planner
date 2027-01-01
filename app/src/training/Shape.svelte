<script lang="ts">
  // How hard a workout is over time: as wide as a step is long, as high as its zone. The words beside it say the same.
  import { bars, type Part } from './plan';

  let { steps, large = false }: { steps: Part[]; large?: boolean } = $props();
</script>

<span class={{ large }} aria-hidden="true">
  {#each bars(steps) as { seconds, zone }, i (i)}<i style:flex-grow={seconds} style:height="{4 + zone * 19}%" style:background="var(--zone-{zone})"></i>{/each}
</span>

<style>
  span { display: flex; align-items: flex-end; gap: 1px; width: 4.2rem; height: 2rem; flex: none; }
  i { flex: 1 1 0; min-width: 1px; border-radius: 2px; }
  .large { width: 100%; height: 7.5rem; gap: 2px; }
  .large i { border-radius: 4px 4px 2px 2px; }
  @media (forced-colors: active) { i { forced-color-adjust: none; } }
</style>
