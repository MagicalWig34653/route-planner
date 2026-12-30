<script lang="ts">
  // Who else has the route open, and where each changed something last, one colour per person.
  import { Marker, type Map as MapLibre } from 'maplibre-gl';
  import type { Other } from './live.svelte';

  let { map, others }: { map: MapLibre; others: Other[] } = $props();
  const COLOURS = ['#6a35c9', '#00606e', '#1a6130', '#a81e4f'];
  const colour = (i: number) => COLOURS[i % COLOURS.length];
  let markers: Marker[] = [];

  $effect(() => {
    for (const marker of markers) marker.remove();
    markers = others.flatMap(({ name, at }, i) => {
      if (!at) return [];
      const element = document.createElement('div');
      element.className = 'other-planner';
      element.textContent = name;
      element.style.background = colour(i);
      return [new Marker({ element, anchor: 'top-left', offset: [8, 8] }).setLngLat(at).addTo(map)];
    });
    return () => { for (const marker of markers) marker.remove(); };
  });
  const names = $derived(new Intl.ListFormat('de-DE').format(others.map(({ name }) => name)));
</script>

{#if others.length}
  <p role="status">
    {#each others as other, i (i)}<i aria-hidden="true" style:background={colour(i)}>{other.name.slice(0, 1).toUpperCase()}</i>{/each}
    <span>{names} {others.length === 1 ? 'plant' : 'planen'} mit</span>
  </p>
{/if}

<style>
  p { justify-self: center; display: flex; align-items: center; gap: 0.4rem; width: fit-content !important; max-width: 100%; margin: 0; padding: 0.35rem 0.9rem 0.35rem 0.45rem; border-radius: var(--radius-pill); background: var(--surface); box-shadow: var(--shadow); font-weight: 700; font-size: min(0.92rem, 21px); }
  i { width: 1.8rem; height: 1.8rem; border-radius: 50%; display: grid; place-items: center; color: #fff; font-style: normal; flex: none; }
  i + i { margin-left: -0.8rem; }
  :global(.other-planner) { padding: 0.1rem 0.55rem; border-radius: 0.2rem 1rem 1rem; border: 2px solid #fff; color: #fff; font: 800 0.8rem/1.4 var(--font); pointer-events: none; box-shadow: 0 1px 5px #0006; }
</style>
