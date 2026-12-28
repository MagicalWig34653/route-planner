<script lang="ts">
  import { loadManifest } from './data/manifest';
  import BikeMap from './map/BikeMap.svelte';
  import Planner from './planner/ui/Planner.svelte';
  import MapSheet from './map/MapSheet.svelte';
  import { settings } from './settings.svelte';
  import type { Map as MapLibre } from 'maplibre-gl';
  import Button from './ui/Button.svelte';
  import { location, viewFor } from './ui/views.svelte';

  let loading = $state(loadManifest());
  let choosingMap = $state(false);
  let map: MapLibre | undefined = $state.raw();
  const view = $derived(viewFor(location.path));
</script>

<main>
  <h1 class="visually-hidden">Routenplaner</h1>
  {#await loading}
    <p class="message" role="status">Karte wird geladen …</p>
  {:then manifest}
    <BikeMap {manifest} kind={settings.map} onready={(ready) => (map = ready)} />
    {#if map}<Planner {map} {manifest} onmaps={() => (choosingMap = true)} />{/if}
    <MapSheet bind:open={choosingMap} />
  {:catch}
    <div class="message" role="alert">
      <h2>Die Karte lädt nicht</h2>
      <p>Prüfe deine Internetverbindung und versuche es noch einmal.</p>
      <Button onclick={() => (loading = loadManifest())}>Erneut versuchen</Button>
    </div>
  {/await}
</main>

{#if view}
  {#await view.load() then { default: Page }}<Page />{/await}
{/if}

<style>
  main { position: relative; height: 100%; overflow: clip; }
  .message { height: 100%; display: grid; gap: 0.8rem; place-content: center; justify-items: center; text-align: center; padding: 2rem; }
</style>
