<script lang="ts">
  import Confirm from './account/Confirm.svelte';
  import { confirmation } from './account/confirmation.svelte';
  import Moved from './account/Moved.svelte';
  import { loadSession, session } from './account/session.svelte';
  import { loadManifest } from './data/manifest';
  import BikeMap from './map/BikeMap.svelte';
  import Planner from './planner/ui/Planner.svelte';
  import MapSheet from './map/MapSheet.svelte';
  import { settings } from './settings.svelte';
  import type { Map as MapLibre } from 'maplibre-gl';
  import Button from './ui/Button.svelte';
  import { location, navigate, viewFor } from './ui/views.svelte';

  let loading: ReturnType<typeof loadManifest> | undefined = $state.raw();
  let choosingMap = $state(false);
  let map: MapLibre | undefined = $state.raw();
  const view = $derived(viewFor(location.path));
  // The map loads when it is first shown and stays from then on: whoever opens an account page does not wait for it.
  $effect(() => { if (!view) loading ??= loadManifest(); });

  // Without a connection the map still works; pages that need the account say so themselves.
  if (session.me === undefined) loadSession().catch(() => {});
</script>

<main class={{ covered: view }}>
  <h1 class="visually-hidden">Routenplaner</h1>
  {#if loading}{#await loading}
    <p class="message" role="status">Karte wird geladen …</p>
  {:then manifest}
    <BikeMap {manifest} kind={settings.map} onready={(ready) => (map = ready)} />
    {#if map}
      <Planner {map} {manifest} onmaps={() => (choosingMap = true)}>
        <Button look="floating" icon="person" label={session.me === null ? 'Anmelden' : 'Konto'} onclick={() => navigate(session.me === null ? '/login' : '/account')} />
      </Planner>
    {/if}
    <MapSheet bind:open={choosingMap} />
  {:catch}
    <div class="message" role="alert">
      <h2>Die Karte lädt nicht</h2>
      <p>Prüfe deine Internetverbindung und versuche es noch einmal.</p>
      <Button onclick={() => (loading = loadManifest())}>Erneut versuchen</Button>
    </div>
  {/await}{/if}
</main>

{#if view}
  {#await view.load() then { default: Page }}<Page />{/await}
{/if}
{#if session.me?.moved_to}<Moved to={session.me.moved_to} />{/if}
{#if confirmation.answer}<Confirm answer={confirmation.answer} />{/if}

<style>
  main { position: relative; height: 100%; overflow: clip; }
  /* Stays alive under a page, but nobody gets to it with keyboard or screen reader. */
  .covered { visibility: hidden; }
  .message { height: 100%; display: grid; gap: 0.8rem; place-content: center; justify-items: center; text-align: center; padding: 2rem; }
</style>
