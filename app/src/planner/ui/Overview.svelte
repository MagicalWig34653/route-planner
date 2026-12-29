<script lang="ts">
  // The figures of the route: bike, distance, climbing, time and surface.
  import type { Snippet } from 'svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import type { Planner } from '../planner.svelte';
  import { BIKES, duration, length, metres } from '../words';
  import SurfaceBar from './SurfaceBar.svelte';

  let { planner, children }: { planner: Planner; children?: Snippet } = $props();
  const count = $derived(planner.plan.points.length);
</script>

<Segmented label="Rad" options={BIKES} value={planner.plan.bike} onchange={(bike) => planner.setBike(bike)} />
{#if count < 2}
  <p class="hint">{count ? 'Tippe auf die Karte, wo es hingehen soll.' : 'Tippe auf die Karte, um deinen Start zu setzen.'}</p>
{:else}
  <div class="figures" role="group" aria-label="Deine Strecke" aria-live="polite" aria-atomic="true">
    <strong>{length(planner.length)}</strong>
    <p>
      {#if !planner.finished}{planner.troubles.size ? 'noch nicht vollständig' : 'wird berechnet …'}
      {:else if planner.profile}{metres(planner.profile.metres)} bergauf<br />etwa {duration(planner.minutes!)}
      {:else}Höhen fehlen{/if}
    </p>
  </div>
  <!-- On phones the ways out take the place of the legend, so that the map keeps its room. Not before the finger is lifted: the profile must not move under it. -->
  <SurfaceBar shares={planner.shares} legend={!children || planner.exits === null} />
  {@render children?.()}
{/if}

<style>
  .hint { padding: 0.3rem 0.1rem; font-size: 1.05rem; font-weight: 600; }
  .figures { display: flex; flex-wrap: wrap; align-items: center; gap: 0.2rem 1rem; min-height: 2.7rem; }
  strong { font-size: min(2.6rem, 60px); line-height: 1; font-weight: 800; letter-spacing: -0.02em; white-space: nowrap; }
  p { color: var(--ink-soft); font-size: 0.92rem; }
  .hint { color: var(--ink); }
</style>
